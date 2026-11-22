//! The infinite canvas: camera, rendering and all pointer tools.

use crate::app::{FrankApp, Tool};
use crate::theme::{self, color, to_v2, vec};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2, epaint, pos2, vec2,
};
use fc_core::{Aabb, Document, Id, Item, ItemKind, PathPoint, Prop, Transform, V2, v2};

pub const NOTE_PAD: f32 = 12.0;
pub const NOTE_FONT: f32 = 15.0;
pub const SCENE_HEADER: f32 = 34.0;
const HANDLE_R: f32 = 6.0;

#[derive(Clone, Copy)]
pub struct Camera {
    /// Screen offset of the world origin, relative to the canvas rect's min corner.
    pub offset: Vec2,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { offset: vec2(600.0, 400.0), zoom: 1.0 }
    }
}

impl Camera {
    pub fn to_screen(self, r: Rect, p: V2) -> Pos2 {
        r.min + self.offset + vec(p) * self.zoom
    }

    pub fn to_world(self, r: Rect, p: Pos2) -> V2 {
        to_v2(((p - r.min - self.offset) / self.zoom).to_pos2())
    }

    fn zoom_at(&mut self, r: Rect, screen: Pos2, factor: f32) {
        let w = self.to_world(r, screen);
        self.zoom = (self.zoom * factor).clamp(0.05, 8.0);
        self.offset = screen - r.min - vec(w) * self.zoom;
    }

    pub fn center_on(&mut self, r: Rect, w: V2) {
        self.offset = r.size() * 0.5 - vec(w) * self.zoom;
    }
}

/// Which text field of an item is being edited inline.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Main,
    Title,
}

enum Drag {
    None,
    Pan,
    Move { start: V2, origins: Vec<(Id, V2)> },
    Marquee { start: V2, additive: bool },
    Resize { id: Id, corner: V2, orig: Transform, orig_kind: ItemKind },
    Rotate { id: Id, center: V2, start_angle: f32, orig: f32 },
    Create { id: Id, start: V2 },
    Connect { from: Id },
    PenHandle,
}

pub struct CanvasState {
    pub cam: Camera,
    drag: Drag,
    /// In-progress pen path, world space.
    pub pen: Vec<PathPoint>,
    pub editing: Option<(Id, Field)>,
    focus_edit: bool,
    pub rect: Rect,
    pub fit_requested: bool,
    /// Camera per board, so going back to a board restores its view.
    pub cameras: std::collections::HashMap<fc_core::BoardId, Camera>,
    /// Keep fitting while the window settles to its real size at startup.
    pub startup_frames: u8,
    menu_world: V2,
}

impl Default for CanvasState {
    fn default() -> Self {
        CanvasState {
            cam: Camera::default(),
            drag: Drag::None,
            pen: Vec::new(),
            editing: None,
            focus_edit: false,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0)),
            fit_requested: false,
            startup_frames: 10,
            cameras: Default::default(),
            menu_world: V2::ZERO,
        }
    }
}

impl CanvasState {
    pub fn remember_camera(&mut self, board: fc_core::BoardId) {
        self.cameras.insert(board, self.cam);
    }

    /// Restores the board's last camera, or fits the board on first visit.
    pub fn restore_camera(&mut self, board: fc_core::BoardId) {
        match self.cameras.get(&board) {
            Some(c) => self.cam = *c,
            None => self.fit_requested = true,
        }
    }

    pub fn set_zoom_centered(&mut self, zoom: f32) {
        let r = self.rect;
        self.cam.zoom_at(r, r.center(), zoom / self.cam.zoom);
    }

    pub fn start_editing(&mut self, id: Id, field: Field) {
        self.editing = Some((id, field));
        self.focus_edit = true;
    }
}

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    app.canvas.rect = rect;
    if app.canvas.fit_requested || app.canvas.startup_frames > 0 {
        fit(app, rect);
        app.canvas.fit_requested = false;
        app.canvas.startup_frames = app.canvas.startup_frames.saturating_sub(1);
    }

    painter.rect_filled(rect, 0.0, theme::CANVAS);
    draw_grid(&painter, rect, &app.canvas.cam);

    navigate(app, ui, &response, rect);
    pointer(app, ui, &response, rect);
    context_menu(app, &response);

    draw_links(app, &painter, rect);
    draw_items(app, &painter, rect);
    draw_overlays(app, ui, &painter, rect);
    inline_editor(app, ui, rect);
    hud(app, &painter, rect);
}

// ---------------------------------------------------------------- navigation

fn navigate(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let cam = &mut app.canvas.cam;
    if response.hovered() {
        let (scroll, zoom, hover) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
        if zoom != 1.0 {
            if let Some(p) = hover {
                cam.zoom_at(rect, p, zoom);
            }
        } else if scroll != Vec2::ZERO {
            cam.offset += scroll;
        }
    }
    let panning = response.dragged_by(PointerButton::Middle) || matches!(app.canvas.drag, Drag::Pan);
    if panning {
        cam.offset += response.drag_delta();
    }
}

fn fit(app: &mut FrankApp, rect: Rect) {
    let mut bb: Option<Aabb> = None;
    for item in &app.doc.items {
        let b = app.doc.transform_at(item, app.time).aabb();
        bb = Some(match bb {
            None => b,
            Some(a) => Aabb { min: a.min.min(b.min), max: a.max.max(b.max) },
        });
    }
    let cam = &mut app.canvas.cam;
    match bb {
        Some(b) => {
            let size = (b.max - b.min).max(v2(1.0, 1.0));
            cam.zoom = (rect.width() / size.x).min(rect.height() / size.y).clamp(0.1, 2.0) * 0.88;
            cam.center_on(rect, (b.min + b.max) * 0.5);
        }
        None => {
            cam.zoom = 1.0;
            cam.center_on(rect, V2::ZERO);
        }
    }
}

// ---------------------------------------------------------------- pointer tools

fn pointer(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let cam = app.canvas.cam;
    let Some(screen) = response.interact_pointer_pos().or(response.hover_pos()) else { return };
    let w = cam.to_world(rect, screen);
    let shift = ui.input(|i| i.modifiers.shift);

    if matches!(app.tool, Tool::Note | Tool::Scene | Tool::Text | Tool::Rect | Tool::Ellipse | Tool::Pen) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    } else if app.tool == Tool::Hand {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }

    if response.drag_started_by(PointerButton::Primary) {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(screen);
        begin_drag(app, cam.to_world(rect, origin), origin, rect, shift);
    }
    if response.dragged_by(PointerButton::Primary) {
        update_drag(app, w, shift);
    }
    if response.drag_stopped() && !matches!(app.canvas.drag, Drag::None) {
        end_drag(app, w);
    }
    if response.clicked() {
        click(app, w, screen, rect, shift);
    }
    if response.double_clicked() {
        double_click(app, w);
    }
    if response.secondary_clicked() {
        app.canvas.menu_world = w;
        if let Some(id) = app.doc.hit_test(w, app.time)
            && !app.sel.items.contains(&id)
        {
            app.sel.set(id);
        }
    }
}

fn begin_drag(app: &mut FrankApp, w0: V2, screen0: Pos2, rect: Rect, shift: bool) {
    let t = app.time;
    app.canvas.drag = match app.tool {
        Tool::Hand => Drag::Pan,
        Tool::Select => {
            if let Some(d) = handle_drag(app, screen0, rect) {
                d
            } else if let Some(id) = app.doc.hit_test(w0, t) {
                if !app.sel.items.contains(&id) {
                    if shift {
                        app.sel.items.push(id);
                    } else {
                        app.sel.set(id);
                    }
                }
                let origins = app
                    .sel
                    .items
                    .iter()
                    .filter_map(|id| app.doc.item(*id).map(|it| (*id, app.doc.transform_at(it, t).pos)))
                    .collect();
                Drag::Move { start: w0, origins }
            } else {
                if !shift {
                    app.sel.clear();
                }
                Drag::Marquee { start: w0, additive: shift }
            }
        }
        Tool::Rect | Tool::Ellipse => {
            let kind = if app.tool == Tool::Rect { ItemKind::Rect { radius: 0.0 } } else { ItemKind::Ellipse };
            let id = app.doc.add_item(kind, w0, v2(1.0, 1.0));
            app.sel.set(id);
            Drag::Create { id, start: w0 }
        }
        Tool::Connect => match app.doc.hit_test(w0, t) {
            Some(from) => Drag::Connect { from },
            None => Drag::None,
        },
        Tool::Pen => {
            if pen_add_point(app, w0, screen0, rect) {
                Drag::None
            } else {
                Drag::PenHandle
            }
        }
        Tool::Note | Tool::Scene | Tool::Text => {
            create_text_item(app, app.tool, w0);
            Drag::None
        }
        // ponytail: agent canvas-moodboard implements Wall/Board placement.
        Tool::Wall | Tool::Board => Drag::None,
    };
}

/// Resize / rotate / connect handles of the single selected item.
fn handle_drag(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Drag> {
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    let tr = app.doc.transform_at(item, app.time);
    let cam = app.canvas.cam;
    let h = handles(&tr, &cam, rect);
    let near = |p: Pos2| p.distance(screen) <= HANDLE_R + 3.0;
    if near(h.rotate) {
        let center = tr.pos;
        let w = cam.to_world(rect, screen);
        return Some(Drag::Rotate { id, center, start_angle: angle(w - center), orig: tr.rotation });
    }
    if near(h.port) {
        return Some(Drag::Connect { from: id });
    }
    let signs = [v2(-1.0, -1.0), v2(1.0, -1.0), v2(1.0, 1.0), v2(-1.0, 1.0)];
    for (c, s) in h.corners.iter().zip(signs) {
        if near(*c) {
            return Some(Drag::Resize { id, corner: s, orig: tr, orig_kind: item.kind.clone() });
        }
    }
    None
}

fn update_drag(app: &mut FrankApp, w: V2, shift: bool) {
    let (t, rec) = (app.time, app.record);
    match &app.canvas.drag {
        Drag::Move { start, origins } => {
            let mut d = w - *start;
            if shift {
                if d.x.abs() > d.y.abs() { d.y = 0.0 } else { d.x = 0.0 }
            }
            for (id, o) in origins.clone() {
                app.doc.set_prop(id, Prop::X, o.x + d.x, t, rec);
                app.doc.set_prop(id, Prop::Y, o.y + d.y, t, rec);
            }
        }
        Drag::Resize { id, corner, orig, orig_kind } => {
            let (id, corner, orig, orig_kind) = (*id, *corner, *orig, orig_kind.clone());
            let h = orig.size * 0.5;
            let anchor = v2(-corner.x * h.x, -corner.y * h.y);
            let local = orig.world_to_local(w);
            let mut size = (local - anchor).abs();
            if shift || matches!(orig_kind, ItemKind::Text { .. }) {
                let ratio = orig.size.x / orig.size.y.max(1e-3);
                size = if size.x / size.y.max(1e-3) > ratio { v2(size.y * ratio, size.y) } else { v2(size.x, size.x / ratio) };
            }
            size = size.max(v2(8.0, 8.0));
            let center = orig.local_to_world(anchor + v2(corner.x * size.x, corner.y * size.y) * 0.5);
            if let Some(item) = app.doc.item_mut(id) {
                item.transform.size = size;
                let k = v2(size.x / orig.size.x.max(1e-3), size.y / orig.size.y.max(1e-3));
                match (&mut item.kind, &orig_kind) {
                    (ItemKind::Path { points, .. }, ItemKind::Path { points: src, .. }) => {
                        for (p, s) in points.iter_mut().zip(src) {
                            p.p = v2(s.p.x * k.x, s.p.y * k.y);
                            p.handle = v2(s.handle.x * k.x, s.handle.y * k.y);
                        }
                    }
                    (ItemKind::Text { font_size, .. }, ItemKind::Text { font_size: f0, .. }) => {
                        *font_size = (f0 * k.y).max(4.0);
                    }
                    _ => {}
                }
            }
            app.doc.set_prop(id, Prop::X, center.x, t, rec);
            app.doc.set_prop(id, Prop::Y, center.y, t, rec);
        }
        Drag::Rotate { id, center, start_angle, orig } => {
            let mut a = orig + angle(w - *center) - start_angle;
            if shift {
                let step = 15f32.to_radians();
                a = (a / step).round() * step;
            }
            app.doc.set_prop(*id, Prop::Rotation, a, t, rec);
        }
        Drag::Create { id, start } => {
            let mut d = w - *start;
            if shift {
                let m = d.x.abs().max(d.y.abs());
                d = v2(m * d.x.signum(), m * d.y.signum());
            }
            if let Some(item) = app.doc.item_mut(*id) {
                item.transform.pos = *start + d * 0.5;
                item.transform.size = d.abs().max(v2(1.0, 1.0));
            }
        }
        Drag::PenHandle => {
            if let Some(last) = app.canvas.pen.last_mut() {
                last.handle = w - last.p;
            }
        }
        Drag::None | Drag::Pan | Drag::Marquee { .. } | Drag::Connect { .. } => {}
    }
}

fn end_drag(app: &mut FrankApp, w: V2) {
    let t = app.time;
    match std::mem::replace(&mut app.canvas.drag, Drag::None) {
        Drag::Marquee { start, additive } => {
            let ids = app.doc.items_in(Aabb::from_points(start, w), t);
            if !additive {
                app.sel.clear();
            }
            for id in ids {
                if !app.sel.items.contains(&id) {
                    app.sel.items.push(id);
                }
            }
        }
        Drag::Create { id, .. } => {
            if let Some(item) = app.doc.item_mut(id)
                && item.transform.size.x < 4.0
                && item.transform.size.y < 4.0
            {
                item.transform.size = v2(120.0, 120.0);
            }
            app.tool = Tool::Select;
        }
        Drag::Connect { from } => {
            let target = app.doc.hit_test(w, t).filter(|to| *to != from);
            let to = target.or_else(|| {
                // Dropped on empty space: branch into a new item of the same family.
                let kind = match &app.doc.item(from)?.kind {
                    ItemKind::Scene { .. } => ItemKind::Scene { title: "New scene".into(), body: String::new() },
                    ItemKind::Note { .. } => ItemKind::Note { text: String::new() },
                    _ => return None,
                };
                let size = app.doc.item(from)?.transform.size;
                let id = app.doc.add_item(kind, w + v2(size.x * 0.5, 0.0), size);
                app.canvas.start_editing(id, Field::Main);
                Some(id)
            });
            if let Some(to) = to
                && let Some(link) = app.doc.add_link(from, to)
            {
                app.sel.clear();
                app.sel.link = Some(link);
            }
        }
        _ => {}
    }
}

fn click(app: &mut FrankApp, w: V2, screen: Pos2, rect: Rect, shift: bool) {
    let t = app.time;
    match app.tool {
        Tool::Select | Tool::Connect => {
            if let Some(id) = app.doc.hit_test(w, t) {
                if shift {
                    if let Some(i) = app.sel.items.iter().position(|x| *x == id) {
                        app.sel.items.remove(i);
                    } else {
                        app.sel.items.push(id);
                    }
                } else {
                    app.sel.set(id);
                }
            } else if let Some(link) = link_at(app, screen, rect) {
                app.sel.clear();
                app.sel.link = Some(link);
            } else if !shift {
                app.sel.clear();
            }
        }
        Tool::Note | Tool::Scene | Tool::Text => create_text_item(app, app.tool, w),
        Tool::Rect | Tool::Ellipse => {
            let kind = if app.tool == Tool::Rect { ItemKind::Rect { radius: 0.0 } } else { ItemKind::Ellipse };
            let id = app.doc.add_item(kind, w, v2(120.0, 120.0));
            app.sel.set(id);
            app.tool = Tool::Select;
        }
        Tool::Pen => {
            pen_add_point(app, w, screen, rect);
        }
        Tool::Hand | Tool::Wall | Tool::Board => {}
    }
}

fn double_click(app: &mut FrankApp, w: V2) {
    if app.tool != Tool::Select {
        return;
    }
    match app.doc.hit_test(w, app.time) {
        Some(id) => {
            let Some(item) = app.doc.item(id) else { return };
            let tr = app.doc.transform_at(item, app.time);
            let field = match item.kind {
                ItemKind::Scene { .. } if tr.world_to_local(w).y < -tr.size.y * 0.5 + SCENE_HEADER => Field::Title,
                ItemKind::Note { .. } | ItemKind::Scene { .. } | ItemKind::Text { .. } => Field::Main,
                _ => return,
            };
            app.sel.set(id);
            app.canvas.start_editing(id, field);
        }
        None => create_text_item(app, Tool::Note, w),
    }
}

fn create_text_item(app: &mut FrankApp, tool: Tool, w: V2) {
    let (kind, size, field) = match tool {
        Tool::Note => (ItemKind::Note { text: String::new() }, v2(220.0, 120.0), Field::Main),
        Tool::Scene => (ItemKind::Scene { title: "New scene".into(), body: String::new() }, v2(240.0, 140.0), Field::Title),
        _ => (ItemKind::Text { text: "Text".into(), font_size: 24.0 }, v2(60.0, 30.0), Field::Main),
    };
    let id = app.doc.add_item(kind, w, size);
    app.sel.set(id);
    app.canvas.start_editing(id, field);
    app.tool = Tool::Select;
}

/// Adds a pen point. Returns true if the path got closed (and committed).
fn pen_add_point(app: &mut FrankApp, w: V2, screen: Pos2, rect: Rect) -> bool {
    let cam = app.canvas.cam;
    if let Some(first) = app.canvas.pen.first()
        && app.canvas.pen.len() >= 2
        && cam.to_screen(rect, first.p).distance(screen) < 10.0
    {
        finish_pen(app, true);
        return true;
    }
    app.canvas.pen.push(PathPoint { p: w, handle: V2::ZERO });
    false
}

pub fn finish_pen(app: &mut FrankApp, closed: bool) {
    let points = std::mem::take(&mut app.canvas.pen);
    if let Some(id) = app.doc.add_path(points, closed) {
        if closed && let Some(item) = app.doc.item_mut(id) {
            item.style.fill = fc_core::Rgba([124, 252, 138, 90]);
        }
        app.sel.set(id);
        app.tool = Tool::Select;
    }
}

fn context_menu(app: &mut FrankApp, response: &egui::Response) {
    response.context_menu(|ui| {
        let w = app.canvas.menu_world;
        if !app.sel.items.is_empty() {
            if ui.button("Duplicate").clicked() {
                app.duplicate_selection();
                ui.close();
            }
            if let Some(id) = app.sel.single() {
                if ui.button("Bring forward").clicked() {
                    app.doc.reorder(id, 1);
                    ui.close();
                }
                if ui.button("Send backward").clicked() {
                    app.doc.reorder(id, -1);
                    ui.close();
                }
            }
            if ui.button("Delete").clicked() {
                app.delete_selection();
                ui.close();
            }
            ui.separator();
        }
        for (label, tool) in [("Add note", Tool::Note), ("Add scene", Tool::Scene), ("Add text", Tool::Text)] {
            if ui.button(label).clicked() {
                create_text_item(app, tool, w);
                ui.close();
            }
        }
    });
}

// ---------------------------------------------------------------- geometry helpers

fn angle(d: V2) -> f32 {
    d.y.atan2(d.x)
}

struct Handles {
    corners: [Pos2; 4],
    rotate: Pos2,
    rotate_base: Pos2,
    port: Pos2,
}

fn handles(tr: &Transform, cam: &Camera, rect: Rect) -> Handles {
    let s = (cam.zoom * tr.scale).max(1e-4);
    let h = tr.size * 0.5;
    let world = |l: V2| cam.to_screen(rect, tr.local_to_world(l));
    Handles {
        corners: tr.corners().map(|c| cam.to_screen(rect, c)),
        rotate: world(v2(0.0, -h.y - 26.0 / s)),
        rotate_base: world(v2(0.0, -h.y)),
        port: world(v2(h.x + 18.0 / s, 0.0)),
    }
}

/// Point where the segment from the item's center towards `toward` leaves its box.
fn box_exit(tr: &Transform, toward: V2) -> V2 {
    let d = tr.world_to_local(toward);
    let h = tr.size * 0.5;
    let k = (h.x / d.x.abs().max(1e-6)).min(h.y / d.y.abs().max(1e-6)).min(1.0);
    tr.local_to_world(d * k)
}

fn link_endpoints(doc: &Document, from: Id, to: Id, t: f32) -> Option<(V2, V2)> {
    let a = doc.transform_at(doc.item(from)?, t);
    let b = doc.transform_at(doc.item(to)?, t);
    Some((box_exit(&a, b.pos), box_exit(&b, a.pos)))
}

fn link_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Id> {
    let cam = app.canvas.cam;
    app.doc.links.iter().find_map(|l| {
        let (a, b) = link_endpoints(&app.doc, l.from, l.to, app.time)?;
        let (a, b) = (cam.to_screen(rect, a), cam.to_screen(rect, b));
        (fc_core::model::dist_to_segment(to_v2(screen), to_v2(a), to_v2(b)) < 6.0).then_some(l.id)
    })
}

// ---------------------------------------------------------------- rendering

fn draw_grid(painter: &Painter, rect: Rect, cam: &Camera) {
    let mut step = 40.0 * cam.zoom;
    while step < 18.0 {
        step *= 2.0;
    }
    let origin = rect.min + cam.offset;
    let start = pos2(
        rect.min.x + (origin.x - rect.min.x).rem_euclid(step),
        rect.min.y + (origin.y - rect.min.y).rem_euclid(step),
    );
    let mut y = start.y;
    while y < rect.max.y {
        let mut x = start.x;
        while x < rect.max.x {
            painter.circle_filled(pos2(x, y), 1.1, theme::GRID);
            x += step;
        }
        y += step;
    }
}

fn arrow_head(painter: &Painter, tip: Pos2, dir: Vec2, size: f32, col: Color32) {
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    let base = tip - d * size;
    painter.add(Shape::convex_polygon(vec![tip, base + n * size * 0.5, base - n * size * 0.5], col, Stroke::NONE));
}

fn draw_links(app: &FrankApp, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    let story_cur = app.story.as_ref().map(|s| s.current);
    for l in &app.doc.links {
        let Some((a, b)) = link_endpoints(&app.doc, l.from, l.to, app.time) else { continue };
        let (sa, sb) = (cam.to_screen(rect, a), cam.to_screen(rect, b));
        let selected = app.sel.link == Some(l.id);
        let col = if selected {
            theme::SLIME
        } else if story_cur == Some(l.from) {
            theme::PUMPKIN
        } else {
            Color32::from_rgb(170, 150, 210)
        };
        let width = if selected { 3.0 } else { 2.0 };
        painter.line_segment([sa, sb], Stroke::new(width, col));
        arrow_head(painter, sb, sb - sa, 12.0, col);
        let font = 12.0 * cam.zoom.min(1.5);
        if !l.label.is_empty() && font >= 6.0 {
            let mid = sa + (sb - sa) * 0.5;
            let galley = painter.layout_no_wrap(l.label.clone(), FontId::proportional(font), Color32::WHITE);
            let r = Rect::from_center_size(mid, galley.size() + vec2(font, font * 0.5));
            painter.rect_filled(r, 8.0, Color32::from_rgb(40, 32, 56));
            painter.rect_stroke(r, 8.0, Stroke::new(1.0, col), StrokeKind::Inside);
            painter.galley(r.center() - galley.size() * 0.5, galley, Color32::WHITE);
        }
    }
}

fn draw_items(app: &mut FrankApp, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    let story_cur = app.story.as_ref().map(|s| s.current);
    let story_start = (!app.doc.links.is_empty()).then(|| app.doc.story_start()).flatten();
    let editing = app.canvas.editing;
    let mut auto_sizes = Vec::new();

    for item in &app.doc.items {
        let tr = app.doc.transform_at(item, app.time);
        let bb = tr.aabb();
        let screen_bb = Rect::from_min_max(cam.to_screen(rect, bb.min), cam.to_screen(rect, bb.max)).expand(40.0);
        if !screen_bb.intersects(rect) {
            continue;
        }
        let edit_field = editing.filter(|e| e.0 == item.id).map(|e| e.1);
        if let Some(size) = draw_item(painter, rect, &cam, item, &tr, edit_field) {
            auto_sizes.push((item.id, size));
        }
        if Some(item.id) == story_cur {
            let r = Rect::from_center_size(cam.to_screen(rect, tr.pos), vec(tr.size) * cam.zoom * tr.scale);
            let shape = epaint::RectShape::stroke(r.expand(6.0), 10.0, Stroke::new(3.0, theme::PUMPKIN), StrokeKind::Outside)
                .with_angle(tr.rotation);
            painter.add(shape);
        }
        if Some(item.id) == story_start && cam.zoom > 0.3 {
            let p = cam.to_screen(rect, tr.corners()[0]) - vec2(0.0, 10.0);
            painter.text(p, Align2::LEFT_BOTTOM, "▶ START", FontId::proportional(12.0), theme::SLIME);
        }
    }

    // Notes grow to fit their text; text labels hug theirs (Milanote/Figma behaviour).
    for (id, size) in auto_sizes {
        if let Some(item) = app.doc.item_mut(id)
            && (item.transform.size - size).length() > 0.5
        {
            item.transform.size = size;
        }
    }
}

/// Draws one item. Returns an auto-fit size for text-driven items when it differs.
fn draw_item(
    painter: &Painter,
    rect: Rect,
    cam: &Camera,
    item: &Item,
    tr: &Transform,
    editing: Option<Field>,
) -> Option<V2> {
    let s = cam.zoom * tr.scale;
    let center = cam.to_screen(rect, tr.pos);
    let screen_rect = Rect::from_center_size(center, vec(tr.size) * s);
    let op = tr.opacity;
    let st = &item.style;
    let fill = color(st.fill, op);
    let stroke = Stroke::new(st.stroke_width * s, color(st.stroke, op));
    let text_col = color(st.text_color, op);
    let rot = tr.rotation;
    // Top-left corner of the local box, offset by `l` (local units), in screen space.
    let rot2 = egui::emath::Rot2::from_angle(rot);
    let at = |l: Vec2| center + rot2 * (vec2(-tr.size.x * 0.5, -tr.size.y * 0.5) * s + l * s);

    let text_shape = |text: &str, font: f32, wrap: f32, local: Vec2| {
        let galley = painter.layout(text.to_owned(), FontId::proportional(font * s), text_col, wrap * s);
        let size = galley.size() / s;
        (epaint::TextShape::new(at(local), galley, text_col).with_angle(rot), size)
    };

    match &item.kind {
        ItemKind::Note { text } => {
            let shadow = epaint::RectShape::filled(screen_rect.translate(vec2(0.0, 4.0 * s)), 6.0 * s, Color32::from_black_alpha((90.0 * op) as u8));
            painter.add(shadow.with_angle(rot));
            painter.add(epaint::RectShape::new(screen_rect, 6.0 * s, fill, stroke, StrokeKind::Inside).with_angle(rot));
            let wrap = tr.size.x - NOTE_PAD * 2.0;
            let shown = if text.is_empty() && editing.is_none() { "Empty note" } else { text.as_str() };
            let (shape, size) = text_shape(shown, NOTE_FONT, wrap, vec2(NOTE_PAD, NOTE_PAD));
            if editing.is_none() && s * NOTE_FONT > 2.0 {
                painter.add(shape);
            }
            let h = (size.y + NOTE_PAD * 2.0).max(60.0);
            return ((h - tr.size.y).abs() > 0.5).then_some(v2(tr.size.x, h));
        }
        ItemKind::Scene { title, body } => {
            painter.add(epaint::RectShape::new(screen_rect, 10.0 * s, fill, stroke, StrokeKind::Inside).with_angle(rot));
            let header = Rect::from_min_size(screen_rect.min, vec2(screen_rect.width(), SCENE_HEADER * s));
            let header_fill = color(st.stroke, op * 0.35);
            painter.add(
                epaint::RectShape::filled(header, CornerRadius { nw: (10.0 * s) as u8, ne: (10.0 * s) as u8, sw: 0, se: 0 }, header_fill)
                    .with_angle_and_pivot(rot, center),
            );
            if s * NOTE_FONT > 2.0 {
                if editing != Some(Field::Title) {
                    let (shape, _) = text_shape(title, 17.0, tr.size.x - 24.0, vec2(12.0, 8.0));
                    painter.add(shape);
                }
                if editing != Some(Field::Main) {
                    let (shape, _) = text_shape(body, 14.0, tr.size.x - 24.0, vec2(12.0, SCENE_HEADER + 10.0));
                    painter.add(shape);
                }
            }
        }
        ItemKind::Text { text, font_size } => {
            let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(font_size * s), text_col);
            let size = galley.size() / s;
            if editing.is_none() && font_size * s > 1.5 {
                painter.add(epaint::TextShape::new(at(Vec2::ZERO), galley, text_col).with_angle(rot));
            }
            let size = V2 { x: size.x.max(20.0), y: size.y.max(10.0) };
            return ((size - tr.size).length() > 0.5).then_some(size);
        }
        ItemKind::Rect { radius } => {
            painter.add(epaint::RectShape::new(screen_rect, radius * s, fill, stroke, StrokeKind::Inside).with_angle(rot));
        }
        ItemKind::Ellipse => {
            let h = tr.size * 0.5;
            let pts: Vec<Pos2> = (0..64)
                .map(|i| {
                    let a = i as f32 / 64.0 * std::f32::consts::TAU;
                    cam.to_screen(rect, tr.local_to_world(v2(a.cos() * h.x, a.sin() * h.y)))
                })
                .collect();
            painter.add(Shape::convex_polygon(pts, fill, stroke));
        }
        ItemKind::Path { points, closed } => {
            let pts: Vec<Pos2> = Item::path_outline(points, *closed)
                .into_iter()
                .map(|p| cam.to_screen(rect, tr.local_to_world(p)))
                .collect();
            if *closed {
                painter.add(Shape::convex_polygon(pts, fill, stroke));
            } else {
                painter.add(Shape::line(pts, stroke));
            }
        }
        // ponytail: placeholder drawing until agent canvas-moodboard implements these.
        ItemKind::Media { .. } | ItemKind::Wall { .. } | ItemKind::BoardRef { .. } => {
            painter.add(epaint::RectShape::new(screen_rect, 10.0 * s, fill, stroke, StrokeKind::Inside).with_angle(rot));
        }
    }
    None
}

fn draw_overlays(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    let t = app.time;
    let hover = ui.input(|i| i.pointer.hover_pos());

    // Selection outlines + handles.
    for id in &app.sel.items {
        let Some(item) = app.doc.item(*id) else { continue };
        let tr = app.doc.transform_at(item, t);
        let corners: Vec<Pos2> = tr.corners().iter().map(|c| cam.to_screen(rect, *c)).collect();
        painter.add(Shape::closed_line(corners, Stroke::new(1.5, theme::ACCENT)));
        if app.doc.timeline.is_animated(*id) {
            let p = cam.to_screen(rect, tr.corners()[1]) + vec2(6.0, -6.0);
            painter.text(p, Align2::LEFT_BOTTOM, "◆", FontId::proportional(12.0), theme::PUMPKIN);
        }
    }
    if let (Some(id), Tool::Select, None) = (app.sel.single(), app.tool, app.canvas.editing)
        && let Some(item) = app.doc.item(id)
    {
        let tr = app.doc.transform_at(item, t);
        let h = handles(&tr, &cam, rect);
        painter.line_segment([h.rotate_base, h.rotate], Stroke::new(1.0, theme::ACCENT));
        painter.circle(h.rotate, HANDLE_R, Color32::WHITE, Stroke::new(1.5, theme::ACCENT));
        for c in h.corners {
            let r = Rect::from_center_size(c, Vec2::splat(HANDLE_R * 1.6));
            painter.rect(r, 2.0, Color32::WHITE, Stroke::new(1.5, theme::ACCENT), StrokeKind::Middle);
        }
        painter.circle(h.port, HANDLE_R + 1.0, theme::SLIME, Stroke::new(1.5, theme::CANVAS));
        painter.text(h.port, Align2::CENTER_CENTER, "+", FontId::proportional(13.0), theme::CANVAS);
    }

    // In-progress drags.
    if let Some(hp) = hover {
        let w = cam.to_world(rect, hp);
        match &app.canvas.drag {
            Drag::Marquee { start, .. } => {
                let r = Rect::from_two_pos(cam.to_screen(rect, *start), hp);
                painter.rect(r, 0.0, theme::ACCENT.gamma_multiply(0.12), Stroke::new(1.0, theme::ACCENT), StrokeKind::Inside);
            }
            Drag::Connect { from } => {
                if let Some(item) = app.doc.item(*from) {
                    let tr = app.doc.transform_at(item, t);
                    let a = cam.to_screen(rect, box_exit(&tr, w));
                    let pts = [a, hp];
                    painter.extend(Shape::dashed_line(&pts, Stroke::new(2.0, theme::SLIME), 8.0, 5.0));
                    arrow_head(painter, hp, hp - a, 12.0, theme::SLIME);
                }
            }
            _ => {}
        }
    }

    // Pen path preview.
    if !app.canvas.pen.is_empty() {
        let pen = &app.canvas.pen;
        let pts: Vec<Pos2> = Item::path_outline(pen, false).into_iter().map(|p| cam.to_screen(rect, p)).collect();
        painter.add(Shape::line(pts, Stroke::new(2.0, theme::SLIME)));
        if let (Some(last), Some(hp), Drag::None) = (pen.last(), hover, &app.canvas.drag) {
            painter.extend(Shape::dashed_line(&[cam.to_screen(rect, last.p), hp], Stroke::new(1.0, theme::SLIME), 6.0, 4.0));
        }
        for (i, p) in pen.iter().enumerate() {
            let sp = cam.to_screen(rect, p.p);
            if p.handle != V2::ZERO {
                let (h1, h2) = (cam.to_screen(rect, p.p + p.handle), cam.to_screen(rect, p.p - p.handle));
                painter.line_segment([h1, h2], Stroke::new(1.0, theme::ACCENT));
                painter.circle_filled(h1, 3.0, theme::ACCENT);
                painter.circle_filled(h2, 3.0, theme::ACCENT);
            }
            let closing = i == 0 && pen.len() >= 2 && hover.is_some_and(|h| h.distance(sp) < 10.0);
            let r = if closing { 7.0 } else { 4.0 };
            painter.rect(Rect::from_center_size(sp, Vec2::splat(r * 2.0)), 1.0, Color32::WHITE, Stroke::new(1.5, theme::SLIME), StrokeKind::Middle);
        }
    }

    if app.record {
        painter.rect_stroke(rect.shrink(2.0), 0.0, Stroke::new(3.0, theme::BLOOD), StrokeKind::Inside);
    }
}

fn inline_editor(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect) {
    let Some((id, field)) = app.canvas.editing else { return };
    let cam = app.canvas.cam;
    let Some(item) = app.doc.item(id) else {
        app.canvas.editing = None;
        return;
    };
    let tr = app.doc.transform_at(item, app.time);
    let s = cam.zoom * tr.scale;
    let tl = cam.to_screen(rect, tr.pos) - vec(tr.size) * s * 0.5;
    let text_col = color(item.style.text_color, 1.0);
    let Some(item) = app.doc.item_mut(id) else { return };

    let (text, area, font, multiline) = match (&mut item.kind, field) {
        (ItemKind::Note { text }, _) => {
            let r = Rect::from_min_size(tl + Vec2::splat(NOTE_PAD * s), vec2((tr.size.x - NOTE_PAD * 2.0) * s, (tr.size.y - NOTE_PAD * 2.0) * s));
            (text, r, NOTE_FONT, true)
        }
        (ItemKind::Scene { title, .. }, Field::Title) => {
            (title, Rect::from_min_size(tl + vec2(12.0, 8.0) * s, vec2(tr.size.x - 24.0, 22.0) * s), 17.0, false)
        }
        (ItemKind::Scene { body, .. }, Field::Main) => {
            let top = SCENE_HEADER + 10.0;
            (body, Rect::from_min_size(tl + vec2(12.0, top) * s, vec2(tr.size.x - 24.0, tr.size.y - top - 8.0) * s), 14.0, true)
        }
        (ItemKind::Text { text, font_size }, _) => {
            let f = *font_size;
            (text, Rect::from_min_size(tl, vec2(tr.size.x + 80.0, tr.size.y + f) * s), f, true)
        }
        _ => {
            app.canvas.editing = None;
            return;
        }
    };
    let edit = if multiline { egui::TextEdit::multiline(text) } else { egui::TextEdit::singleline(text) };
    let edit = edit
        .id_salt(("inline_edit", id))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(FontId::proportional(font * s))
        .text_color(text_col)
        .desired_width(area.width());
    let resp = ui.put(area, edit);
    if app.canvas.focus_edit {
        resp.request_focus();
        app.canvas.focus_edit = false;
    } else if !resp.has_focus() {
        app.canvas.editing = None;
    }
}

fn hud(app: &FrankApp, painter: &Painter, rect: Rect) {
    let (_icon, name, hint) = app.tool.info();
    let font = FontId::proportional(13.0);
    painter.text(rect.left_bottom() + vec2(12.0, -10.0), Align2::LEFT_BOTTOM, format!("{name}  ·  {hint}"), font.clone(), theme::TEXT_DIM);
    let zoom = format!("{:.0}%", app.canvas.cam.zoom * 100.0);
    painter.text(rect.right_bottom() + vec2(-12.0, -10.0), Align2::RIGHT_BOTTOM, zoom, font.clone(), theme::TEXT_DIM);
    if app.record {
        painter.text(rect.left_top() + vec2(12.0, 10.0), Align2::LEFT_TOP, "⏺ REC: edits write keyframes", font, theme::BLOOD);
    }
    if app.doc.items.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Empty board. Double-click to add a note, or pick a tool on the left.",
            FontId::proportional(16.0),
            theme::TEXT_DIM,
        );
    }
}
