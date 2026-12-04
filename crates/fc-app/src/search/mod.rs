//! Search (DR12) in the app: the search box over every project (Ctrl+K, `panel.rs`; pen D-12 over a board, H-06
//! under Home's search field), find in the open board
//! (Ctrl+F, `find.rs`), the mark on the canvas where a result is (`mark.rs`) and "Describe for search…" for images
//! (`describe.rs`).
//!
//! One [`fc_core::search::SearchIndex`] serves all of them and MCP live mode (`search`). It is refreshed when the
//! app's `doc_revision` changes (every command, undo, redo and board switch) and only while something asks for it,
//! so an idle app or a closed search box costs nothing; a refresh reparses only the items whose text changed.
//!
//! MCP parity: `search` is the same query (live mode answers from this index), `search_open` opens the box with a
//! search, `item_describe` is the description dialog's command, and opening a result is `board_open` + `view_set`
//! (+ `selection_set`). Stepping through matches, the mark on the canvas and the marked words inside cards are view
//! feedback.

mod describe;
mod find;
mod highlight;
mod mark;
mod panel;
mod results;

use crate::app::FrankApp;
use crate::shortcuts::{Binding, Group, Keys, Scope, command};
use eframe::egui::{self, Key};
use fc_core::author::Author;
use fc_core::search::{LastSeen, SearchArgs, SearchIndex, SearchResults};
use fc_core::{BoardId, BoardKind, Id};

pub use describe::menu_section;
pub use highlight::{
    paint_card_words, paint_words, publish as publish_words, range_rects, words_in, words_this_frame,
};
pub use mark::paint as paint_marks;

/// Ctrl+K opens the search box (also over the page editor and the dashboard; in a text field Ctrl+K stays the
/// text's link shortcut), Ctrl+F finds in the open board.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "app.search",
        name: "Search",
        group: Group::App,
        keys: Keys::Consume(&[command(Key::K)]),
        scope: Scope::App,
        run: open_panel,
    },
    Binding {
        id: "edit.find",
        name: "Find in the board",
        group: Group::Edit,
        keys: Keys::Consume(&[command(Key::F)]),
        scope: Scope::Canvas,
        run: find::open,
    },
];

/// The search UI's state. Lives in `FrankApp::search_ui`.
#[derive(Default)]
pub struct SearchState {
    index: SearchIndex,
    /// The kinds and agents the index holds, for the filter menus. Rebuilt with the index.
    facets: Facets,
    /// The `doc_revision` the index was refreshed at; `None` before the first refresh.
    indexed_revision: Option<u64>,
    panel: Option<panel::Panel>,
    find: Option<find::Find>,
    mark: Option<mark::Mark>,
    describe: Option<describe::Draft>,
    /// Where Home's search field is this frame (H-06): the box opens over it while Home is open.
    home_field: Option<egui::Rect>,
}

impl SearchState {
    /// Home's top bar says where its search field is (or that it has none) every frame it draws.
    pub fn set_home_field(&mut self, rect: Option<egui::Rect>) {
        self.home_field = rect;
    }
}

/// What the filter menus offer: the kinds found in the workspace and the agents that changed something.
#[derive(Default)]
struct Facets {
    kinds: Vec<&'static str>,
    agents: Vec<String>,
}

/// The search box, the find bar and the description dialog, once per frame.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    mark::tick(app, ctx.input(|input| input.time));
    panel::show(app, ctx);
    find::show(app, ctx);
    describe::show(app, ctx);
}

/// Whether the search box or the description dialog is open (canvas keys then stay off the board).
pub fn covers_canvas(app: &FrankApp) -> bool {
    app.search_ui.panel.is_some() || app.search_ui.describe.is_some()
}

/// Opens the search box, empty (it shows the recents) or with the last search.
pub fn open_panel(app: &mut FrankApp) {
    if app.search_ui.panel.is_none() {
        app.search_ui.panel = Some(panel::Panel::new(SearchArgs::default()));
    }
    if let Some(panel) = &mut app.search_ui.panel {
        panel.focus();
    }
}

/// Closes the search box, so a link that opened a board or a page is not left under it.
pub fn close_panel(app: &mut FrankApp) {
    app.search_ui.panel = None;
}

/// Opens the search box with `args` (a search link, MCP `search_open`).
pub fn open_with(app: &mut FrankApp, args: SearchArgs) {
    app.search_ui.panel = Some(panel::Panel::new(args));
}

/// Opens the search box with the search an `fc://search?…` link describes. Returns false when `url` isn't one.
pub fn open_link(app: &mut FrankApp, url: &str) -> bool {
    match fc_core::search::link::from_link(url) {
        Some(args) => {
            open_with(app, args);
            true
        }
        None => false,
    }
}

/// MCP live `search`: the query over the app's index, with the user's recents.
pub fn answer(app: &mut FrankApp, args: &SearchArgs) -> SearchResults {
    refresh_index(app);
    let seen = LastSeen::from_recent(crate::resume::recent(app));
    fc_core::search::run(&app.search_ui.index, args, &seen)
}

/// Brings the index up to date with the workspace if it changed since the last refresh.
// ponytail: runs on the UI thread. At 12 000 items the first build takes ~0.7 s in a debug build (a refresh with few
// changes ~20 ms); move the first build to a worker over a snapshot if it shows as a hitch in release.
fn refresh_index(app: &mut FrankApp) {
    if app.search_ui.indexed_revision == Some(app.doc_revision) {
        return;
    }
    let state = &mut app.search_ui;
    state.index.refresh(&app.ws, Some((app.current, &app.doc)));
    state.facets = facets_of(&state.index);
    state.indexed_revision = Some(app.doc_revision);
}

fn facets_of(index: &SearchIndex) -> Facets {
    let mut kinds: Vec<&'static str> = Vec::new();
    let mut agents: Vec<String> = Vec::new();
    for board in index.boards() {
        add_once(&mut kinds, board.kind);
        for item in &board.items {
            add_once(&mut kinds, item.kind);
            for stamp in [&item.created, &item.edited].into_iter().flatten() {
                if let Author::Agent { client } = &stamp.by
                    && !agents.contains(client)
                {
                    agents.push(client.clone());
                }
            }
        }
    }
    kinds.sort_unstable();
    agents.sort_unstable();
    Facets { kinds, agents }
}

fn add_once(list: &mut Vec<&'static str>, value: &'static str) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// Opens a result: its board, with the camera on the item, the item selected and marked (DR12.1.4), the words of
/// the query (`terms`) marked inside its text. A recent document opens in the page editor, where it was opened. An
/// item of the documents board has no canvas: it opens in the page editor and the board is never shown.
fn open_result(app: &mut FrankApp, board: BoardId, item: Option<Id>, opens_page_editor: bool, terms: Vec<String>) {
    app.dashboard_ui.is_open = false;
    let is_document = app.ws.board(board).is_some_and(|found| found.kind == BoardKind::Pages);
    match item {
        Some(item) if is_document => crate::page_editor::open(app, board, item),
        Some(item) => {
            mark::show_item(app, board, item, terms);
            if opens_page_editor {
                crate::page_editor::open(app, board, item);
            }
        }
        None if is_document => {}
        None => app.open_board(board),
    }
}

#[cfg(test)]
mod tests;
