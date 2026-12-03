//! The actions menu of a design space (Ctrl+/, Figma's "Actions"): a search box over every Design action, with
//! its shortcut, that runs the one picked. Each entry runs the same function as its key, toolbar button or panel
//! row, so it emits the same Commands; the menu itself changes nothing.

use crate::app::FrankApp;
use crate::canvas;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::tool::{TOOLS, Tool};
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Key};
use fc_core::arrange::{AlignEdge, Axis};
use fc_core::command::Order;
use fc_core::design_tree::flip::FlipAxis;
use fc_core::vector::BooleanOp;

/// Width of the menu and the height of its list (screen points).
const MENU_WIDTH: f32 = 420.0;
const LIST_HEIGHT: f32 = 360.0;

pub const BINDINGS: &[Binding] = &[Binding {
    id: "design.actions",
    name: "Actions menu",
    group: Group::Design,
    keys: Keys::Consume(&[crate::shortcuts::command(Key::Slash)]),
    scope: Scope::Canvas,
    run: open,
}];

/// One action of the menu.
struct Action {
    name: &'static str,
    /// The key that does the same, as the shortcuts window writes it; empty when there is none.
    keys: &'static str,
    run: fn(&mut FrankApp),
}

/// Every Design action that isn't a tool (the tools come from `tool::TOOLS`, with their keys).
const ACTIONS: &[Action] = &[
    Action { name: "Add auto layout", keys: "Shift+A", run: super::add_auto_layout },
    Action { name: "Group selection", keys: "Ctrl+G", run: |app| super::groups::group_selection(app, false) },
    Action { name: "Use as mask", keys: "Ctrl+Alt+M", run: |app| super::groups::group_selection(app, true) },
    Action { name: "Ungroup", keys: "Ctrl+Shift+G", run: super::groups::ungroup_selection },
    Action { name: "Flatten", keys: "Ctrl+E", run: super::groups::flatten_selection },
    Action { name: "Outline stroke", keys: "Ctrl+Alt+O", run: super::groups::outline_selection },
    Action { name: "Union selection", keys: "", run: |app| super::groups::combine_selection(app, BooleanOp::Union) },
    Action {
        name: "Subtract selection",
        keys: "",
        run: |app| super::groups::combine_selection(app, BooleanOp::Subtract),
    },
    Action {
        name: "Intersect selection",
        keys: "",
        run: |app| super::groups::combine_selection(app, BooleanOp::Intersect),
    },
    Action {
        name: "Exclude selection",
        keys: "",
        run: |app| super::groups::combine_selection(app, BooleanOp::Exclude),
    },
    Action {
        name: "Flip horizontal",
        keys: "Shift+H",
        run: |app| super::keys::flip_selection(app, FlipAxis::Horizontal),
    },
    Action { name: "Flip vertical", keys: "Shift+V", run: |app| super::keys::flip_selection(app, FlipAxis::Vertical) },
    Action { name: "Rename layers…", keys: "Ctrl+R", run: super::keys::open_rename },
    Action {
        name: "Select next sibling",
        keys: "Tab",
        run: |app| super::keys::select_sibling(app, super::keys::Step::Next),
    },
    Action {
        name: "Select previous sibling",
        keys: "Shift+Tab",
        run: |app| super::keys::select_sibling(app, super::keys::Step::Previous),
    },
    Action { name: "Align left", keys: "Alt+A", run: |app| align(app, AlignEdge::Left) },
    Action { name: "Align horizontal centres", keys: "Alt+H", run: |app| align(app, AlignEdge::Center) },
    Action { name: "Align right", keys: "Alt+D", run: |app| align(app, AlignEdge::Right) },
    Action { name: "Align top", keys: "Alt+W", run: |app| align(app, AlignEdge::Top) },
    Action { name: "Align vertical centres", keys: "Alt+V", run: |app| align(app, AlignEdge::Middle) },
    Action { name: "Align bottom", keys: "Alt+S", run: |app| align(app, AlignEdge::Bottom) },
    Action {
        name: "Distribute horizontal spacing",
        keys: "Alt+Shift+H",
        run: |app| super::figma_keys::distribute_selection(app, Axis::Horizontal),
    },
    Action {
        name: "Distribute vertical spacing",
        keys: "Alt+Shift+V",
        run: |app| super::figma_keys::distribute_selection(app, Axis::Vertical),
    },
    Action { name: "Remove auto layout", keys: "Alt+Shift+A", run: super::figma_keys::remove_auto_layout },
    Action {
        name: "Bring to front",
        keys: "Ctrl+Shift+]",
        run: |app| crate::clipboard::reorder(app, Order::Front),
    },
    Action {
        name: "Send to back",
        keys: "Ctrl+Shift+[",
        run: |app| crate::clipboard::reorder(app, Order::Back),
    },
    Action { name: "Toggle outlines", keys: "Ctrl+Shift+O", run: super::overlay::toggle_outlines },
    Action { name: "Duplicate", keys: "Ctrl+D", run: crate::clipboard::duplicate_selection },
    Action { name: "Delete", keys: "Delete", run: crate::clipboard::delete_selection },
    Action { name: "Undo", keys: "Ctrl+Z", run: FrankApp::undo },
    Action { name: "Redo", keys: "Ctrl+Shift+Z", run: FrankApp::redo },
    Action { name: "Export as SVG…", keys: "", run: super::export::export_selection_to_file },
    Action { name: "Export as code…", keys: "", run: super::code_export::open },
    Action { name: "Variables…", keys: "", run: super::variables::open },
    Action { name: "Insert icon…", keys: "", run: super::icon_picker::open },
    Action { name: "Place image or video…", keys: "Ctrl+Shift+K", run: crate::import::open_file_dialog },
    Action { name: "Show or hide layout guides", keys: "Ctrl+Shift+4", run: super::layout_guides::toggle },
    Action { name: "Zoom in", keys: "Ctrl+=", run: |app| app.canvas.zoom_by_step(2.0) },
    Action { name: "Zoom out", keys: "Ctrl+-", run: |app| app.canvas.zoom_by_step(0.5) },
    Action { name: "Zoom to 100%", keys: "Shift+0", run: |app| app.canvas.set_zoom_centered(1.0) },
    Action { name: "Zoom to fit", keys: "Shift+1", run: canvas::request_fit },
];

/// The menu's state: open or not, and the search.
#[derive(Default)]
pub struct ActionsState {
    pub is_open: bool,
    query: String,
    is_focused: bool,
}

/// Opens the menu (Ctrl+/) in a design space.
pub fn open(app: &mut FrankApp) {
    if super::is_design_board(app) {
        app.design_ui.actions = ActionsState { is_open: true, ..ActionsState::default() };
    }
}

fn align(app: &mut FrankApp, edge: AlignEdge) {
    super::figma_keys::align_selection(app, edge);
}

/// What a row of the menu runs: a tool or an action.
#[derive(Clone, Copy)]
enum Entry {
    Tool(Tool),
    Action(fn(&mut FrankApp)),
}

/// Draws the menu while it is open, and runs the entry picked.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.design_ui.actions.is_open {
        return;
    }
    let mut picked = None;
    let state = &mut app.design_ui.actions;
    let modal = egui::Modal::new(egui::Id::unique("fc-design-actions"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(MENU_WIDTH);
            let search = egui::TextEdit::singleline(&mut state.query).hint_text("Search actions");
            let search = search.desired_width(f32::INFINITY);
            let response = ui.add(search);
            if !state.is_focused {
                response.request_focus();
                state.is_focused = true;
            }
            let rows = matching(&state.query);
            let is_enter = ui.input(|input| input.key_pressed(Key::Enter));
            if is_enter && let Some((_, _, entry)) = rows.first() {
                picked = Some(*entry);
            }
            egui::ScrollArea::vertical().max_height(LIST_HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
                for (name, keys, entry) in &rows {
                    if widgets::menu_row(ui, MenuRowKind::Default, None, name, keys).clicked() {
                        picked = Some(*entry);
                    }
                }
                if rows.is_empty() {
                    ui.label(egui::RichText::new("No action by that name").color(theme::text_secondary()));
                }
            });
        });
    if modal.should_close() || picked.is_some() {
        app.design_ui.actions = ActionsState::default();
    }
    match picked {
        Some(Entry::Tool(tool)) => app.set_tool(tool),
        Some(Entry::Action(run)) => run(app),
        None => {}
    }
}

/// The tools and actions whose name holds every word of `query`, ignoring case; all of them for an empty query.
fn matching(query: &str) -> Vec<(String, String, Entry)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let is_match = |name: &str| {
        let name = name.to_lowercase();
        words.iter().all(|word| name.contains(word.as_str()))
    };
    let is_design_tool = |tool: Tool| crate::toolbar::is_tool_on_bar(crate::toolbar::DESIGN_BAR, tool);
    let tools = TOOLS.iter().filter(|info| is_design_tool(info.tool) && is_match(info.name)).map(|info| {
        let key = info.key_label();
        (format!("{} tool", info.name), key, Entry::Tool(info.tool))
    });
    let actions = ACTIONS
        .iter()
        .filter(|action| is_match(action.name))
        .map(|action| (action.name.to_owned(), action.keys.to_owned(), Entry::Action(action.run)));
    tools.chain(actions).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_finds_actions_and_tools_by_every_word_typed() {
        let names: Vec<String> = matching("flip").into_iter().map(|(name, _, _)| name).collect();
        assert_eq!(names, ["Flip horizontal", "Flip vertical"]);
        assert!(matching("frame").iter().any(|(name, keys, _)| name == "Frame tool" && keys == "F"));
        assert!(matching("auto LAYOUT").iter().any(|(name, _, _)| name == "Add auto layout"));
        assert!(matching("").len() > ACTIONS.len());
    }
}
