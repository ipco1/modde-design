//! The vector edit bar (kit `Toolbar/VectorEdit`, C5): a floating bar over the path being edited with the tools of
//! `vector_edit.rs` (Move, Pen, Bend, Paint bucket, Cut, Lasso), the handle mirroring choices and Done.
//!
//! The bar is a toolbar, so it follows the theme like the Design toolbar (`bg/elevated`, the active tool in the
//! accent), not the dark selection bars. Two kinds of button have nothing to run yet and are shown off with a tooltip
//! that says why: the paint bucket (a path here is one loop, there are no regions to fill) and the two mirroring
//! choices that let a handle's angle or length differ from its twin (a point keeps one handle, the other side
//! always mirrors it).

use super::vector_edit;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, TooltipExt};
use eframe::egui::{self, Align2, Margin, Order, Pos2, Rect, Ui, pos2};

/// Height of the bar: a 32 px button and the padding on both sides (kit: 48).
pub const BAR_HEIGHT: f32 = theme::TOOL_BUTTON_SIZE + 2.0 * BAR_PADDING;
/// Padding inside the bar and gap between its buttons (kit: 8 and 4).
pub const BAR_PADDING: f32 = 8.0;
pub const BAR_GAP: f32 = 4.0;
/// Space between the path's box and the bar.
const PATH_GAP: f32 = 12.0;
/// Space under the path's box that the selection's size label takes (`Canvas/Selection` paints it while the points are
/// edited), so a bar placed under the path starts below it and doesn't cover it.
const SIZE_LABEL_ROOM: f32 = super::handles::SIZE_LABEL_GAP + super::handles::SIZE_LABEL_HEIGHT;
/// Height of the dividers between button groups (kit: 24).
const DIVIDER_HEIGHT: f32 = 24.0;

/// What a click or a drag on the path does while editing its points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorTool {
    Move,
    Pen,
    Bend,
    Cut,
    Lasso,
}

/// A bar button that picks a tool.
pub struct ToolInfo {
    pub tool: VectorTool,
    pub icon: Icon,
    pub name: &'static str,
    /// The key that picks it, for the tooltip; empty for none.
    pub key: &'static str,
    pub hint: &'static str,
}

/// One place of the tool group, left to right as the kit lays it out.
pub enum Slot {
    Tool(ToolInfo),
    /// A button the app can't run yet: drawn off, with the reason as its tooltip.
    Unavailable { icon: Icon, name: &'static str, reason: &'static str },
}

pub const SLOTS: [Slot; 6] = [
    Slot::Tool(ToolInfo {
        tool: VectorTool::Move,
        icon: Icon::Cursor,
        name: "Move",
        key: "V",
        hint: "Drag points and handles; click a segment to add a point.",
    }),
    Slot::Tool(ToolInfo {
        tool: VectorTool::Pen,
        icon: Icon::PenNib,
        name: "Pen",
        key: "P",
        hint: "Click to add points at the end of the path; click its other end to close it.",
    }),
    Slot::Tool(ToolInfo {
        tool: VectorTool::Bend,
        icon: Icon::BezierCurve,
        name: "Bend",
        key: "",
        hint: "Click a point to switch it between corner and smooth; drag from it to pull its handles out.",
    }),
    Slot::Unavailable {
        icon: Icon::PaintBucket,
        name: "Paint bucket",
        reason: "A path is one loop here, so there are no regions to fill. Use Fill in the properties panel.",
    },
    Slot::Tool(ToolInfo {
        tool: VectorTool::Cut,
        icon: Icon::Scissors,
        name: "Cut",
        key: "X",
        hint: "Click a point or a segment to cut the path there.",
    }),
    Slot::Tool(ToolInfo {
        tool: VectorTool::Lasso,
        icon: Icon::Lasso,
        name: "Lasso",
        key: "Q",
        hint: "Drag around points to select them, then move or delete them together.",
    }),
];

/// How a point's two handles follow each other. A point has one handle and the other side mirrors it, so only the
/// last choice is real.
pub struct MirrorInfo {
    pub icon: Icon,
    pub name: &'static str,
    pub is_available: bool,
    pub hint: &'static str,
}

pub const MIRRORS: [MirrorInfo; 3] = [
    MirrorInfo {
        icon: Icon::VectorTwo,
        name: "No mirroring",
        is_available: false,
        hint: "Not available: a point's two handles always mirror each other.",
    },
    MirrorInfo {
        icon: Icon::VectorThree,
        name: "Mirror angle",
        is_available: false,
        hint: "Not available: a point's two handles always mirror each other's length too.",
    },
    MirrorInfo {
        icon: Icon::ArrowsOutLineHorizontal,
        name: "Mirror angle and length",
        is_available: true,
        hint: "The other handle copies this one's angle and length.",
    },
];

/// The frame of a Design toolbar bar: elevated surface, `radius/xl`, hairline and shadow, 8 px padding.
pub fn bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_elevated())
        .corner_radius(theme::RADIUS_XL)
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .shadow(theme::shadow_md())
        .inner_margin(Margin::same(BAR_PADDING as i8))
}

/// Where the bar goes for a path whose points cover `bounds` on a canvas: centred over the box, or under it when
/// there is no room above (then under the box and the size label that hangs below it). Returns the bar's pivot and the
/// point it is pinned to.
pub fn bar_position(bounds: Rect, canvas: Rect) -> (Align2, Pos2) {
    let room_above = bounds.top() - canvas.top();
    if room_above < BAR_HEIGHT + PATH_GAP * 2.0 {
        (Align2::CENTER_TOP, pos2(bounds.center().x, bounds.bottom() + SIZE_LABEL_ROOM + PATH_GAP))
    } else {
        (Align2::CENTER_BOTTOM, pos2(bounds.center().x, bounds.top() - PATH_GAP))
    }
}

/// Shows the bar while a path's points are being edited.
pub fn show(app: &mut FrankApp, ui: &Ui) {
    let Some(current) = vector_edit::tool(app) else { return };
    let canvas = app.canvas.rect;
    let Some(bounds) = vector_edit::screen_bounds(app, canvas) else { return };
    if !canvas.intersects(bounds) {
        return;
    }
    let (pivot, at) = bar_position(bounds, canvas);
    egui::Area::new(egui::Id::unique("fc-vector-bar"))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(at)
        .constrain_to(canvas)
        .show(ui.ctx(), |ui| {
            bar_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = BAR_GAP;
                    contents(app, ui, current);
                });
            });
        });
}

fn contents(app: &mut FrankApp, ui: &mut Ui, current: VectorTool) {
    for slot in &SLOTS {
        match slot {
            Slot::Tool(info) => {
                let button = widgets::tool_button(ui, info.icon, current == info.tool, false);
                if button.tooltip_with_hint(info.name, info.key, info.hint).clicked() {
                    vector_edit::set_tool(app, info.tool);
                }
            }
            Slot::Unavailable { icon, name, reason } => {
                ui.add_enabled_ui(false, |ui| widgets::tool_button(ui, *icon, false, false).tooltip_with_hint(name, "", reason));
            }
        }
    }
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    for mirror in &MIRRORS {
        ui.add_enabled_ui(mirror.is_available, |ui| {
            let is_current = mirror.is_available;
            widgets::tool_button(ui, mirror.icon, is_current, false).tooltip_with_hint(mirror.name, "", mirror.hint)
        });
    }
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    let done = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Done");
    if done.tooltip_with_shortcut("Stop editing points", "Enter").clicked() {
        vector_edit::exit(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::canvas_tests::Harness;
    use eframe::egui::{Modifiers, vec2};
    use fc_core::{Command, ItemKind, PathPoint, V2, command, v2};

    fn names() -> Vec<&'static str> {
        SLOTS
            .iter()
            .map(|slot| match slot {
                Slot::Tool(info) => info.name,
                Slot::Unavailable { name, .. } => name,
            })
            .collect()
    }

    #[test]
    fn the_bar_lists_the_kits_tools_in_the_kits_order() {
        assert_eq!(names(), ["Move", "Pen", "Bend", "Paint bucket", "Cut", "Lasso"]);
        let mirrors: Vec<_> = MIRRORS.iter().map(|mirror| mirror.name).collect();
        assert_eq!(mirrors, ["No mirroring", "Mirror angle", "Mirror angle and length"]);
    }

    #[test]
    fn only_what_the_app_can_run_is_enabled_and_every_off_button_says_why() {
        for slot in &SLOTS {
            if let Slot::Unavailable { reason, .. } = slot {
                assert!(reason.len() > 20, "{reason}");
            }
        }
        let available: Vec<_> = MIRRORS.iter().filter(|mirror| mirror.is_available).map(|mirror| mirror.name).collect();
        assert_eq!(available, ["Mirror angle and length"], "a point has one handle and the other side mirrors it");
        assert!(MIRRORS.iter().all(|mirror| !mirror.hint.is_empty()));
    }

    #[test]
    fn the_bar_sits_over_the_path_and_goes_under_it_when_there_is_no_room() {
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
        let low = Rect::from_min_size(pos2(400.0, 400.0), vec2(100.0, 50.0));
        let (pivot, at) = bar_position(low, canvas);
        assert_eq!((pivot, at), (Align2::CENTER_BOTTOM, pos2(450.0, 400.0 - PATH_GAP)));
        let high = Rect::from_min_size(pos2(400.0, 20.0), vec2(100.0, 50.0));
        let (pivot, at) = bar_position(high, canvas);
        assert_eq!((pivot, at), (Align2::CENTER_TOP, pos2(450.0, 70.0 + SIZE_LABEL_ROOM + PATH_GAP)));
        let label = crate::design::handles::size_label_rect(&[pos2(400.0, 20.0), pos2(500.0, 20.0), pos2(500.0, 70.0), pos2(400.0, 70.0)], 40.0);
        assert!(label.bottom() < at.y, "the size label ends above the bar");
    }

    #[test]
    fn the_bar_is_the_kits_48_points_high() {
        assert_eq!(BAR_HEIGHT, 48.0);
    }

    /// A design space with an open path of four corner points 100 apart on a row, in vector edit mode.
    fn editing_a_row(name: &str, closed: bool) -> (Harness, u64) {
        let mut harness = Harness::new(name);
        let points = (0..4).map(|step| PathPoint { p: v2(step as f32 * 100.0 - 150.0, 0.0), handle: V2::ZERO });
        let create =
            command::PathCreate { board: harness.app.current, points: points.collect(), closed, name: None };
        let path = harness.app.dispatch(Command::PathCreate(create)).unwrap().items[0];
        harness.frame(vec![]);
        assert!(vector_edit::enter(&mut harness.app, path));
        harness.frame(vec![]);
        (harness, path)
    }

    fn point_count(harness: &Harness, path: u64) -> usize {
        match &harness.app.doc.item(path).unwrap().kind {
            ItemKind::Path { points, .. } => points.len(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_bar_follows_the_mode_and_the_tool_keys_pick_its_tools() {
        let (mut harness, _) = editing_a_row("vector-bar-keys", false);
        assert_eq!(vector_edit::tool(&harness.app), Some(VectorTool::Move));
        harness.key(egui::Key::P, Modifiers::NONE);
        assert_eq!(vector_edit::tool(&harness.app), Some(VectorTool::Pen), "P is the Pen, not the canvas tool");
        assert_eq!(harness.app.tool, crate::tool::Tool::Select);
        harness.key(egui::Key::X, Modifiers::NONE);
        assert_eq!(vector_edit::tool(&harness.app), Some(VectorTool::Cut));
        harness.key(egui::Key::Q, Modifiers::NONE);
        assert_eq!(vector_edit::tool(&harness.app), Some(VectorTool::Lasso));
        harness.key(egui::Key::V, Modifiers::NONE);
        assert_eq!(vector_edit::tool(&harness.app), Some(VectorTool::Move));
    }

    #[test]
    fn the_pen_adds_a_point_at_the_end_and_a_click_on_the_first_end_closes_the_path() {
        let (mut harness, path) = editing_a_row("vector-bar-pen", false);
        vector_edit::set_tool(&mut harness.app, VectorTool::Pen);
        harness.click(v2(200.0, 80.0));
        assert_eq!(point_count(&harness, path), 5);
        // Pick the last point's other end (the first point), then close by clicking the new end... the new end is
        // selected, so a click on the first point joins them.
        harness.click(v2(-150.0, 0.0));
        let ItemKind::Path { closed, .. } = &harness.app.doc.item(path).unwrap().kind else { panic!("a path") };
        assert!(*closed, "the click on the first end joins the two ends");
    }

    #[test]
    fn the_cut_tool_splits_an_open_path_at_a_point_and_opens_a_closed_one() {
        let (mut harness, path) = editing_a_row("vector-bar-cut", false);
        let items_before = harness.app.doc.items.len();
        vector_edit::set_tool(&mut harness.app, VectorTool::Cut);
        harness.click(v2(-50.0, 0.0));
        assert_eq!(harness.app.doc.items.len(), items_before + 1, "the second piece is a new path");
        assert_eq!(point_count(&harness, path), 2, "the first piece keeps the points up to the cut");

        let (mut harness, path) = editing_a_row("vector-bar-cut-closed", true);
        vector_edit::set_tool(&mut harness.app, VectorTool::Cut);
        harness.click(v2(-50.0, 0.0));
        let ItemKind::Path { closed, points } = &harness.app.doc.item(path).unwrap().kind else { panic!("a path") };
        assert!(!closed);
        assert_eq!(points.len(), 5, "opened at the point, which becomes both ends");
    }

    #[test]
    fn a_lasso_selects_points_and_delete_removes_them_together() {
        let (mut harness, path) = editing_a_row("vector-bar-lasso", false);
        vector_edit::set_tool(&mut harness.app, VectorTool::Lasso);
        // Drag a diagonal across the first two points (the lasso closes itself, so a diagonal is a thin sliver);
        // draw a loop instead with the pointer events of one drag.
        // Below the bar, which sits over the path and would take the press.
        let corners = [v2(-170.0, -8.0), v2(-40.0, -8.0), v2(-40.0, 30.0), v2(-170.0, 30.0), v2(-170.0, -7.0)];
        let screen: Vec<Pos2> = corners.iter().map(|corner| harness.screen(*corner)).collect();
        harness.frame(vec![egui::Event::PointerMoved(screen[0])]);
        harness.frame(vec![egui::Event::PointerButton {
            pos: screen[0],
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        // The first move past the drag threshold starts the lasso; the corners after it are its outline.
        harness.frame(vec![egui::Event::PointerMoved(screen[0] + vec2(0.0, 16.0))]);
        for corner in &screen[1..] {
            harness.frame(vec![egui::Event::PointerMoved(*corner)]);
        }
        harness.frame(vec![egui::Event::PointerButton {
            pos: screen[4],
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(vector_edit::selected_points(&harness.app), vec![0, 1], "the points inside the loop");
        harness.key(egui::Key::Delete, Modifiers::NONE);
        assert_eq!(point_count(&harness, path), 2);
    }

    #[test]
    fn the_bar_draws_without_trouble_in_both_themes() {
        let (mut harness, _) = editing_a_row("vector-bar-draw", false);
        for mode in [theme::ThemeMode::Dark, theme::ThemeMode::Light] {
            theme::set_mode(&harness.ctx, mode);
            harness.frame(vec![]);
            harness.frame(vec![]);
        }
    }
}
