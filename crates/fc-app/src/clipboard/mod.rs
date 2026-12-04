//! Copy, cut, paste, duplicate, synced copies, delete, lock and layer order of the selection (DR4.5–DR4.9).
//!
//! Copy and cut (Ctrl+C, Ctrl+X) keep a snapshot of the selected items, an `fc_core::items::Clip`, and put the
//! items' text, a media card's file path or the copied image on the OS clipboard for other apps (`os.rs`).
//!
//! **The newest clipboard content always wins.** A paste uses our clip only while the OS clipboard still holds
//! exactly what we put there. Once anything else was copied, in this app's text fields or in another app, the paste
//! is that newer content: a path list or an image goes to the import (`import.rs`), other text becomes a note, a link
//! card or a map card (`items_paste_text`).
//!
//! [`handle`] runs once per frame right after the shortcuts, before any widget, and takes the copy and cut events
//! egui collects. Paste events are read by `import::handle_paste`, which asks [`paste_event`] first. Every change
//! goes through a `Command` (MCP parity): `items_paste`, `items_paste_text`, `items_paste_style`,
//! `items_synced_copy`, `items_unsync`, `items_lock`, `items_duplicate`, `items_delete`, `items_reorder`.
//!
//! **Duplicate offers a synced copy** (DR18 Helpers): after Ctrl+D or the menu's Duplicate, a toast says what was
//! duplicated and offers "Make synced", which sends `items_sync` so the copies follow their originals. The offer
//! lasts while the board is unchanged, and Settings › Canvas › Helpers turns it off.

mod os;
mod design;

pub use design::menu as design_menu;

use crate::app::FrankApp;
use crate::toast::{self, Toast};
use crate::shortcuts::{Binding, Group, Keys, Scope, command};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use fc_core::command::{self, Order};
use fc_core::items::sync::can_sync;
use fc_core::items::{
    Clip, ItemsCommand, ItemsLock, ItemsPaste, ItemsPasteStyle, ItemsPasteText, ItemsSync, ItemsSyncedCopy, ItemsUnsync,
};
use fc_core::{BoardId, Command, Id, Outcome, V2};
use std::collections::HashSet;
use std::path::Path;
use crate::i18n::trf;

const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const COMMAND_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

/// Duplicate, delete, lock, paste style and layer order of the selection. Copy, cut and paste arrive as egui
/// events, not keys (see [`handle`]).
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "edit.duplicate",
        name: "Duplicate",
        group: Group::Edit,
        keys: Keys::Consume(&[command(Key::D)]),
        scope: Scope::Canvas,
        run: duplicate_selection,
    },
    Binding {
        id: "edit.delete",
        name: "Delete",
        group: Group::Edit,
        keys: Keys::Pressed(&[Key::Delete, Key::Backspace]),
        scope: Scope::Canvas,
        run: delete_selection,
    },
    Binding {
        id: "edit.lock",
        name: "Lock or unlock",
        group: Group::Edit,
        keys: Keys::Consume(&[KeyboardShortcut::new(COMMAND_SHIFT, Key::L)]),
        scope: Scope::Canvas,
        run: toggle_lock,
    },
    Binding {
        id: "edit.paste_style",
        name: "Paste style",
        group: Group::Edit,
        keys: Keys::Consume(&[KeyboardShortcut::new(COMMAND_ALT, Key::V)]),
        scope: Scope::Canvas,
        run: paste_style,
    },
    Binding {
        id: "edit.paste_replace",
        name: "Paste to replace",
        group: Group::Edit,
        keys: Keys::Consume(&[KeyboardShortcut::new(COMMAND_SHIFT, Key::R)]),
        scope: Scope::Canvas,
        run: design::replace_selection,
    },
    Binding {
        id: "edit.bring_forward",
        name: "Bring forward",
        group: Group::Edit,
        keys: Keys::Consume(&[
            KeyboardShortcut::new(COMMAND_SHIFT, Key::ArrowUp),
            KeyboardShortcut::new(Modifiers::COMMAND, Key::CloseBracket),
        ]),
        scope: Scope::Canvas,
        run: |app| reorder(app, Order::Forward),
    },
    Binding {
        id: "edit.send_backward",
        name: "Send backward",
        group: Group::Edit,
        keys: Keys::Consume(&[
            KeyboardShortcut::new(COMMAND_SHIFT, Key::ArrowDown),
            KeyboardShortcut::new(Modifiers::COMMAND, Key::OpenBracket),
        ]),
        scope: Scope::Canvas,
        run: |app| reorder(app, Order::Backward),
    },
];

/// Names the toast's "Make synced" action (`toast::take_clicked`).
const SYNC_OFFER_KEY: &str = "duplicate-make-synced";

/// The last internal copy, the image the OS clipboard is still waiting for, and the duplicate that can still
/// become a synced copy.
#[derive(Default)]
pub struct ClipboardState {
    copied: Option<Copied>,
    image_job: Option<os::ImageJob>,
    properties: Option<Box<fc_core::items::clip::design::properties::PropertyClip>>,
    png_job: Option<design::PngJob>,
    sync_offer: Option<SyncOffer>,
}

/// A duplicate made by Ctrl+D that can still become a synced copy: `copies[i]` is the duplicate of `originals[i]`.
struct SyncOffer {
    board: BoardId,
    originals: Vec<Id>,
    copies: Vec<Id>,
    /// `FrankApp::doc_revision` right after the duplicate. Any later change to the board ends the offer, so
    /// making the copies synced can never overwrite something the user did to them.
    revision: u64,
    is_announced: bool,
}

/// One copy or cut: a snapshot of the items, where they came from, and what went on the OS clipboard.
struct Copied {
    clip: Clip,
    /// The originals, for "Paste synced copy".
    board: BoardId,
    items: Vec<Id>,
    fingerprint: os::Fingerprint,
}

/// Copy and cut of the selection when the user pressed Ctrl+C or Ctrl+X on the canvas this frame.
pub fn handle(app: &mut FrankApp, ctx: &egui::Context) {
    os::poll_image(app, ctx);
    design::poll_png(app, ctx);
    answer_sync_offer(app, ctx);
    // A focused text field copies its own text.
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    let (wants_cut, wants_copy) = ctx.input(|input| {
        let has = |wanted: &egui::Event| input.events.iter().any(|event| event == wanted);
        (has(&egui::Event::Cut), has(&egui::Event::Copy))
    });
    if wants_cut {
        cut_selection(app, ctx);
    } else if wants_copy {
        copy_selection(app, ctx);
    }
}

/// Copies the selection. Returns whether anything was copied (board cards can't be).
pub fn copy_selection(app: &mut FrankApp, ctx: &egui::Context) -> bool {
    if app.sel.items.is_empty() {
        return false;
    }
    let clip = Clip::copy(&app.doc, &app.sel.items);
    if clip.is_empty() {
        app.status = "Board cards can't be copied: drag them, or use Move to board".to_owned();
        return false;
    }
    let text = os::text_for(app, &clip);
    ctx.copy_text(text.clone());
    app.clipboard_ui.image_job = os::start_image_copy(app, &clip);
    let count = clip.items.len();
    app.clipboard_ui.copied = Some(Copied {
        clip,
        board: app.current,
        items: app.sel.items.clone(),
        fingerprint: os::Fingerprint::of_text(text),
    });
    app.status = trf("Copied {}", &[&count_text(count)]);
    true
}

/// Copies the selection, then deletes what can be deleted (locked items stay, board cards aren't copied).
pub fn cut_selection(app: &mut FrankApp, ctx: &egui::Context) {
    if !copy_selection(app, ctx) {
        return;
    }
    if crate::design::is_design_board(app) && design::has_design_clip(app) {
        design::cut_copied(app);
        return;
    }
    let count = app.clipboard_ui.copied.as_ref().map_or(0, |copied| copied.clip.items.len());
    if let Some(kept) = delete_unlocked(app) {
        app.status = format!("Cut {}{}", count_text(count), kept_note(kept));
    }
}

/// Pastes our clip for a paste event, if the OS clipboard still holds our copy. Returns `false` when the event is
/// newer content for the import (called by `import::handle_paste` before it looks at the event).
pub fn paste_event(app: &mut FrankApp, event: &egui::Event, at: V2) -> bool {
    let Some(copied) = &app.clipboard_ui.copied else { return false };
    let is_ours = match event {
        egui::Event::Paste(text) => copied.fingerprint.matches_text(text),
        egui::Event::PasteImage(image) => copied.fingerprint.matches_image(image),
        _ => false,
    };
    if is_ours {
        if crate::design::is_design_board(app) && design::has_design_clip(app) {
            design::paste_auto(app);
        } else {
            paste_clip(app, at);
        }
    }
    is_ours
}

/// Pastes text copied in another app at `at` (world units): a note, or for a single web address the card
/// `web::add_url` makes (a link card, web video or map with its preview fetched, or an image downloaded).
pub fn paste_text(app: &mut FrankApp, text: &str, at: V2) {
    if text.trim().is_empty() {
        return;
    }
    // On a design space, SVG and HTML from another tool become layers (I7.3); elsewhere SVG is an image card.
    if crate::design::import_layers::paste(app, text, at) {
        return;
    }
    if let Some(markup) = fc_core::svg::pasted_svg(text) {
        paste_svg(app, markup, at);
        return;
    }
    // An invite to a live session opens the Join window instead of becoming a link card.
    if let Some(invite) = fc_core::deep_link::JoinLink::parse_pasted(text) {
        crate::collab::ui::prompt_join(app, invite);
        return;
    }
    if crate::web::looks_like_url(text) {
        crate::web::add_url(app, text, at);
        return;
    }
    let paste = ItemsPasteText { board: app.current, text: text.to_owned(), at: Some(at) };
    if let Ok(outcome) = app.dispatch(Command::Items(ItemsCommand::PasteText(paste))) {
        select_new(app, &outcome);
        app.status = "Pasted".to_owned();
    }
}

/// SVG markup copied as text (a drawing program's "Copy as SVG", a web page's source): imported like an `.svg` file,
/// so it is sanitised, stored by its content and becomes the same image card (I7.3).
fn paste_svg(app: &mut FrankApp, markup: &str, at: V2) {
    let name = "Pasted SVG.svg".to_owned();
    let source = crate::import::Source::Bytes { bytes: markup.as_bytes().to_vec(), ext: "svg".into(), name };
    crate::import::import_sources(app, vec![source], at, 0);
}

/// "Paste" in the canvas menu: whatever the OS clipboard holds, at `at` (world units).
pub fn paste_at(app: &mut FrankApp, at: V2) {
    let Some(content) = os::read() else {
        app.status = "The clipboard is empty".to_owned();
        return;
    };
    if app.clipboard_ui.copied.as_ref().is_some_and(|copied| copied.fingerprint.matches(&content)) {
        if crate::design::is_design_board(app) && design::has_design_clip(app) {
            design::paste_here(app, at);
        } else {
            paste_clip(app, at);
        }
        return;
    }
    match content {
        os::Content::Text(text) => match crate::import::parse_path_list(&text, Path::is_file) {
            Some(paths) => crate::import::import_paths(app, &paths, at),
            None => paste_text(app, &text, at),
        },
        // The copy worker encodes the PNG; a screenshot takes too long for the frame loop.
        os::Content::Image(image) => {
            let source = crate::import::Source::Picture { image: image.into(), name: "Pasted image".into() };
            crate::import::import_sources(app, vec![source], at, 0);
        }
    }
}

fn paste_clip(app: &mut FrankApp, at: V2) {
    let Some(copied) = &app.clipboard_ui.copied else { return };
    let paste = ItemsPaste { board: app.current, clip: copied.clip.clone(), at: Some(at) };
    if let Ok(outcome) = app.dispatch(Command::Items(ItemsCommand::Paste(paste))) {
        select_new(app, &outcome);
        app.status = trf("Pasted {}", &[&count_text(app.sel.items.len())]);
    }
}

/// Whether something was copied in this app (it may be stale: the paste entries check when clicked).
pub fn has_copy(app: &FrankApp) -> bool {
    app.clipboard_ui.copied.is_some()
}

/// Whether the OS clipboard still holds our last copy, so "Paste style" and "Paste synced copy" may use it.
pub fn has_fresh_copy(app: &FrankApp) -> bool {
    let Some(copied) = &app.clipboard_ui.copied else { return false };
    os::read().is_some_and(|content| copied.fingerprint.matches(&content))
}

/// Gives the selection the style of the first copied item (Ctrl+Alt+V).
pub fn paste_style(app: &mut FrankApp) {
    if crate::design::is_design_board(app) && app.clipboard_ui.properties.is_some() {
        design::paste_properties(app, Default::default());
        return;
    }
    if app.sel.items.is_empty() {
        return;
    }
    let style = app.clipboard_ui.copied.as_ref().and_then(|copied| copied.clip.items.first()).map(|i| i.style.clone());
    let Some(style) = style.filter(|_| has_fresh_copy(app)) else {
        app.status = "Copy an item first, then paste its style".to_owned();
        return;
    };
    let paste = ItemsPasteStyle { board: app.current, items: app.sel.items.clone(), style };
    if app.dispatch(Command::Items(ItemsCommand::PasteStyle(paste))).is_ok() {
        app.status = "Pasted the style".to_owned();
    }
}

/// "Paste synced copy" in the canvas menu: synced copies of the copied items at `at`, on the board on screen.
pub fn paste_synced_copy(app: &mut FrankApp, at: V2) {
    let Some(copied) = app.clipboard_ui.copied.as_ref().filter(|_| has_fresh_copy(app)) else {
        app.status = "Copy items first, then paste synced copies".to_owned();
        return;
    };
    let copy = ItemsSyncedCopy { board: copied.board, items: copied.items.clone(), to: Some(app.current), at: Some(at) };
    if let Ok(outcome) = app.dispatch(Command::Items(ItemsCommand::SyncedCopy(copy))) {
        select_new(app, &outcome);
    }
}

/// Synced copies of the selection next to it (context menu "Synced copy").
pub fn synced_copy_selection(app: &mut FrankApp) {
    let items = app.sel.items.clone();
    if items.is_empty() {
        return;
    }
    let copy = ItemsSyncedCopy { board: app.current, items, to: None, at: None };
    if let Ok(outcome) = app.dispatch(Command::Items(ItemsCommand::SyncedCopy(copy))) {
        select_new(app, &outcome);
    }
}

/// Breaks the sync of the selected synced copies (context menu "Break sync").
pub fn unsync_selection(app: &mut FrankApp) {
    let synced: Vec<Id> = app.sel.items.iter().copied().filter(|id| is_synced(app, *id)).collect();
    if synced.is_empty() {
        return;
    }
    let unsync = ItemsUnsync { board: app.current, items: synced };
    if app.dispatch(Command::Items(ItemsCommand::Unsync(unsync))).is_ok() {
        app.status = "Not synced any more".to_owned();
    }
}

pub fn is_synced(app: &FrankApp, item: Id) -> bool {
    app.doc.item(item).is_some_and(|found| found.synced.is_some())
}

/// Duplicates the selection (Ctrl+D) and selects the copies.
pub fn duplicate_selection(app: &mut FrankApp) {
    duplicate(app, None);
}

/// Duplicates the selection in place and selects the copies, so a drag that is starting moves the copies and
/// leaves the originals behind (Alt+drag, DR4.5.1). Returns whether anything was duplicated. `canvas/drag.rs`
/// calls it when a move drag begins with Alt held.
pub fn duplicate_in_place(app: &mut FrankApp) -> bool {
    duplicate(app, Some(V2::ZERO))
}

fn duplicate(app: &mut FrankApp, offset: Option<V2>) -> bool {
    let items = app.sel.items.clone();
    if items.is_empty() {
        return false;
    }
    // A main component duplicates as an instance of itself (C3.5); a variant of a set as one more variant (core).
    if crate::design::component_actions::duplicate_mains_as_instances(app, &items, offset.is_some()) {
        return true;
    }
    // A design space's card duplicates as another card of the same space (DR5.21.13), not in place.
    let space_cards = match offset {
        None => crate::boards::space_card::duplicate_space_cards(app, &items),
        Some(_) => Vec::new(),
    };
    let selected = items.clone();
    let duplicate = command::ItemsDuplicate { board: app.current, items, offset };
    match app.dispatch(Command::ItemsDuplicate(duplicate)) {
        Ok(mut outcome) if !outcome.items.is_empty() || !space_cards.is_empty() => {
            if offset.is_none() && space_cards.is_empty() {
                offer_synced_copy(app, &selected, &outcome.items);
            }
            outcome.items.extend(space_cards);
            select_new(app, &outcome);
            true
        }
        Ok(_) | Err(_) => false,
    }
}

/// Remembers that `created` (the duplicates of `selected`, in board order) can become synced copies, when the
/// Helpers setting is on and every item can be synced. A selection with walls or attached drawings duplicates more
/// items than were selected, so it pairs up no more and isn't offered. Design spaces never offer it: a layer there
/// is a node of a tree, and Ctrl+D is a routine edit rather than a copy to keep in step.
fn offer_synced_copy(app: &mut FrankApp, selected: &[Id], created: &[Id]) {
    if !crate::prefs::get().offers_synced_copy_on_duplicate || crate::design::is_design_board(app) {
        return;
    }
    let wanted: HashSet<Id> = selected.iter().copied().collect();
    let originals: Vec<Id> = app.doc.items.iter().filter(|item| wanted.contains(&item.id)).map(|item| item.id).collect();
    let can_all_sync = originals.iter().all(|id| app.doc.item(*id).is_some_and(|item| can_sync(&item.kind)));
    if originals.len() != created.len() || originals.is_empty() || !can_all_sync {
        return;
    }
    let offer = SyncOffer {
        board: app.current,
        originals,
        copies: created.to_vec(),
        revision: app.doc_revision,
        is_announced: false,
    };
    app.clipboard_ui.sync_offer = Some(offer);
}

/// Once a frame: raises the offer's toast, makes the copies synced when "Make synced" was pressed, and drops an
/// offer the board has moved past.
fn answer_sync_offer(app: &mut FrankApp, ctx: &egui::Context) {
    let was_pressed = toast::take_clicked(ctx, SYNC_OFFER_KEY);
    let Some(offer) = &mut app.clipboard_ui.sync_offer else {
        if was_pressed {
            app.status = "Too late for that: use Synced copy in the item menu".to_owned();
        }
        return;
    };
    let is_current = offer.board == app.current && offer.revision == app.doc_revision;
    if !is_current {
        app.clipboard_ui.sync_offer = None;
        if was_pressed {
            app.status = "The board changed: use Synced copy in the item menu".to_owned();
        }
        return;
    }
    if was_pressed {
        let sync = ItemsSync { board: offer.board, items: offer.copies.clone(), with: offer.originals.clone() };
        app.clipboard_ui.sync_offer = None;
        if app.dispatch(Command::Items(ItemsCommand::Sync(sync))).is_ok() {
            app.status = "Now synced: editing one changes the other".to_owned();
        }
        return;
    }
    if !offer.is_announced {
        offer.is_announced = true;
        let message = format!("Duplicated {}", count_text(offer.copies.len()));
        toast::push(ctx, Toast::info(message).with_action("Make synced", SYNC_OFFER_KEY));
    }
}

/// Deletes the selected link and items (Delete, Backspace). Locked items stay, and the status line says so.
/// Deleting a wall deletes its cards; deleting a board card deletes that board and everything inside it.
pub fn delete_selection(app: &mut FrankApp) {
    if let Some(kept) = delete_unlocked(app) {
        app.status = format!("Deleted{}", kept_note(kept));
    }
}

/// Deletes the selected link and unlocked items; the locked ones stay selected. Returns how many stayed, or
/// `None` when nothing was deleted (nothing selected, or the error is on the status line).
fn delete_unlocked(app: &mut FrankApp) -> Option<usize> {
    let board = app.current;
    let link = app.sel.link.take();
    let selected = std::mem::take(&mut app.sel.items);
    if link.is_none() && selected.is_empty() {
        return None;
    }
    let (locked, unlocked): (Vec<Id>, Vec<Id>) = selected.into_iter().partition(|id| is_locked(app, *id));
    if link.is_none() && unlocked.is_empty() {
        app.sel.items = locked;
        app.status = "Locked items can't be deleted: unlock them first (Ctrl+Shift+L)".to_owned();
        return None;
    }
    let mut is_ok = true;
    if let Some(link) = link {
        is_ok &= app.dispatch(Command::LinkDelete(command::LinkDelete { board, link })).is_ok();
    }
    // A design space's card goes and its space stays (DR5.21.9).
    let unlocked = crate::boards::space_card::delete_space_cards(app, unlocked);
    // A layer inside an instance can't go: `design_apply` `delete` hides it and the instance records the change.
    let unlocked = crate::design::component_actions::hide_layers_of_instances(app, unlocked);
    if !unlocked.is_empty() {
        is_ok &= app.dispatch(Command::ItemsDelete(command::ItemsDelete { board, items: unlocked })).is_ok();
    }
    let kept = locked.len();
    app.sel.items = locked;
    if is_ok { Some(kept) } else { None }
}

/// " · kept 2 items (locked)" when locked items stayed, else nothing.
fn kept_note(kept: usize) -> String {
    match kept {
        0 => String::new(),
        count => format!(" · kept {} (locked; unlock to delete)", count_text(count)),
    }
}

pub fn is_locked(app: &FrankApp, item: Id) -> bool {
    app.doc.item(item).is_some_and(|found| found.is_locked)
}

/// Locks the selection, or unlocks it when every selected item is locked already (Ctrl+Shift+L).
pub fn toggle_lock(app: &mut FrankApp) {
    let items = app.sel.items.clone();
    if items.is_empty() {
        return;
    }
    let is_locked = !items.iter().all(|id| self::is_locked(app, *id));
    let lock = ItemsLock { board: app.current, items, is_locked };
    if app.dispatch(Command::Items(ItemsCommand::Lock(lock))).is_ok() {
        app.status = if is_locked { "Locked".to_owned() } else { "Unlocked".to_owned() };
    }
}

/// Moves the selection in the layer order (Ctrl+Shift+↑ / ↓, context menu).
pub fn reorder(app: &mut FrankApp, to: Order) {
    let items = app.sel.items.clone();
    if items.is_empty() {
        return;
    }
    // An error (an item vanished) is on the status line.
    let _ = app.dispatch(Command::ItemsReorder(command::ItemsReorder { board: app.current, items, to }));
}

/// Selects what a command created, without the cards stacked in a created wall (they move with it).
fn select_new(app: &mut FrankApp, outcome: &Outcome) {
    let created: HashSet<Id> = outcome.items.iter().copied().collect();
    let nested: HashSet<_> = app.doc.items.iter().filter(|item| {
        item.parent.or(item.group).or(item.frame).is_some_and(|parent| created.contains(&parent))
    }).map(|item| item.id).collect();
    let top_level: Vec<Id> = outcome.items.iter().copied().filter(|id| !nested.contains(id)).collect();
    app.sel.items = top_level;
    app.sel.link = None;
}

fn count_text(count: usize) -> String {
    crate::i18n::tr_count(count, "{} item", "{} items")
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod variable_tests;
