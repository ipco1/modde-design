//! Floating bottom toolbar over the canvas (v2/v3 island style), plus zoom pill and hint line.
//!
//! Layout (all positions relative to the canvas rect, 4 px grid):
//! - bottom-center island, 12 px above the canvas bottom:
//!   `[Select Hand] | [Note Wall Board Upload] | [Connect Text] | [More ▾]`
//!   (grouping follows storyflow.so's toolbar, research §4; shapes and pen live behind "More").
//! - bottom-right zoom pill: `[− 100% +] | [fit]`.
//! - bottom-left hint line: "<Tool> · <hint>", clipped so it never runs under the toolbar.
//!
//! The buttons come from data: the tools from `tool::TOOLS` (each tool's `group` says where it sits, and
//! `ToolGroup::More` puts it in the "More" menu), and the buttons that run an action from [`ACTIONS`]. The
//! "More" menu ends with the item kinds' add entries (`cards::ADD_ENTRIES`, one `ADD` slice per card file).

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::{self, Icon};
use crate::theme;
use crate::tool::{self, DraggedTool, ToolGroup, ToolInfo};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Margin, Order, PopupCloseBehavior, Pos2, Rect, RectAlign, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2, pos2, text::LayoutJob, vec2,
};

/// Button hit area.
const BTN: f32 = 36.0;
/// Icon size inside a button.
const ICON: f32 = 18.0;
/// Island inner padding.
const PAD: f32 = 6.0;
/// Gap between buttons of one group.
const GAP: f32 = 2.0;
/// Width of a divider slot: 4 px air, 1 px line, 4 px air.
const DIV_W: f32 = 9.0;
/// Divider line height.
const DIV_H: f32 = 20.0;
/// Distance of the islands from the canvas edges.
const EDGE: f32 = 12.0;
/// Width of the zoom percentage button.
const ZOOM_LABEL_W: f32 = 52.0;
/// Zoom step factor for − / +.
const ZOOM_STEP: f32 = 1.25;
/// Hover time before a tooltip appears (egui's global default is 0.5 s).
const TIP_DELAY: f64 = 0.15;
/// After a tooltip closes, the next one within this time shows at once.
const TIP_GRACE: f64 = 0.3;

/// A toolbar button that runs an action instead of picking a tool.
pub struct ActionInfo {
    pub icon: Icon,
    pub name: &'static str,
    pub hint: &'static str,
    /// The bar group the button joins, after that group's tools.
    pub group: ToolGroup,
    pub run: fn(&mut FrankApp),
}

/// Buttons that run an action. Add a line to add a button.
pub const ACTIONS: &[ActionInfo] = &[ActionInfo {
    icon: Icon::UploadSimple,
    name: "Upload",
    hint: "Add images, GIFs, videos, sounds or any file from your computer.",
    group: ToolGroup::Cards,
    run: crate::import::open_file_dialog,
}];

#[derive(Clone, Copy)]
enum Slot {
    Tool(&'static ToolInfo),
    Action(&'static ActionInfo),
    More,
    Divider,
}

/// The bar, left to right: each group's tools and then its actions, a divider after each group, then "More".
fn slots() -> Vec<Slot> {
    let mut slots = Vec::new();
    for group in ToolGroup::BAR {
        let tools = tool::in_group(group).map(Slot::Tool);
        let actions = ACTIONS.iter().filter(|action| action.group == group).map(Slot::Action);
        let before = slots.len();
        slots.extend(tools.chain(actions));
        if slots.len() > before {
            slots.push(Slot::Divider);
        }
    }
    slots.push(Slot::More);
    slots
}

pub fn show(app: &mut FrankApp, ui: &mut Ui, canvas: Rect) {
    if canvas.width() <= 0.0 || canvas.height() <= 0.0 {
        return;
    }
    let ctx = ui.ctx().clone();
    let more_id = Id::unique("fc-toolbar-more");
    let slots = slots();

    // --- Tool island -------------------------------------------------------------------------------------------
    let tools_w = row_width(slots.iter().map(|slot| match slot {
        Slot::Divider => None,
        _ => Some(BTN),
    }));
    let tools_size = vec2(tools_w, BTN) + Vec2::splat(2.0 * PAD);
    let tools_pos = pos2(canvas.center().x - tools_size.x / 2.0, canvas.bottom() - EDGE - tools_size.y).round();

    island(&ctx, "fc-toolbar", tools_pos, |ui| {
        let (row, _) = ui.allocate_exact_size(vec2(tools_w, BTN), Sense::hover());
        let mut x = row.left();
        let mut prev_was_button = false;
        for (i, slot) in slots.iter().enumerate() {
            if let Slot::Divider = slot {
                divider(ui, x, row.center().y);
                x += DIV_W;
                prev_was_button = false;
                continue;
            }
            if prev_was_button {
                x += GAP;
            }
            let rect = Rect::from_min_size(pos2(x, row.top()), Vec2::splat(BTN));
            x += BTN;
            prev_was_button = true;
            let id = ui.scope_id().with(("slot", i));
            match *slot {
                Slot::Tool(info) => {
                    // A card tool's button can also be dragged onto the board to put the card there (DR4.1.1).
                    let is_draggable = canvas::placed_size(info.tool).is_some();
                    let sense = if is_draggable { Sense::click_and_drag() } else { Sense::click() };
                    let is_active = app.tool == info.tool;
                    let resp = button(ui, rect, id, Glyph::Icon(info.icon), is_active, info.name, sense);
                    tooltip(&resp, more_id, info.name, Some(info.key.name()), Some(info.hint));
                    if resp.drag_started() {
                        egui::DragAndDrop::set_payload(ui.ctx(), DraggedTool(info.tool));
                    }
                    if resp.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    }
                    if resp.clicked() {
                        app.set_tool(info.tool);
                    }
                }
                Slot::Action(action) => {
                    let resp = button(ui, rect, id, Glyph::Icon(action.icon), false, action.name, Sense::click());
                    tooltip(&resp, more_id, action.name, None, Some(action.hint));
                    if resp.clicked() {
                        (action.run)(app);
                    }
                }
                Slot::More => more_button(app, ui, rect, id, more_id),
                Slot::Divider => unreachable!("handled above"),
            }
        }
    });

    // --- Zoom pill ---------------------------------------------------------------------------------------------
    let zoom_w = BTN + GAP + ZOOM_LABEL_W + GAP + BTN + DIV_W + BTN;
    let zoom_size = vec2(zoom_w, BTN) + Vec2::splat(2.0 * PAD);
    let mut zoom_pos = pos2(canvas.right() - EDGE - zoom_size.x, canvas.bottom() - EDGE - zoom_size.y).round();
    // ponytail: on a narrow canvas the pill would cover the tools, so it stacks 8 px above them on the right.
    if zoom_pos.x < tools_pos.x + tools_size.x + EDGE {
        zoom_pos.y = tools_pos.y - 8.0 - zoom_size.y;
    }
    island(&ctx, "fc-zoom", zoom_pos, |ui| {
        let (row, _) = ui.allocate_exact_size(vec2(zoom_w, BTN), Sense::hover());
        let zoom = app.canvas.cam.zoom;
        let at = |x: f32, w: f32| Rect::from_min_size(pos2(row.left() + x, row.top()), vec2(w, BTN));
        let out_r = at(0.0, BTN);
        let pct_r = at(BTN + GAP, ZOOM_LABEL_W);
        let in_r = at(BTN + GAP + ZOOM_LABEL_W + GAP, BTN);
        let div_x = in_r.right();
        let fit_r = at(div_x + DIV_W - row.left(), BTN);

        let out = button(ui, out_r, ui.scope_id().with("out"), Glyph::Minus, false, "Zoom out", Sense::click());
        tooltip(&out, more_id, "Zoom out", None, None);
        if out.clicked() {
            app.canvas.set_zoom_centered(zoom / ZOOM_STEP);
        }

        let pct = text_button(ui, pct_r, ui.scope_id().with("pct"), &format!("{:.0}%", zoom * 100.0));
        tooltip(&pct, more_id, "Zoom to 100%", None, None);
        if pct.clicked() {
            app.canvas.set_zoom_centered(1.0);
        }

        let zin_id = ui.scope_id().with("in");
        let zin = button(ui, in_r, zin_id, Glyph::Icon(Icon::Plus), false, "Zoom in", Sense::click());
        tooltip(&zin, more_id, "Zoom in", None, None);
        if zin.clicked() {
            app.canvas.set_zoom_centered(zoom * ZOOM_STEP);
        }

        divider(ui, div_x, row.center().y);

        // ponytail: SquaresFour until icons.rs vendors `corners-out` (SquaresFour is also the Board tool icon).
        let fit_id = ui.scope_id().with("fit");
        let fit = button(ui, fit_r, fit_id, Glyph::Icon(Icon::SquaresFour), false, "Fit board", Sense::click());
        tooltip(&fit, more_id, "Fit board", Some("Shift+1"), Some("Zoom to show every card on this board."));
        if fit.clicked() {
            app.canvas.fit_requested = true;
        }
    });

    // --- Hint line ---------------------------------------------------------------------------------------------
    let left = canvas.left() + 16.0;
    let max_w = tools_pos.x - 16.0 - left;
    if max_w >= 120.0 {
        // ponytail: while files copy, their progress takes over the hint line ("Importing · 3 of 30 files"). A
        // placeholder card at the drop point would show it in place; build that if the line goes unnoticed.
        let (title, detail) = match crate::import::progress(app) {
            Some(progress) => ("Importing", progress),
            None => {
                let info = app.tool.info();
                (info.name, info.hint.to_owned())
            }
        };
        let mut job = LayoutJob::default();
        // ponytail: spec asked for #71717A; on the canvas grey (#EBEDEE) that is ~4.1:1, under the 4.5:1 rule,
        // so the hint uses TEXT_2 (#52525B, ~6.6:1). The tool name is Medium to separate it from the hint.
        job.append(title, 0.0, egui::TextFormat::simple(theme::medium(13.0), theme::text_secondary()));
        job.append(" · ", 0.0, egui::TextFormat::simple(theme::regular(13.0), theme::text_secondary()));
        job.append(&detail, 0.0, egui::TextFormat::simple(theme::regular(13.0), theme::text_secondary()));
        job.wrap.max_width = max_w;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let painter = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::unique("fc-toolbar-hint")));
        let galley = painter.layout_job(job);
        let center_y = canvas.bottom() - EDGE - tools_size.y / 2.0;
        let pos = pos2(left, center_y - galley.size().y / 2.0).round();
        painter.with_clip_rect(canvas).galley(pos, galley, theme::text_secondary());
    }
}

/// Sum of widths for a row of buttons (`Some(w)`) and dividers (`None`): GAP between neighbouring buttons only.
fn row_width(items: impl Iterator<Item = Option<f32>>) -> f32 {
    let mut w = 0.0;
    let mut prev_button = false;
    for item in items {
        match item {
            Some(b) => {
                if prev_button {
                    w += GAP;
                }
                w += b;
                prev_button = true;
            }
            None => {
                w += DIV_W;
                prev_button = false;
            }
        }
    }
    w
}

/// White floating island at `pos`: r12, hairline, soft shadow, 6 px padding.
fn island(ctx: &egui::Context, id: &str, pos: Pos2, add: impl FnOnce(&mut Ui)) {
    egui::Area::new(Id::unique(id)).order(Order::Foreground).fixed_pos(pos).constrain(false).show(ctx, |ui| {
        theme::island_frame().inner_margin(Margin::same(PAD as i8)).outer_margin(Margin::ZERO).show(ui, add);
    });
}

fn divider(ui: &Ui, x: f32, center_y: f32) {
    let x = x + (DIV_W / 2.0).floor() + 0.5;
    ui.painter().vline(x, (center_y - DIV_H / 2.0)..=(center_y + DIV_H / 2.0), Stroke::new(1.0, theme::border()));
}

/// Background for a button state: ACTIVE when selected or pressed, HOVER on hover.
fn paint_bg(ui: &Ui, rect: Rect, resp: &Response, selected: bool) {
    let fill = if selected || resp.is_pointer_button_down_on() {
        theme::bg_pressed()
    } else if resp.hovered() {
        theme::bg_hover()
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
    }
}

fn icon_color(resp: &Response, selected: bool) -> Color32 {
    if selected || resp.hovered() { theme::text_primary() } else { theme::text_secondary() }
}

/// What a button shows.
#[derive(Clone, Copy)]
enum Glyph {
    Icon(Icon),
    /// ponytail: icons.rs has no Phosphor `minus` yet, so the bar is drawn like Phosphor's (x 40→216 of 256,
    /// stroke 16/256). Replace with `Glyph::Icon(Icon::Minus)` once it is vendored.
    Minus,
}

/// 36×36 icon button.
fn button(ui: &Ui, rect: Rect, id: Id, glyph: Glyph, selected: bool, label: &str, sense: Sense) -> Response {
    let resp = ui.interact(rect, id, sense);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    paint_bg(ui, rect, &resp, selected);
    let color = icon_color(&resp, selected);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON));
    match glyph {
        Glyph::Icon(icon) => icons::paint(ui.painter(), icon_rect, icon, color),
        Glyph::Minus => {
            let s = ICON / 256.0;
            let y = icon_rect.center().y;
            let (x0, x1) = (icon_rect.left() + 40.0 * s, icon_rect.left() + 216.0 * s);
            ui.painter().line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new((16.0 * s).max(1.0), color));
        }
    }
    resp
}

/// Text-only button (the zoom percentage).
fn text_button(ui: &Ui, rect: Rect, id: Id, text: &str) -> Response {
    let resp = ui.interact(rect, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    paint_bg(ui, rect, &resp, false);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::medium(13.0), icon_color(&resp, false));
    resp
}

/// "More ▾": icon + small caret. Shows the active tool's icon when that tool lives in the menu.
fn more_button(app: &mut FrankApp, ui: &Ui, rect: Rect, id: Id, popup_id: Id) {
    let active = app.tool.info();
    let active_more = active.group == ToolGroup::More;
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let resp = ui.interact(rect, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active_more, "More tools"));
    paint_bg(ui, rect, &resp, active_more || open);

    let color = icon_color(&resp, active_more || open);
    let icon = if active_more { active.icon } else { Icon::DotsThree };
    // Icon shifted 4 px left to make room for the caret; both stay inside the 36×36 button.
    let icon_rect = Rect::from_center_size(rect.center() - vec2(4.0, 0.0), Vec2::splat(ICON));
    icons::paint(ui.painter(), icon_rect, icon, color);
    let caret_rect = Rect::from_center_size(pos2(rect.right() - 8.0, rect.center().y), Vec2::splat(10.0));
    icons::paint(ui.painter(), caret_rect, Icon::CaretDown, color);

    if active_more {
        tooltip(&resp, popup_id, &format!("More · {}", active.name), Some(active.key.name()), Some(active.hint));
    } else if resp.hovered() {
        let names: Vec<&str> = tool::in_group(ToolGroup::More).map(|info| info.name).collect();
        tooltip(&resp, popup_id, "More tools", None, Some(&format!("{}.", names.join(", "))));
    }

    egui::Popup::menu(&resp)
        .id(popup_id)
        .align(RectAlign::TOP_START)
        .align_alternatives(&[RectAlign::TOP_END, RectAlign::BOTTOM_START])
        .gap(PAD + 6.0)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .frame(theme::island_frame().inner_margin(Margin::same(PAD as i8)).outer_margin(Margin::ZERO))
        .show(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, GAP);
            for info in tool::in_group(ToolGroup::More) {
                if menu_row(ui, info.icon, info.name, info.key.name(), app.tool == info.tool).clicked() {
                    app.set_tool(info.tool);
                    ui.close();
                }
            }
            add_rows(app, ui);
        });
}

/// The item kinds' "add" entries (`cards::ADD_ENTRIES`), after a line. Each adds its item in the middle of the
/// view. Nothing shows while no kind has an entry.
fn add_rows(app: &mut FrankApp, ui: &mut Ui) {
    let mut entries = canvas::cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter()).peekable();
    if entries.peek().is_none() {
        return;
    }
    ui.separator();
    for entry in entries {
        if menu_row(ui, entry.icon, entry.label, "", false).clicked() {
            add_at_view_center(app, entry);
            ui.close();
        }
    }
}

/// Runs an add entry at the world point in the middle of the canvas view.
fn add_at_view_center(app: &mut FrankApp, entry: &canvas::cards::AddEntry) {
    let view = app.canvas.rect;
    let center = app.canvas.cam.to_world(view, view.center());
    (entry.add)(app, center);
}

/// Menu row: 200×32, icon, name, shortcut right-aligned.
fn menu_row(ui: &mut Ui, icon: Icon, name: &str, key: &str, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(200.0, 32.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItem, true, selected, name));
    paint_bg(ui, rect, &resp, selected);
    let color = icon_color(&resp, selected);
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 8.0 + ICON / 2.0, rect.center().y), Vec2::splat(ICON));
    icons::paint(ui.painter(), icon_rect, icon, color);
    let p = ui.painter();
    p.text(pos2(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, name, theme::regular(14.0), theme::text_primary());
    p.text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, key, theme::regular(13.0), theme::text_secondary());
    resp
}

#[derive(Clone, Copy)]
struct TipState {
    widget: Id,
    since: f64,
    /// Last time this widget was seen hovered (detects leaving and coming back to the same button).
    seen_at: f64,
    shown_at: f64,
}

/// Quick tooltip above `resp`: title, optional shortcut, optional hint. Shows after `TIP_DELAY`, or at once when
/// another toolbar tooltip was just open. Hidden while the More menu is open or a button is held.
fn tooltip(resp: &Response, more_id: Id, title: &str, key: Option<&str>, hint: Option<&str>) {
    let ctx = &resp.ctx;
    let (now, down) = ctx.input(|i| (i.time, i.pointer.any_down()));
    if !resp.hovered() || down || egui::Popup::is_id_open(ctx, more_id) {
        return;
    }
    let state_id = Id::unique("fc-toolbar-tip");
    let mut st = ctx.data(|d| d.get_temp::<TipState>(state_id)).unwrap_or(TipState {
        widget: Id::NULL,
        since: now,
        seen_at: f64::NEG_INFINITY,
        shown_at: f64::NEG_INFINITY,
    });
    if st.widget != resp.id || now - st.seen_at > 0.1 {
        let recent = now - st.shown_at < TIP_GRACE;
        st.widget = resp.id;
        st.since = if recent { now - TIP_DELAY } else { now };
    }
    st.seen_at = now;
    let waited = now - st.since;
    if waited < TIP_DELAY {
        ctx.request_repaint_after_secs((TIP_DELAY - waited) as f32);
    } else {
        st.shown_at = now;
        egui::Popup::from_response(resp)
            .id(resp.id.with("tip"))
            .kind(egui::PopupKind::Tooltip)
            .align(RectAlign::TOP)
            .align_alternatives(&[RectAlign::TOP_START, RectAlign::TOP_END])
            .gap(PAD + 8.0)
            .sense(Sense::hover())
            .show(|ui| {
                ui.set_max_width(240.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(
                        egui::Label::new(RichText::new(title).font(theme::medium(13.0)).color(theme::text_primary()))
                            .selectable(false),
                    );
                    if let Some(k) = key {
                        ui.add(
                            egui::Label::new(RichText::new(k).font(theme::regular(13.0)).color(theme::text_secondary()))
                                .selectable(false),
                        );
                    }
                });
                if let Some(h) = hint {
                    ui.add(
                        egui::Label::new(RichText::new(h).font(theme::regular(12.0)).color(theme::text_secondary()))
                            .selectable(false)
                            .wrap(),
                    );
                }
            });
    }
    ctx.data_mut(|d| d.insert_temp(state_id, st));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Camera;
    use fc_core::{Command, ItemKind, command, v2};

    /// An add entry like a kind's: it creates a note at the point it is given.
    const NOTE_ENTRY: canvas::cards::AddEntry = canvas::cards::AddEntry {
        label: "Test note",
        icon: Icon::Note,
        add: |app, point| {
            let create = command::ItemCreate {
                board: app.current,
                kind: ItemKind::Note { text: String::new() },
                pos: Some(point),
                size: None,
                name: None,
                wall: None,
                index: None,
            };
            app.dispatch(Command::ItemCreate(create)).unwrap();
        },
    };

    #[test]
    fn a_kind_entry_in_the_more_menu_adds_in_the_middle_of_the_view() {
        let dir = std::env::temp_dir().join(format!("fc-toolbar-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        app.canvas.rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        app.canvas.cam = Camera { offset: Vec2::ZERO, zoom: 2.0 };
        add_at_view_center(&mut app, &NOTE_ENTRY);
        let added = app.doc.items.last().unwrap();
        assert_eq!(added.transform.pos, v2(200.0, 150.0));
    }
}
