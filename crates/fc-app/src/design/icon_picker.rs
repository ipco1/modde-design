//! The icon picker of a design space: a search over the 1,512 vendored Phosphor regular icons
//! (`fc_core::kinds::icon::search`, the same as MCP's `icon_search`) and a grid of results. A click on an icon
//! puts it in the selected frame (or the frame the selection is in, else the frame at the middle of the view, else
//! the board), centred there, and selects it; with an icon selected, it changes that icon instead.
//!
//! Both are one `design_apply` Command: an `insert` of an `icon` node, or an `update` of its `icon`. Opened from
//! the Shapes group of the toolbar ("Icon") and from a selected icon's properties ("Change icon").

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize, TooltipExt};
use eframe::egui::{self, Rect, Sense, Ui, vec2};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef, NodeSpec, NodeType};
use fc_core::design_tree::apply::{InsertOp, UpdateOp};
use fc_core::design_tree::spec::Dimension;
use fc_core::kinds::frame::is_frame;
use fc_core::kinds::icon::{self, MAX_RESULTS};
use fc_core::{Command, Id, ItemKind, V2};

/// The grid: columns, the side of a cell and of the icon drawn in it (screen points, 4 px grid).
const COLUMNS: usize = 8;
const CELL_SIDE: f32 = 40.0;
const ICON_SIDE: f32 = 24.0;
const WINDOW_WIDTH: f32 = COLUMNS as f32 * CELL_SIDE;
const GRID_HEIGHT: f32 = 320.0;
/// Side of a new icon (world units).
const NEW_ICON_SIDE: f32 = 24.0;
/// The colour of a new icon: the kit's `text/primary`.
// ponytail: no kit default for a Design icon's colour; the text colour is the lead's choice.
const NEW_ICON_COLOR: &str = "#18181B";

/// The picker's view state (`DesignState::icon_picker`).
#[derive(Default)]
pub struct IconPickerState {
    pub is_open: bool,
    query: String,
    /// The query the results were found for, and the results: a search scores every icon, so it runs only when
    /// the query changes.
    results: Option<(String, Vec<&'static str>)>,
}

/// Opens the picker.
pub fn open(app: &mut FrankApp) {
    app.design_ui.icon_picker.is_open = true;
}

/// Draws the picker while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.design_ui.icon_picker.is_open || !super::is_design_board(app) {
        return;
    }
    let target = selected_icon(app);
    let title = if target.is_some() { "Change icon" } else { "Icons" };
    let mut picked = None;
    let mut is_closed = false;
    let state = &mut app.design_ui.icon_picker;
    let modal = egui::Modal::new(egui::Id::unique("fc-design-icons"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            ui.horizontal(|ui| {
                let text = egui::RichText::new(title).font(theme::semibold(theme::UI_LG));
                ui.label(text.color(theme::text_primary()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    is_closed = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked();
                });
            });
            let search = widgets::Input::search(&mut state.query).hint("Search Phosphor icons").width(WINDOW_WIDTH);
            let response = search.show(ui);
            if !response.has_focus() && state.results.is_none() {
                response.request_focus();
            }
            let results = results(state);
            picked = grid(ui, results);
        });
    if is_closed || modal.should_close() {
        app.design_ui.icon_picker.is_open = false;
    }
    let Some(name) = picked else { return };
    app.design_ui.icon_picker.is_open = false;
    match target {
        Some(id) => change_icon(app, id, name),
        None => insert_icon(app, name),
    }
}

/// The results for the query, searched again only when it changed.
fn results(state: &mut IconPickerState) -> &[&'static str] {
    let is_stale = state.results.as_ref().is_none_or(|(query, _)| *query != state.query);
    if is_stale {
        let found = icon::search(&state.query, MAX_RESULTS);
        state.results = Some((state.query.clone(), found));
    }
    state.results.as_ref().map_or(&[], |(_, found)| found.as_slice())
}

/// The grid of icons. Returns the one clicked.
fn grid(ui: &mut Ui, names: &[&'static str]) -> Option<&'static str> {
    if names.is_empty() {
        ui.label(egui::RichText::new("No icon by that name").color(theme::text_secondary()));
        return None;
    }
    let mut picked = None;
    egui::ScrollArea::vertical().max_height(GRID_HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
        for row in names.chunks(COLUMNS) {
            let (row_rect, _) = ui.allocate_exact_size(vec2(WINDOW_WIDTH, CELL_SIDE), Sense::hover());
            for (column, name) in row.iter().enumerate() {
                let cell_min = row_rect.min + vec2(column as f32 * CELL_SIDE, 0.0);
                let cell = Rect::from_min_size(cell_min, egui::Vec2::splat(CELL_SIDE));
                let cell_id = ui.scope_id().with(("icon", *name));
                let response = ui.interact(cell, cell_id, Sense::click()).tooltip(*name);
                if response.hovered() {
                    ui.painter().rect_filled(cell, theme::RADIUS_MD, theme::bg_hover());
                }
                if let Some(svg) = icon::svg(name) {
                    let icon_rect = Rect::from_center_size(cell.center(), egui::Vec2::splat(ICON_SIDE));
                    crate::icons::paint_svg(ui.painter(), icon_rect, name, svg.as_bytes(), theme::icon_default());
                }
                if response.clicked() {
                    picked = Some(*name);
                }
            }
        }
    });
    picked
}

/// The selected layer when it is one icon (the picker then changes it).
fn selected_icon(app: &FrankApp) -> Option<Id> {
    let id = app.sel.single()?;
    matches!(app.doc.item(id)?.kind, ItemKind::Icon(_)).then_some(id)
}

fn change_icon(app: &mut FrankApp, id: Id, name: &str) {
    let props = NodeProps { icon: Some(name.to_owned()), ..Default::default() };
    let update = DesignOp::Update(UpdateOp { node: NodeRef::Id(id), props });
    let apply = DesignApply { board: app.current, ops: vec![update] };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
}

/// Puts the icon in the frame the user is working in, centred there (or at the middle of the view on the board).
fn insert_icon(app: &mut FrankApp, name: &str) {
    let parent = target_frame(app);
    let view_center = app.canvas.cam.to_world(app.canvas.rect, app.canvas.rect.center());
    let parent_box = parent.and_then(|frame| app.doc.item(frame)).map(|frame| frame.transform.aabb());
    let center = parent_box.map_or(view_center, |frame| (frame.min + frame.max) * 0.5);
    let origin = parent_box.map_or(V2::ZERO, |frame| frame.min);
    let corner = center - fc_core::v2(NEW_ICON_SIDE, NEW_ICON_SIDE) * 0.5 - origin;
    let props = NodeProps {
        icon: Some(name.to_owned()),
        x: Some(corner.x),
        y: Some(corner.y),
        width: Some(Dimension::Fixed(NEW_ICON_SIDE)),
        height: Some(Dimension::Fixed(NEW_ICON_SIDE)),
        color: Some(fc_core::design_tree::spec::ColorValue::Text(NEW_ICON_COLOR.to_owned())),
        ..Default::default()
    };
    let node =
        NodeSpec { node_type: NodeType::Icon, key: None, props, children: Vec::new(), component: Default::default() };
    let insert = DesignOp::Insert(InsertOp { parent: parent.map(NodeRef::Id), index: None, node });
    let apply = DesignApply { board: app.current, ops: vec![insert] };
    let Ok(outcome) = app.dispatch(Command::Design(DesignCommand::Apply(apply))) else { return };
    if let Some(&id) = outcome.items.first() {
        app.sel.set(id);
    }
}

/// The selected frame, else the frame the selected layer is in, else the top-level frame at the middle of the view.
fn target_frame(app: &FrankApp) -> Option<Id> {
    if let Some(id) = app.sel.items.first()
        && let Some(item) = app.doc.item(*id)
    {
        if is_frame(&item.kind) {
            return Some(*id);
        }
        if item.frame.is_some() {
            return item.frame;
        }
    }
    let view_center = app.canvas.cam.to_world(app.canvas.rect, app.canvas.rect.center());
    fc_core::kinds::frame::frame_at(&app.doc, view_center, &Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::canvas_tests::Harness;
    use fc_core::kinds::Frame;
    use fc_core::v2;

    #[test]
    fn a_picked_icon_goes_into_the_selected_frame_centred_and_a_second_pick_changes_it() {
        let mut harness = Harness::new("icon-picker");
        let frame = harness.create(ItemKind::Frame(Frame::default()), v2(100.0, 100.0), v2(200.0, 100.0));
        harness.app.sel.set(frame);
        insert_icon(&mut harness.app, "house");
        let id = harness.app.sel.single().expect("the new icon is selected");
        let item = harness.app.doc.item(id).unwrap();
        assert_eq!(item.frame, Some(frame));
        assert_eq!(item.transform.pos, v2(100.0, 100.0));
        assert_eq!(selected_icon(&harness.app), Some(id));
        change_icon(&mut harness.app, id, "gear");
        let ItemKind::Icon(icon) = &harness.app.doc.item(id).unwrap().kind else { panic!("an icon") };
        assert_eq!(icon.name, "gear");
    }

    #[test]
    fn the_search_runs_again_only_when_the_query_changes() {
        let mut state = IconPickerState { query: "house".into(), ..Default::default() };
        assert!(results(&mut state).contains(&"house"));
        state.query = "gear".into();
        assert!(results(&mut state).contains(&"gear"));
        assert_eq!(state.results.as_ref().map(|(query, _)| query.as_str()), Some("gear"));
    }
}
