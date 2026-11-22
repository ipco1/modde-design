//! The infinite canvas: camera, rendering and all pointer tools.
//!
//! Look: v3 mood board (`docs/design/frankencanvas-v3.png`): light grey board, white cards with a soft
//! shadow, grey walls that stack cards, board cards with a thumbnail of the board inside.
//! OWNER: agent `canvas-moodboard`.

use fc_core::{Command, command};
use crate::app::{FrankApp, Tool};
use crate::icons::{self, Icon};
use crate::media::MediaFrame;
use crate::theme::{self, color, to_v2, vec};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2, epaint, pos2, vec2,
};
use fc_core::{Aabb, Board, BoardId, BoardKind, Document, Id, Item, ItemKind, MediaKind, PathPoint, Transform, V2, v2, wall};
use std::collections::{HashMap, HashSet};

pub const NOTE_PAD: f32 = 12.0;
pub const NOTE_FONT: f32 = 14.0;
pub const SCENE_HEADER: f32 = 34.0;
const HANDLE_R: f32 = 6.0;

// v3 palette (isaac-dsgn: grey chrome, one blue accent). Text colours meet 4.5:1 on white, wall and board.
// ponytail: these belong in theme.rs; kept local so this file doesn't depend on the theme agent's names.
const BOARD_BG: Color32 = Color32::from_rgb(0xEB, 0xED, 0xEE);
const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
const INK_2: Color32 = Color32::from_rgb(0x3F, 0x3F, 0x46);
/// Secondary text: 5.1:1 on the board, 5.6:1 on walls, 6:1 on white.
const MUTED: Color32 = Color32::from_rgb(0x63, 0x63, 0x6B);
const HAIRLINE: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE7);
const SKELETON: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE7);
const SKELETON_HI: Color32 = Color32::from_rgb(0xEF, 0xEF, 0xF1);
const LINK: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xAA);
const WALL_BAR: Color32 = Color32::from_rgb(0x71, 0x71, 0x7A);
// ponytail: "Start" pill colours are my choice (green = state, as in v3's `set` pills).
const START_FG: Color32 = Color32::from_rgb(0x15, 0x80, 0x3D);
const START_BG: Color32 = Color32::from_rgb(0xDC, 0xFC, 0xE7);

const CARD_R: f32 = 10.0;
const WALL_R: f32 = 14.0;
/// Caption row under an image (v3: 12 px text in a ~32 px row).
const CAPTION_H: f32 = 32.0;
const CAPTION_FONT: f32 = 12.0;
/// Bottom row of a board card (icon + name + count).
const BOARD_ROW_H: f32 = 36.0;
const THUMB_INSET: f32 = 8.0;
/// Wall header: accent bar at x 12, title after it.
const WALL_TITLE_X: f32 = 23.0;
const MIN_WALL_W: f32 = 120.0;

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
    /// `drop` = wall + insertion index under the pointer (cards only), for the drop indicator.
    Move { start: V2, origins: Vec<(Id, V2)>, drop: Option<(Id, usize)> },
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
    /// Inline editor text. The model is only changed through `ItemUpdate` commands.
    edit_buf: String,
    /// Which (item, field) `edit_buf` was loaded from; `None` = load it on the next frame.
    edit_loaded: Option<(Id, Field)>,
    /// Escape was pressed while editing: a board rename is dropped instead of committed.
    edit_cancel: bool,
    pub rect: Rect,
    pub fit_requested: bool,
    /// Camera per board, so going back to a board restores its view.
    pub cameras: HashMap<BoardId, Camera>,
    /// Keep fitting while the window settles to its real size at startup.
    pub startup_frames: u8,
    menu_world: V2,
    /// Media cards whose height was already matched to the file's aspect ratio (board, item).
    sized: HashSet<(BoardId, Id)>,
}

impl Default for CanvasState {
    fn default() -> Self {
        CanvasState {
            cam: Camera::default(),
            drag: Drag::None,
            pen: Vec::new(),
            editing: None,
            focus_edit: false,
            edit_buf: String::new(),
            edit_loaded: None,
            edit_cancel: false,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0)),
            fit_requested: false,
            startup_frames: 10,
            cameras: Default::default(),
            menu_world: V2::ZERO,
            sized: HashSet::new(),
        }
    }
}

impl CanvasState {
    pub fn remember_camera(&mut self, board: BoardId) {
        self.cameras.insert(board, self.cam);
    }

    /// Restores the board's last camera, or fits the board on first visit.
    pub fn restore_camera(&mut self, board: BoardId) {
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
        // The text is read from the item on the editor's first frame.
        self.edit_loaded = None;
        self.edit_cancel = false;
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

    // Milanote has no dot grid; the board is a flat light grey.
    painter.rect_filled(rect, 0.0, BOARD_BG);

    navigate(app, ui, &response, rect);
    pointer(app, ui, &response, rect);
    context_menu(app, &response);

    let hovered = response
        .hover_pos()
        .filter(|_| response.hovered())
        .and_then(|p| hit(&app.doc, app.canvas.cam.to_world(rect, p), app.time));

    draw_links(app, &painter, rect);
    draw_items(app, ui, &painter, rect, hovered);
    draw_overlays(app, ui, &painter, rect);
    inline_editor(app, ui, rect);
    empty_hint(app, &painter, rect);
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

// ---------------------------------------------------------------- hit testing

/// Topmost item under `p`. Cards in a wall are drawn above their wall, so they win over it.
fn hit(doc: &Document, p: V2, t: f32) -> Option<Id> {
    let id = doc.hit_test(p, t)?;
    if wall::is_wall(doc, id)
        && let Some(card) =
            doc.items.iter().rev().find(|i| i.parent == Some(id) && doc.transform_at(i, t).aabb().contains(p))
    {
        return Some(card.id);
    }
    Some(id)
}

/// Item draw order: back to front, each wall immediately followed by its cards.
/// Also returns the number of cards per wall.
fn draw_order(doc: &Document) -> (Vec<usize>, HashMap<Id, usize>) {
    let walls: HashSet<Id> = doc.items.iter().filter(|i| matches!(i.kind, ItemKind::Wall { .. })).map(|i| i.id).collect();
    let in_wall = |i: &Item| i.parent.is_some_and(|p| walls.contains(&p));
    let mut kids: HashMap<Id, Vec<usize>> = HashMap::new();
    for (k, it) in doc.items.iter().enumerate() {
        if in_wall(it)
            && let Some(p) = it.parent
        {
            kids.entry(p).or_default().push(k);
        }
    }
    let mut out = Vec::with_capacity(doc.items.len());
    for (k, it) in doc.items.iter().enumerate() {
        if in_wall(it) {
            continue;
        }
        out.push(k);
        if let Some(c) = kids.get(&it.id) {
            out.extend(c);
        }
    }
    let counts = kids.into_iter().map(|(w, c)| (w, c.len())).collect();
    (out, counts)
}

fn is_wall_item(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Wall { .. })
}

// ---------------------------------------------------------------- pointer tools

fn pointer(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let cam = app.canvas.cam;
    let Some(screen) = response.interact_pointer_pos().or(response.hover_pos()) else { return };
    let w = cam.to_world(rect, screen);
    let shift = ui.input(|i| i.modifiers.shift);

    if matches!(
        app.tool,
        Tool::Note | Tool::Wall | Tool::Board | Tool::Scene | Tool::Text | Tool::Rect | Tool::Ellipse | Tool::Pen
    ) {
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
        if let Some(id) = hit(&app.doc, w, app.time)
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
            } else if let Some(id) = hit(&app.doc, w0, t) {
                if !app.sel.items.contains(&id) {
                    if shift {
                        app.sel.items.push(id);
                    } else {
                        app.sel.set(id);
                    }
                }
                start_move(app, w0)
            } else {
                if !shift {
                    app.sel.clear();
                }
                Drag::Marquee { start: w0, additive: shift }
            }
        }
        Tool::Rect | Tool::Ellipse => {
            let kind = if app.tool == Tool::Rect { ItemKind::Rect { radius: 0.0 } } else { ItemKind::Ellipse };
            match create_item(app, kind, w0, v2(1.0, 1.0), None) {
                Some(id) => {
                    app.sel.set(id);
                    Drag::Create { id, start: w0 }
                }
                None => Drag::None,
            }
        }
        Tool::Connect => match hit(&app.doc, w0, t) {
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
        Tool::Wall => {
            add_wall(app, w0);
            Drag::None
        }
        Tool::Board => {
            add_board(app, w0, BoardKind::Board);
            Drag::None
        }
    };
}

/// Starts moving the selection. Cards leave their wall as soon as the drag starts
/// (unless their wall is moving with them) and come to the front.
fn start_move(app: &mut FrankApp, w0: V2) -> Drag {
    let t = app.time;
    let board = app.current;
    let sel = app.sel.items.clone();
    let parent_moves = |doc: &Document, id: Id| doc.item(id).and_then(|i| i.parent).is_some_and(|p| sel.contains(&p));
    let detach: Vec<Id> = sel
        .iter()
        .copied()
        .filter(|id| !parent_moves(&app.doc, *id) && app.doc.item(*id).is_some_and(|i| i.parent.is_some()))
        .collect();
    if !detach.is_empty() {
        let _ = app.dispatch(Command::WallDetach(command::WallDetach { board, items: detach }));
    }
    let moving: Vec<Id> = sel.iter().copied().filter(|id| !parent_moves(&app.doc, *id)).collect();
    if !moving.is_empty() {
        let _ = app.dispatch(Command::ItemsReorder(command::ItemsReorder { board, items: moving.clone(), to: command::Order::Front }));
    }
    let origins = moving
        .iter()
        .filter_map(|id| app.doc.item(*id).map(|it| (*id, app.doc.transform_at(it, t).pos)))
        .collect();
    Drag::Move { start: w0, origins, drop: None }
}

/// Resize / rotate / connect handles of the single selected item.
fn handle_drag(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Drag> {
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    let tr = app.doc.transform_at(item, app.time);
    let cam = app.canvas.cam;
    let h = handles(&tr, &cam, rect);
    let near = |p: Pos2| p.distance(screen) <= HANDLE_R + 3.0;
    if rotatable(item) && near(h.rotate) {
        let center = tr.pos;
        let w = cam.to_world(rect, screen);
        return Some(Drag::Rotate { id, center, start_angle: angle(w - center), orig: tr.rotation });
    }
    if near(h.port) {
        return Some(Drag::Connect { from: id });
    }
    if resizable(item) {
        let signs = [v2(-1.0, -1.0), v2(1.0, -1.0), v2(1.0, 1.0), v2(-1.0, 1.0)];
        for (c, s) in h.corners.iter().zip(signs) {
            if near(*c) {
                return Some(Drag::Resize { id, corner: s, orig: tr, orig_kind: item.kind.clone() });
            }
        }
    }
    None
}

/// Walls and stacked cards stay upright (the wall layout resets rotation).
fn rotatable(item: &Item) -> bool {
    !is_wall_item(item) && item.parent.is_none()
}

/// Stacked cards take the wall's width, so they have no resize handles.
fn resizable(item: &Item) -> bool {
    item.parent.is_none()
}

fn update_drag(app: &mut FrankApp, w: V2, shift: bool) {
    let (t, rec) = (app.time, app.record);
    let board = app.current;
    let mut drag = std::mem::replace(&mut app.canvas.drag, Drag::None);
    match &mut drag {
        Drag::Move { start, origins, drop } => {
            let mut d = w - *start;
            if shift {
                if d.x.abs() > d.y.abs() { d.y = 0.0 } else { d.x = 0.0 }
            }
            let moves: Vec<command::ItemPos> = origins.iter().map(|(id, o)| command::ItemPos { item: *id, pos: *o + d }).collect();
            let moved_wall = origins.iter().any(|(id, _)| wall::is_wall(&app.doc, *id));
            // The command re-stacks walls, so a moved wall's cards follow it.
            let _ = app.dispatch(Command::ItemsMove(command::ItemsMove { board, moves, time: t, record: rec }));
            if moved_wall {
                *drop = None;
            } else {
                *drop = wall::wall_at(&app.doc, w, None).map(|wl| (wl, wall::insertion_index(&app.doc, wl, w)));
            }
        }
        Drag::Resize { id, corner, orig, orig_kind } => {
            let (id, corner, orig) = (*id, *corner, *orig);
            let h = orig.size * 0.5;
            let anchor = v2(-corner.x * h.x, -corner.y * h.y);
            let local = orig.world_to_local(w);
            let mut size = (local - anchor).abs();
            let keep_aspect = matches!(orig_kind, ItemKind::Text { .. } | ItemKind::Media { .. });
            if shift || keep_aspect {
                let ratio = orig.size.x / orig.size.y.max(1e-3);
                size = if size.x / size.y.max(1e-3) > ratio { v2(size.y * ratio, size.y) } else { v2(size.x, size.x / ratio) };
            }
            size = size.max(v2(8.0, 8.0));
            let is_wall = matches!(orig_kind, ItemKind::Wall { .. });
            if is_wall {
                size.x = size.x.max(MIN_WALL_W);
            }
            let center = orig.local_to_world(anchor + v2(corner.x * size.x, corner.y * size.y) * 0.5);
            // Text labels re-fit their box to the text every frame, so their font size is set from the
            // drag start instead of scaling relative to the current (auto-fitted) size.
            let text_font = match &*orig_kind {
                ItemKind::Text { font_size: f0, .. } => Some((f0 * size.y / orig.size.y.max(1e-3)).max(4.0)),
                _ => None,
            };
            // `scale_content` scales path points relative to the current size, which is last frame's
            // `size`, so the points end up at `orig` points × size / orig.size as before.
            let cmd = command::ItemTransform {
                board,
                item: id,
                pos: Some(center),
                size: Some(size),
                scale_content: text_font.is_none(),
                time: t,
                record: rec,
                ..Default::default()
            };
            // The command re-stacks a resized wall's cards.
            let _ = app.dispatch(Command::ItemTransform(cmd));
            if let Some(f) = text_font {
                let _ = app.dispatch(Command::ItemUpdate(command::ItemUpdate { board, item: id, font_size: Some(f), ..Default::default() }));
            }
        }
        Drag::Rotate { id, center, start_angle, orig } => {
            let mut a = *orig + angle(w - *center) - *start_angle;
            if shift {
                let step = 15f32.to_radians();
                a = (a / step).round() * step;
            }
            let cmd = command::ItemTransform { board, item: *id, rotation: Some(a), time: t, record: rec, ..Default::default() };
            let _ = app.dispatch(Command::ItemTransform(cmd));
        }
        Drag::Create { id, start } => {
            let mut d = w - *start;
            if shift {
                let m = d.x.abs().max(d.y.abs());
                d = v2(m * d.x.signum(), m * d.y.signum());
            }
            let cmd = command::ItemTransform {
                board,
                item: *id,
                pos: Some(*start + d * 0.5),
                size: Some(d.abs().max(v2(1.0, 1.0))),
                time: t,
                ..Default::default()
            };
            let _ = app.dispatch(Command::ItemTransform(cmd));
        }
        Drag::PenHandle => {
            if let Some(last) = app.canvas.pen.last_mut() {
                last.handle = w - last.p;
            }
        }
        Drag::None | Drag::Pan | Drag::Marquee { .. } | Drag::Connect { .. } => {}
    }
    app.canvas.drag = drag;
}

fn end_drag(app: &mut FrankApp, w: V2) {
    let t = app.time;
    let board = app.current;
    match std::mem::replace(&mut app.canvas.drag, Drag::None) {
        Drag::Move { origins, .. } => {
            let moving: Vec<Id> = origins.iter().map(|o| o.0).collect();
            let has_wall = moving.iter().any(|id| wall::is_wall(&app.doc, *id));
            if !has_wall && let Some(target) = wall::wall_at(&app.doc, w, None) {
                // Dropped on a wall: stack the cards there, keeping their top-to-bottom order.
                let first = wall::insertion_index(&app.doc, target, w);
                let mut cards = moving;
                let y = |id: &Id| app.doc.item(*id).map_or(0.0, |i| i.transform.pos.y);
                cards.sort_by(|a, b| y(a).total_cmp(&y(b)));
                let cmd = command::WallInsert { board, wall: target, items: cards, index: Some(first) };
                let _ = app.dispatch(Command::WallInsert(cmd));
            }
            // Walls were already re-stacked by the move / insert commands.
        }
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
            if app.doc.item(id).is_some_and(|i| i.transform.size.x < 4.0 && i.transform.size.y < 4.0) {
                let cmd = command::ItemTransform { board, item: id, size: Some(v2(120.0, 120.0)), time: t, ..Default::default() };
                let _ = app.dispatch(Command::ItemTransform(cmd));
            }
            app.tool = Tool::Select;
        }
        Drag::Connect { from } => {
            let target = hit(&app.doc, w, t).filter(|to| *to != from);
            let to = target.or_else(|| {
                // Dropped on empty space: branch into a new item of the same family.
                let kind = match &app.doc.item(from)?.kind {
                    ItemKind::Scene { .. } => ItemKind::Scene { title: "New scene".into(), body: String::new() },
                    ItemKind::Note { .. } => ItemKind::Note { text: String::new() },
                    _ => return None,
                };
                let size = app.doc.item(from)?.transform.size;
                let id = create_item(app, kind, w + v2(size.x * 0.5, 0.0), size, None)?;
                app.canvas.start_editing(id, Field::Main);
                Some(id)
            });
            if let Some(to) = to
                && let Ok(out) = app.dispatch(Command::LinkCreate(command::LinkCreate { board, from, to, label: None }))
                && let Some(&link) = out.links.first()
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
            if let Some(id) = hit(&app.doc, w, t) {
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
        Tool::Wall => add_wall(app, w),
        Tool::Board => add_board(app, w, BoardKind::Board),
        Tool::Rect | Tool::Ellipse => {
            let kind = if app.tool == Tool::Rect { ItemKind::Rect { radius: 0.0 } } else { ItemKind::Ellipse };
            if let Some(id) = create_item(app, kind, w, v2(120.0, 120.0), None) {
                app.sel.set(id);
            }
            app.tool = Tool::Select;
        }
        Tool::Pen => {
            pen_add_point(app, w, screen, rect);
        }
        Tool::Hand => {}
    }
}

fn double_click(app: &mut FrankApp, w: V2) {
    if app.tool != Tool::Select {
        return;
    }
    let Some(id) = hit(&app.doc, w, app.time) else {
        create_text_item(app, Tool::Note, w);
        return;
    };
    let Some(item) = app.doc.item(id) else { return };
    let tr = app.doc.transform_at(item, app.time);
    let local_y = tr.world_to_local(w).y + tr.size.y * 0.5; // from the top edge
    let field = match item.kind {
        ItemKind::BoardRef { board } => {
            if local_y > tr.size.y - BOARD_ROW_H {
                Field::Title // rename
            } else {
                app.open_board(board);
                return;
            }
        }
        ItemKind::Wall { .. } if local_y < wall::HEADER => Field::Title,
        // Double-click inside a wall adds a note to it (Milanote column behaviour).
        ItemKind::Wall { .. } => {
            create_text_item(app, Tool::Note, w);
            return;
        }
        ItemKind::Scene { .. } if local_y < SCENE_HEADER => Field::Title,
        ItemKind::Note { .. } | ItemKind::Scene { .. } | ItemKind::Text { .. } => Field::Main,
        _ => return,
    };
    app.sel.set(id);
    app.canvas.start_editing(id, field);
}

fn create_text_item(app: &mut FrankApp, tool: Tool, w: V2) {
    let (kind, size, field) = match tool {
        Tool::Note => (ItemKind::Note { text: String::new() }, v2(220.0, 120.0), Field::Main),
        Tool::Scene => (ItemKind::Scene { title: "New scene".into(), body: String::new() }, v2(240.0, 140.0), Field::Title),
        _ => (ItemKind::Text { text: "Text".into(), font_size: 24.0 }, v2(60.0, 30.0), Field::Main),
    };
    // Notes dropped over a wall are stacked in it at that point.
    let into_wall = if tool == Tool::Note { wall_slot_at(app, w) } else { None };
    app.tool = Tool::Select;
    let Some(id) = create_item(app, kind, w, size, into_wall) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, field);
}

/// The wall under `w` and the insertion index there, if any.
fn wall_slot_at(app: &FrankApp, w: V2) -> Option<(Id, usize)> {
    wall::wall_at(&app.doc, w, None).map(|wl| (wl, wall::insertion_index(&app.doc, wl, w)))
}

/// Adds an item centred at `pos` on the current board (optionally stacked in a wall) via `ItemCreate`.
/// Returns the new id; on error the status line has the message.
fn create_item(app: &mut FrankApp, kind: ItemKind, pos: V2, size: V2, wall: Option<(Id, usize)>) -> Option<Id> {
    let cmd = command::ItemCreate {
        board: app.current,
        kind,
        pos: Some(pos),
        size: Some(size),
        name: None,
        wall: wall.map(|w| w.0),
        index: wall.map(|w| w.1),
    };
    app.dispatch(Command::ItemCreate(cmd)).ok()?.items.first().copied()
}

fn add_wall(app: &mut FrankApp, w: V2) {
    app.tool = Tool::Select;
    let kind = ItemKind::Wall { title: String::new() };
    let Some(id) = create_item(app, kind, w, v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT), None) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Title);
}

fn add_board(app: &mut FrankApp, w: V2, kind: BoardKind) {
    let parent = app.current;
    let name = match kind {
        BoardKind::Board => "New board",
        BoardKind::Folder => "New folder",
    };
    app.tool = Tool::Select;
    let slot = wall_slot_at(app, w);
    let (wall, index) = (slot.map(|s| s.0), slot.map(|s| s.1));
    let cmd = Command::BoardCreate(command::BoardCreate { parent, name: name.into(), kind, at: Some(w), wall, index });
    let Some(&card) = app.dispatch(cmd).ok().and_then(|o| o.items.first().copied()).as_ref() else { return };
    app.sel.set(card);
    // ponytail: Milanote focuses the new board's name; I do the same (double-click the name row to rename later).
    app.canvas.start_editing(card, Field::Title);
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
    // Fewer than 2 points is not a path; leaving the Pen tool then just drops them (no error).
    if points.len() < 2 {
        return;
    }
    // The command gives closed paths their fill.
    let cmd = command::PathCreate { board: app.current, points, closed, name: None };
    if let Ok(out) = app.dispatch(Command::PathCreate(cmd))
        && let Some(&id) = out.items.first()
    {
        app.sel.set(id);
        app.tool = Tool::Select;
    }
}

fn context_menu(app: &mut FrankApp, response: &egui::Response) {
    response.context_menu(|ui| {
        let w = app.canvas.menu_world;
        if !app.sel.items.is_empty() {
            if let Some(board) = app.sel.single().and_then(|id| match app.doc.item(id)?.kind {
                ItemKind::BoardRef { board } => Some(board),
                _ => None,
            }) && ui.button("Open").clicked()
            {
                app.open_board(board);
                ui.close();
                return;
            }
            if ui.button("Duplicate").clicked() {
                app.duplicate_selection();
                ui.close();
            }
            if let Some(id) = app.sel.single() {
                let board = app.current;
                for (label, to) in [("Bring forward", command::Order::Forward), ("Send backward", command::Order::Backward)] {
                    if ui.button(label).clicked() {
                        let _ = app.dispatch(Command::ItemsReorder(command::ItemsReorder { board, items: vec![id], to }));
                        ui.close();
                    }
                }
            }
            if ui.button("Delete").clicked() {
                app.delete_selection();
                ui.close();
            }
            ui.separator();
        }
        if ui.button("New note").clicked() {
            create_text_item(app, Tool::Note, w);
            ui.close();
        }
        if ui.button("New wall").clicked() {
            add_wall(app, w);
            ui.close();
        }
        if ui.button("New board").clicked() {
            add_board(app, w, BoardKind::Board);
            ui.close();
        }
        if ui.button("New folder").clicked() {
            add_board(app, w, BoardKind::Folder);
            ui.close();
        }
        if ui.button("Upload media…").clicked() {
            ui.close();
            crate::import::open_file_dialog(app);
        }
        ui.separator();
        for (label, tool) in [("Add scene", Tool::Scene), ("Add text", Tool::Text)] {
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

// ponytail: lines with a free end (DR5.16) aren't drawn yet; phase 2 draws points, anchors and styles.
fn link_endpoints(doc: &Document, link: &fc_core::Link, t: f32) -> Option<(V2, V2)> {
    let a = doc.transform_at(doc.item(link.from.item_id()?)?, t);
    let b = doc.transform_at(doc.item(link.to.item_id()?)?, t);
    Some((box_exit(&a, b.pos), box_exit(&b, a.pos)))
}

fn link_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Id> {
    let cam = app.canvas.cam;
    app.doc.links.iter().find_map(|l| {
        let (a, b) = link_endpoints(&app.doc, l, app.time)?;
        let (a, b) = (cam.to_screen(rect, a), cam.to_screen(rect, b));
        (fc_core::model::dist_to_segment(to_v2(screen), to_v2(a), to_v2(b)) < 6.0).then_some(l.id)
    })
}

/// Screen y-range and x-range of the drop line for inserting at `idx` in `wall_id` (world space).
fn insertion_line(doc: &Document, wall_id: Id, idx: usize) -> Option<(V2, V2)> {
    let wt = doc.item(wall_id)?.transform;
    let top = wt.pos.y - wt.size.y * 0.5;
    let (x0, x1) = (wt.pos.x - wt.size.x * 0.5 + wall::PAD, wt.pos.x + wt.size.x * 0.5 - wall::PAD);
    let kids: Vec<Transform> = wall::children(doc, wall_id).iter().filter_map(|id| doc.item(*id)).map(|i| i.transform).collect();
    let y = match kids.as_slice() {
        [] => top + wall::HEADER,
        [first, ..] if idx == 0 => first.pos.y - first.size.y * 0.5 - wall::GAP * 0.5,
        k => {
            let prev = k[(idx - 1).min(k.len() - 1)];
            prev.pos.y + prev.size.y * 0.5 + wall::GAP * 0.5
        }
    };
    Some((v2(x0, y), v2(x1, y)))
}

// ---------------------------------------------------------------- rendering helpers

fn radius(px: f32) -> CornerRadius {
    CornerRadius::same(px.round().clamp(0.0, 255.0) as u8)
}

fn radius_top(px: f32) -> CornerRadius {
    let r = px.round().clamp(0.0, 255.0) as u8;
    CornerRadius { nw: r, ne: r, sw: 0, se: 0 }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Font families for this frame. Uses a medium/semibold family if the theme registered one.
struct Fonts {
    strong: FontFamily,
}

impl Fonts {
    fn new(painter: &Painter) -> Self {
        // Families registered by theme.rs; falls back to the regular face.
        const CANDIDATES: [&str; 3] = ["Inter-SemiBold", "Inter-Medium", "semibold"];
        let families = painter.fonts(|f| f.families());
        let strong = families
            .into_iter()
            .find(|f| matches!(f, FontFamily::Name(n) if CANDIDATES.contains(&&**n)))
            .unwrap_or(FontFamily::Proportional);
        Fonts { strong }
    }

    fn regular(&self, size: f32) -> FontId {
        FontId::proportional(size)
    }

    fn strong(&self, size: f32) -> FontId {
        FontId::new(size, self.strong.clone())
    }
}

/// Screen-space geometry of one item: maps local points (from the box's top-left) through camera,
/// scale and rotation.
#[derive(Clone, Copy)]
struct Geo {
    center: Pos2,
    size: Vec2,
    s: f32,
    rot: f32,
    op: f32,
}

impl Geo {
    fn new(cam: &Camera, rect: Rect, tr: &Transform) -> Self {
        Geo { center: cam.to_screen(rect, tr.pos), size: vec(tr.size), s: cam.zoom * tr.scale, rot: tr.rotation, op: tr.opacity }
    }

    fn at(&self, l: Vec2) -> Pos2 {
        self.center + egui::emath::Rot2::from_angle(self.rot) * ((l - self.size * 0.5) * self.s)
    }

    /// Unrotated screen rect of a local sub-box; rotate it with `.with_angle(self.rot)`.
    fn sub(&self, min: Vec2, size: Vec2) -> Rect {
        Rect::from_center_size(self.at(min + size * 0.5), size * self.s)
    }

    fn full(&self) -> Rect {
        self.sub(Vec2::ZERO, self.size)
    }

    fn fill(&self, painter: &Painter, min: Vec2, size: Vec2, r: CornerRadius, fill: Color32) {
        painter.add(epaint::RectShape::filled(self.sub(min, size), r, fill.gamma_multiply(self.op)).with_angle(self.rot));
    }

    fn shows_text(&self, font: f32) -> bool {
        font * self.s >= 3.0
    }

    /// `font` is in world units; it is scaled with the zoom like everything else on the card.
    fn galley(&self, painter: &Painter, text: &str, mut font: FontId, col: Color32, max_w: f32) -> std::sync::Arc<egui::Galley> {
        font.size *= self.s;
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, col.gamma_multiply(self.op));
        job.wrap = egui::text::TextWrapping { max_width: (max_w * self.s).max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        painter.layout_job(job)
    }

    /// One line, vertically centred on local `y`, starting at `x` (or ending at `x` if `right`).
    #[allow(clippy::too_many_arguments)]
    fn line_mid(&self, painter: &Painter, text: &str, font: FontId, col: Color32, x: f32, y: f32, max_w: f32, right: bool) -> f32 {
        let g = self.galley(painter, text, font, col, max_w);
        let size = g.size() / self.s;
        let x = if right { x - size.x } else { x };
        painter.add(epaint::TextShape::new(self.at(vec2(x, y - size.y * 0.5)), g, col).with_angle(self.rot));
        size.x
    }

    fn icon(&self, painter: &Painter, icon: Icon, center: Vec2, size: f32, col: Color32) {
        if size * self.s >= 6.0 {
            icons::paint(painter, Rect::from_center_size(self.at(center), Vec2::splat(size * self.s)), icon, col.gamma_multiply(self.op));
        }
    }
}

/// Soft card shadow (v3: white cards, r10, shadow only, no border).
fn card_shadow(painter: &Painter, g: &Geo, r: f32) {
    let base = g.full();
    for (dy, blur, alpha) in [(1.0, 2.0, 18.0), (4.0, 14.0, 20.0)] {
        let shape = epaint::RectShape::filled(base.translate(vec2(0.0, dy * g.s)), radius(r * g.s), Color32::from_black_alpha((alpha * g.op) as u8))
            .with_blur_width(blur * g.s)
            .with_angle(g.rot);
        painter.add(shape);
    }
}

fn card(painter: &Painter, g: &Geo, fill: Color32) {
    card_shadow(painter, g, CARD_R);
    g.fill(painter, Vec2::ZERO, g.size, radius(CARD_R * g.s), fill);
}

/// UV sub-rect that covers a `area`-shaped box with an image of `natural` size (CSS `object-fit: cover`).
fn cover_uv(natural: Vec2, area: Vec2) -> Rect {
    if natural.x <= 0.0 || natural.y <= 0.0 || area.x <= 0.0 || area.y <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    }
    let (img, want) = (natural.x / natural.y, area.x / area.y);
    if img > want {
        let w = want / img;
        Rect::from_min_max(pos2(0.5 - w * 0.5, 0.0), pos2(0.5 + w * 0.5, 1.0))
    } else {
        let h = img / want;
        Rect::from_min_max(pos2(0.0, 0.5 - h * 0.5), pos2(1.0, 0.5 + h * 0.5))
    }
}

fn caption_height(caption: &str, card_h: f32) -> f32 {
    if caption.is_empty() { 0.0 } else { CAPTION_H.min(card_h * 0.5) }
}

// ---------------------------------------------------------------- rendering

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
        let Some((a, b)) = link_endpoints(&app.doc, l, app.time) else { continue };
        let (sa, sb) = (cam.to_screen(rect, a), cam.to_screen(rect, b));
        let selected = app.sel.link == Some(l.id);
        let col = if selected {
            ACCENT
        } else if story_cur.is_some() && story_cur == l.from.item_id() {
            theme::PUMPKIN
        } else {
            LINK
        };
        let width = if selected { 2.0 } else { 1.5 };
        painter.line_segment([sa, sb], Stroke::new(width, col));
        arrow_head(painter, sb, sb - sa, 10.0, col);
        let font = 12.0 * cam.zoom.min(1.5);
        if !l.label.is_empty() && font >= 6.0 {
            let mid = sa + (sb - sa) * 0.5;
            let galley = painter.layout_no_wrap(l.label.clone(), FontId::proportional(font), INK_2);
            let r = Rect::from_center_size(mid, galley.size() + vec2(font, font * 0.5));
            painter.rect_filled(r, r.height() * 0.5, Color32::WHITE);
            let border = if selected { ACCENT } else { HAIRLINE };
            painter.rect_stroke(r, r.height() * 0.5, Stroke::new(1.0, border), StrokeKind::Inside);
            painter.galley(r.center() - galley.size() * 0.5, galley, INK_2);
        }
    }
}

fn draw_items(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect, hovered: Option<Id>) {
    let cam = app.canvas.cam;
    let t = app.time;
    let story_cur = app.story.as_ref().map(|s| s.current);
    let story_start = (!app.doc.links.is_empty()).then(|| app.doc.story_start()).flatten();
    let editing = app.canvas.editing;
    let fonts = Fonts::new(painter);
    let ctx = painter.ctx().clone();
    // ponytail: egui has no OS "reduce motion" query; animation_time == 0 is the closest switch we have.
    let reduced_motion = ui.style().animation_time <= 0.0;
    let phase = if reduced_motion { 0.0 } else { ((ctx.input(|i| i.time) * std::f64::consts::TAU / 1.6).sin() as f32 + 1.0) * 0.5 };
    let skeleton = lerp_color(SKELETON, SKELETON_HI, phase);
    let mut any_loading = false;
    let mut auto_sizes = Vec::new();
    let mut media_fixes = Vec::new();
    let board = app.current;
    let (order, counts) = draw_order(&app.doc);

    for idx in order {
        let item = &app.doc.items[idx];
        let tr = app.doc.transform_at(item, t);
        let bb = tr.aabb();
        let screen_bb = Rect::from_min_max(cam.to_screen(rect, bb.min), cam.to_screen(rect, bb.max)).expand(40.0);
        if !screen_bb.intersects(rect) {
            continue;
        }
        let edit_field = editing.filter(|e| e.0 == item.id).map(|e| e.1);
        let g = Geo::new(&cam, rect, &tr);
        match &item.kind {
            ItemKind::Media { asset, media } => {
                let caption = &item.caption;
                let is_hovered = hovered == Some(item.id);
                let wants_play = *media == MediaKind::Video && (is_hovered || app.sel.items.contains(&item.id));
                // Decode near the size the card covers on screen (physical pixels).
                let display_px = g.size.max_elem() * g.s * ctx.pixels_per_point();
                let frame = app.media.frame_sized(&ctx, asset, *media, wants_play, is_hovered, display_px);
                let playing = wants_play && app.media.is_playing(asset);
                any_loading |= matches!(frame, MediaFrame::Loading);
                if !app.canvas.sized.contains(&(board, item.id)) {
                    let natural = match &frame {
                        MediaFrame::Ready { size, .. } => Some(*size),
                        _ => app.media.natural_size(asset, *media),
                    };
                    if let Some(n) = natural.filter(|n| n.x > 0.0 && n.y > 0.0) {
                        let size = item.transform.size;
                        let want = size.x * n.y / n.x + caption_height(caption, size.y);
                        if (want - size.y).abs() > 1.0 {
                            media_fixes.push((item.id, want));
                        }
                        app.canvas.sized.insert((board, item.id));
                    }
                }
                draw_media(painter, &g, &fonts, item, &frame, *media, caption, playing, skeleton);
            }
            ItemKind::Wall { title } => {
                let count = counts.get(&item.id).copied().unwrap_or(0);
                draw_wall(painter, &g, &fonts, item, title, count, edit_field);
            }
            ItemKind::BoardRef { board: child } => {
                let b = (*child != board).then(|| app.ws.board(*child)).flatten();
                draw_board_card(painter, &g, &fonts, item, b, edit_field);
            }
            _ => {
                if let Some(size) = draw_item(painter, rect, &cam, &g, item, &tr, edit_field) {
                    auto_sizes.push((item.id, size));
                }
            }
        }
        if Some(item.id) == story_cur {
            let shape = epaint::RectShape::stroke(g.full().expand(6.0), 10.0, Stroke::new(3.0, theme::PUMPKIN), StrokeKind::Outside)
                .with_angle(tr.rotation);
            painter.add(shape);
        }
        if Some(item.id) == story_start && cam.zoom > 0.3 {
            let p = cam.to_screen(rect, tr.corners()[0]) - vec2(0.0, 6.0);
            let galley = painter.layout_no_wrap("Start".into(), fonts.strong(11.0), START_FG);
            let r = Rect::from_min_size(p - vec2(0.0, galley.size().y + 4.0), galley.size() + vec2(12.0, 4.0));
            painter.rect_filled(r, r.height() * 0.5, START_BG);
            painter.galley(r.min + vec2(6.0, 2.0), galley, START_FG);
        }
    }

    if any_loading && !reduced_motion {
        ctx.request_repaint();
    }

    // Notes grow to fit their text; text labels hug theirs (Milanote/Figma behaviour).
    // Media cards take the file's aspect ratio once it is known (width stays).
    // The command re-stacks the wall when the item is in one.
    let fixes = media_fixes.into_iter().filter_map(|(id, h)| Some((id, v2(app.doc.item(id)?.transform.size.x, h))));
    let resizes: Vec<(Id, V2)> = auto_sizes.into_iter().chain(fixes).collect();
    for (id, size) in resizes {
        let cmd = command::ItemTransform { board, item: id, size: Some(size), time: t, ..Default::default() };
        let _ = app.dispatch(Command::ItemTransform(cmd));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_media(
    painter: &Painter,
    g: &Geo,
    fonts: &Fonts,
    item: &Item,
    frame: &MediaFrame,
    kind: MediaKind,
    caption: &str,
    playing: bool,
    skeleton: Color32,
) {
    let s = g.s;
    card(painter, g, color(item.style.fill, 1.0));
    let cap_h = caption_height(caption, g.size.y);
    let img = vec2(g.size.x, (g.size.y - cap_h).max(1.0));
    let r = if cap_h > 0.0 { radius_top(CARD_R * s) } else { radius(CARD_R * s) };
    match frame {
        MediaFrame::Ready { texture, size } => {
            let shape = epaint::RectShape::filled(g.sub(Vec2::ZERO, img), r, Color32::WHITE.gamma_multiply(g.op))
                .with_texture(*texture, cover_uv(*size, img))
                .with_angle(g.rot);
            painter.add(shape);
            if s >= 0.35 {
                match (kind, playing) {
                    (MediaKind::Gif, _) => badge(painter, g, fonts, Some("GIF")),
                    (MediaKind::Video, true) => badge(painter, g, fonts, None),
                    (MediaKind::Video, false) => {
                        // Idle video: a play disc in the middle (it plays on hover or selection).
                        let c = img * 0.5;
                        g.fill(painter, c - Vec2::splat(20.0), Vec2::splat(40.0), radius(20.0 * s), Color32::from_black_alpha(150));
                        g.icon(painter, Icon::Play, c, 20.0, Color32::WHITE);
                    }
                    (MediaKind::Image, _) => {}
                }
            }
        }
        MediaFrame::Loading => g.fill(painter, Vec2::ZERO, img, r, skeleton),
        MediaFrame::Failed(_) => {
            g.fill(painter, Vec2::ZERO, img, r, SKELETON);
            let icon = if kind == MediaKind::Video { Icon::FilmStrip } else { Icon::Image };
            let c = img * 0.5;
            let show_msg = img.y >= 64.0 && g.shows_text(CAPTION_FONT);
            g.icon(painter, icon, c - vec2(0.0, if show_msg { 10.0 } else { 0.0 }), 24.0, MUTED);
            if show_msg {
                let msg = match kind {
                    MediaKind::Video => "Can't play this video",
                    _ => "Can't load this image",
                };
                let g2 = g.galley(painter, msg, fonts.regular(CAPTION_FONT), MUTED, img.x - 16.0);
                let sz = g2.size() / s;
                painter.add(epaint::TextShape::new(g.at(vec2(c.x - sz.x * 0.5, c.y + 8.0)), g2, MUTED).with_angle(g.rot));
            }
        }
    }
    if cap_h > 0.0 && g.shows_text(CAPTION_FONT) {
        g.line_mid(painter, caption, fonts.regular(CAPTION_FONT), INK_2, 12.0, img.y + cap_h * 0.5, g.size.x - 24.0, false);
    }
}

/// Small dark pill in the image's top-left corner: "GIF" text or a play icon (video playing).
fn badge(painter: &Painter, g: &Geo, fonts: &Fonts, text: Option<&str>) {
    let (h, pad) = (20.0, 6.0);
    let bg = Color32::from_black_alpha(160);
    match text {
        Some(t) => {
            let galley = g.galley(painter, t, fonts.strong(11.0), Color32::WHITE, 80.0);
            let w = galley.size().x / g.s + pad * 2.0;
            g.fill(painter, vec2(8.0, 8.0), vec2(w, h), radius(h * 0.5 * g.s), bg);
            g.line_mid(painter, t, fonts.strong(11.0), Color32::WHITE, 8.0 + pad, 8.0 + h * 0.5, 80.0, false);
        }
        None => {
            g.fill(painter, vec2(8.0, 8.0), vec2(h + 4.0, h), radius(h * 0.5 * g.s), bg);
            g.icon(painter, Icon::Play, vec2(8.0 + (h + 4.0) * 0.5, 8.0 + h * 0.5), 12.0, Color32::WHITE);
        }
    }
}

fn draw_wall(painter: &Painter, g: &Geo, fonts: &Fonts, item: &Item, title: &str, count: usize, editing: Option<Field>) {
    let st = &item.style;
    // Hairline stays 1 px on screen at any zoom.
    let stroke = Stroke::new(st.stroke_width, color(st.stroke, g.op));
    painter.add(
        epaint::RectShape::new(g.full(), radius(WALL_R * g.s), color(st.fill, g.op), stroke, StrokeKind::Inside).with_angle(g.rot),
    );
    let mid = wall::HEADER * 0.5;
    g.fill(painter, vec2(12.0, mid - 8.0), vec2(3.0, 16.0), radius(1.5 * g.s), WALL_BAR);
    if !g.shows_text(14.0) {
        return;
    }
    let count_w = g.line_mid(painter, &count.to_string(), fonts.regular(12.0), MUTED, g.size.x - 12.0, mid, 60.0, true);
    if editing != Some(Field::Title) {
        let (text, col) = if title.is_empty() { ("Untitled", MUTED) } else { (title, color(st.text_color, 1.0)) };
        let max_w = g.size.x - WALL_TITLE_X - count_w - 20.0;
        g.line_mid(painter, text, fonts.strong(14.0), col, WALL_TITLE_X, mid, max_w, false);
    }
    if count == 0 {
        let body_mid = wall::HEADER + (g.size.y - wall::HEADER - wall::PAD) * 0.5;
        let galley = g.galley(painter, "Drop cards here", fonts.regular(12.0), MUTED, g.size.x - 24.0);
        let sz = galley.size() / g.s;
        painter.add(epaint::TextShape::new(g.at(vec2((g.size.x - sz.x) * 0.5, body_mid - sz.y * 0.5)), galley, MUTED).with_angle(g.rot));
    }
}

fn draw_board_card(painter: &Painter, g: &Geo, fonts: &Fonts, item: &Item, board: Option<&Board>, editing: Option<Field>) {
    let s = g.s;
    card(painter, g, color(item.style.fill, 1.0));
    let thumb_min = Vec2::splat(THUMB_INSET);
    let thumb = vec2(g.size.x - THUMB_INSET * 2.0, (g.size.y - THUMB_INSET - BOARD_ROW_H).max(1.0));
    g.fill(painter, thumb_min, thumb, radius(6.0 * s), BOARD_BG);

    // The child board's cards as tiny white rects, scaled to fit the thumbnail.
    if let Some(b) = board {
        let items: Vec<Aabb> = b.doc.items.iter().filter(|i| i.parent.is_none()).take(200).map(|i| i.transform.aabb()).collect();
        if let Some(first) = items.first() {
            let mut bounds = *first;
            for a in &items {
                bounds.min = bounds.min.min(a.min);
                bounds.max = bounds.max.max(a.max);
            }
            let inner = thumb - Vec2::splat(16.0);
            let span = vec(bounds.max - bounds.min).max(Vec2::splat(1.0));
            let k = (inner.x / span.x).min(inner.y / span.y);
            let offset = thumb_min + Vec2::splat(8.0) + (inner - span * k) * 0.5;
            for a in &items {
                let min = offset + vec(a.min - bounds.min) * k;
                let size = (vec(a.max - a.min) * k).max(Vec2::splat(1.0));
                g.fill(painter, min, size, radius(2.0 * s), Color32::WHITE);
            }
        }
    }

    let row_mid = g.size.y - BOARD_ROW_H * 0.5;
    let icon = match board.map(|b| b.kind) {
        Some(BoardKind::Folder) => Icon::FolderSimple,
        _ => Icon::SquaresFour,
    };
    g.icon(painter, icon, vec2(12.0 + 8.0, row_mid), 16.0, MUTED);
    if !g.shows_text(13.0) {
        return;
    }
    let cards = board.map_or(0, |b| b.doc.items.iter().filter(|i| !is_wall_item(i)).count());
    let count = if cards == 1 { "1 card".to_owned() } else { format!("{cards} cards") };
    let count_w = g.line_mid(painter, &count, fonts.regular(12.0), MUTED, g.size.x - 12.0, row_mid, 80.0, true);
    if editing != Some(Field::Title) {
        let name = board.map_or(item.name.as_str(), |b| b.name.as_str());
        let max_w = g.size.x - 34.0 - count_w - 20.0;
        g.line_mid(painter, name, fonts.strong(13.0), color(item.style.text_color, 1.0), 34.0, row_mid, max_w, false);
    }
}

/// Draws notes, scenes, text and shapes. Returns an auto-fit size for text-driven items when it differs.
fn draw_item(
    painter: &Painter,
    rect: Rect,
    cam: &Camera,
    g: &Geo,
    item: &Item,
    tr: &Transform,
    editing: Option<Field>,
) -> Option<V2> {
    let s = g.s;
    let screen_rect = g.full();
    let op = tr.opacity;
    let st = &item.style;
    let fill = color(st.fill, op);
    let stroke = Stroke::new(st.stroke_width * s, color(st.stroke, op));
    let text_col = color(st.text_color, op);
    let rot = tr.rotation;

    let text_shape = |text: &str, font: f32, wrap: f32, local: Vec2, col: Color32| {
        let galley = painter.layout(text.to_owned(), FontId::proportional(font * s), col, wrap * s);
        let size = galley.size() / s;
        (epaint::TextShape::new(g.at(local), galley, col).with_angle(rot), size)
    };

    match &item.kind {
        ItemKind::Note { text } => {
            card_shadow(painter, g, CARD_R);
            painter.add(epaint::RectShape::new(screen_rect, radius(CARD_R * s), fill, stroke, StrokeKind::Inside).with_angle(rot));
            let wrap = tr.size.x - NOTE_PAD * 2.0;
            let (shown, col) = if text.is_empty() && editing.is_none() { ("Empty note", MUTED) } else { (text.as_str(), text_col) };
            let (shape, size) = text_shape(shown, NOTE_FONT, wrap, vec2(NOTE_PAD, NOTE_PAD), col);
            if editing.is_none() && s * NOTE_FONT > 2.0 {
                painter.add(shape);
            }
            // Snap to the 4 px grid so tiny zoom-dependent text metrics don't jitter the wall layout.
            let h = (((size.y + NOTE_PAD * 2.0) / 4.0).ceil() * 4.0).max(48.0);
            return ((h - tr.size.y).abs() > 0.5).then_some(v2(tr.size.x, h));
        }
        ItemKind::Scene { title, body } => {
            painter.add(epaint::RectShape::new(screen_rect, 10.0 * s, fill, stroke, StrokeKind::Inside).with_angle(rot));
            let header = Rect::from_min_size(screen_rect.min, vec2(screen_rect.width(), SCENE_HEADER * s));
            let header_fill = color(st.stroke, op * 0.35);
            painter.add(epaint::RectShape::filled(header, radius_top(10.0 * s), header_fill).with_angle_and_pivot(rot, g.center));
            if s * NOTE_FONT > 2.0 {
                if editing != Some(Field::Title) {
                    let (shape, _) = text_shape(title, 17.0, tr.size.x - 24.0, vec2(12.0, 8.0), text_col);
                    painter.add(shape);
                }
                if editing != Some(Field::Main) {
                    let (shape, _) = text_shape(body, 14.0, tr.size.x - 24.0, vec2(12.0, SCENE_HEADER + 10.0), text_col);
                    painter.add(shape);
                }
            }
        }
        ItemKind::Text { text, font_size } => {
            let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(font_size * s), text_col);
            let size = galley.size() / s;
            if editing.is_none() && font_size * s > 1.5 {
                painter.add(epaint::TextShape::new(g.at(Vec2::ZERO), galley, text_col).with_angle(rot));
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
        // Drawn by draw_media / draw_wall / draw_board_card.
        ItemKind::Media { .. } | ItemKind::Wall { .. } | ItemKind::BoardRef { .. } => {}
        // ponytail: a placeholder card with the kind's name until phase 2 draws each new kind.
        ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Todo(_)
        | ItemKind::Table(_)
        | ItemKind::Kanban(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::Audio(_) => {
            card_shadow(painter, g, CARD_R);
            painter.add(epaint::RectShape::new(screen_rect, radius(CARD_R * s), fill, stroke, StrokeKind::Inside).with_angle(rot));
            if s * NOTE_FONT > 2.0 {
                let (shape, _) = text_shape(item.kind.label(), NOTE_FONT, tr.size.x - NOTE_PAD * 2.0, vec2(NOTE_PAD, NOTE_PAD), MUTED);
                painter.add(shape);
            }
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
        let r = match item.kind {
            ItemKind::Wall { .. } => WALL_R,
            ItemKind::Note { .. } | ItemKind::Media { .. } | ItemKind::BoardRef { .. } | ItemKind::Scene { .. } => CARD_R,
            _ => 0.0,
        };
        let g = Geo::new(&cam, rect, &tr);
        let shape = epaint::RectShape::stroke(g.full(), radius(r * g.s), Stroke::new(1.5, ACCENT), StrokeKind::Outside).with_angle(tr.rotation);
        painter.add(shape);
        if app.doc.timeline.is_animated(*id) {
            // Animated marker: a small amber diamond at the top-right corner.
            let p = cam.to_screen(rect, tr.corners()[1]) + vec2(8.0, -8.0);
            let d = 4.0;
            let pts = vec![p - vec2(0.0, d), p + vec2(d, 0.0), p + vec2(0.0, d), p - vec2(d, 0.0)];
            painter.add(Shape::convex_polygon(pts, theme::PUMPKIN, Stroke::NONE));
        }
    }
    if let (Some(id), Tool::Select, None) = (app.sel.single(), app.tool, app.canvas.editing)
        && let Some(item) = app.doc.item(id)
    {
        let tr = app.doc.transform_at(item, t);
        let h = handles(&tr, &cam, rect);
        if rotatable(item) {
            painter.line_segment([h.rotate_base, h.rotate], Stroke::new(1.0, ACCENT));
            painter.circle(h.rotate, HANDLE_R, Color32::WHITE, Stroke::new(1.5, ACCENT));
        }
        if resizable(item) {
            for c in h.corners {
                let r = Rect::from_center_size(c, Vec2::splat(HANDLE_R * 1.6));
                painter.rect(r, 2.0, Color32::WHITE, Stroke::new(1.5, ACCENT), StrokeKind::Middle);
            }
        }
        // Connect port: blue disc with a white plus.
        painter.circle(h.port, HANDLE_R + 1.0, ACCENT, Stroke::new(1.5, Color32::WHITE));
        let pl = 3.5;
        painter.line_segment([h.port - vec2(pl, 0.0), h.port + vec2(pl, 0.0)], Stroke::new(1.5, Color32::WHITE));
        painter.line_segment([h.port - vec2(0.0, pl), h.port + vec2(0.0, pl)], Stroke::new(1.5, Color32::WHITE));
    }

    // In-progress drags.
    if let Some(hp) = hover {
        let w = cam.to_world(rect, hp);
        match &app.canvas.drag {
            Drag::Marquee { start, .. } => {
                let r = Rect::from_two_pos(cam.to_screen(rect, *start), hp);
                painter.rect(r, 0.0, ACCENT.gamma_multiply(0.08), Stroke::new(1.0, ACCENT), StrokeKind::Inside);
            }
            Drag::Connect { from } => {
                if let Some(item) = app.doc.item(*from) {
                    let tr = app.doc.transform_at(item, t);
                    let a = cam.to_screen(rect, box_exit(&tr, w));
                    let pts = [a, hp];
                    painter.extend(Shape::dashed_line(&pts, Stroke::new(1.5, ACCENT), 8.0, 5.0));
                    arrow_head(painter, hp, hp - a, 10.0, ACCENT);
                }
            }
            Drag::Move { drop: Some((wall_id, idx)), .. } => {
                // Drop target: outline the wall and show where the card will land.
                if let Some(wi) = app.doc.item(*wall_id) {
                    let g = Geo::new(&cam, rect, &wi.transform);
                    painter.rect_stroke(g.full(), radius(WALL_R * g.s), Stroke::new(1.5, ACCENT), StrokeKind::Inside);
                }
                if let Some((a, b)) = insertion_line(&app.doc, *wall_id, *idx) {
                    let (a, b) = (cam.to_screen(rect, a), cam.to_screen(rect, b));
                    painter.line_segment([a, b], Stroke::new(2.0, ACCENT));
                    painter.circle(a, 3.5, Color32::WHITE, Stroke::new(2.0, ACCENT));
                    painter.circle(b, 3.5, Color32::WHITE, Stroke::new(2.0, ACCENT));
                }
            }
            _ => {}
        }
    }

    // Pen path preview.
    if !app.canvas.pen.is_empty() {
        let pen = &app.canvas.pen;
        let pts: Vec<Pos2> = Item::path_outline(pen, false).into_iter().map(|p| cam.to_screen(rect, p)).collect();
        painter.add(Shape::line(pts, Stroke::new(2.0, ACCENT)));
        if let (Some(last), Some(hp), Drag::None) = (pen.last(), hover, &app.canvas.drag) {
            painter.extend(Shape::dashed_line(&[cam.to_screen(rect, last.p), hp], Stroke::new(1.0, ACCENT), 6.0, 4.0));
        }
        for (i, p) in pen.iter().enumerate() {
            let sp = cam.to_screen(rect, p.p);
            if p.handle != V2::ZERO {
                let (h1, h2) = (cam.to_screen(rect, p.p + p.handle), cam.to_screen(rect, p.p - p.handle));
                painter.line_segment([h1, h2], Stroke::new(1.0, ACCENT));
                painter.circle_filled(h1, 3.0, ACCENT);
                painter.circle_filled(h2, 3.0, ACCENT);
            }
            let closing = i == 0 && pen.len() >= 2 && hover.is_some_and(|h| h.distance(sp) < 10.0);
            let r = if closing { 7.0 } else { 4.0 };
            painter.rect(Rect::from_center_size(sp, Vec2::splat(r * 2.0)), 1.0, Color32::WHITE, Stroke::new(1.5, ACCENT), StrokeKind::Middle);
        }
    }
}

/// The item field the inline editor writes to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditTarget {
    Text,
    Title,
    Body,
    /// A board card's name: the board is renamed when editing ends (not per keystroke).
    BoardName,
}

/// Inline text editing. The editor works on `CanvasState::edit_buf`; changes reach the model as
/// `ItemUpdate` commands (per keystroke for content, on commit for board names).
fn inline_editor(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect) {
    let Some((id, field)) = app.canvas.editing else {
        app.canvas.edit_loaded = None;
        return;
    };
    let cam = app.canvas.cam;
    let Some(item) = app.doc.item(id) else {
        stop_editing(app);
        return;
    };
    let tr = app.doc.transform_at(item, app.time);
    let s = cam.zoom * tr.scale;
    let tl = cam.to_screen(rect, tr.pos) - vec(tr.size) * s * 0.5;
    let text_col = color(item.style.text_color, 1.0);
    let fonts = Fonts::new(ui.painter());

    let mut strong = false;
    let (current, target, area, font, multiline) = match (&item.kind, field) {
        (ItemKind::Note { text }, _) => {
            let r = Rect::from_min_size(tl + Vec2::splat(NOTE_PAD * s), vec2((tr.size.x - NOTE_PAD * 2.0) * s, (tr.size.y - NOTE_PAD * 2.0) * s));
            (text, EditTarget::Text, r, NOTE_FONT, true)
        }
        (ItemKind::Scene { title, .. }, Field::Title) => {
            (title, EditTarget::Title, Rect::from_min_size(tl + vec2(12.0, 8.0) * s, vec2(tr.size.x - 24.0, 22.0) * s), 17.0, false)
        }
        (ItemKind::Scene { body, .. }, Field::Main) => {
            let top = SCENE_HEADER + 10.0;
            let r = Rect::from_min_size(tl + vec2(12.0, top) * s, vec2(tr.size.x - 24.0, tr.size.y - top - 8.0) * s);
            (body, EditTarget::Body, r, 14.0, true)
        }
        (ItemKind::Text { text, font_size }, _) => {
            let f = *font_size;
            (text, EditTarget::Text, Rect::from_min_size(tl, vec2(tr.size.x + 80.0, tr.size.y + f) * s), f, true)
        }
        (ItemKind::Wall { title }, _) => {
            let top = (wall::HEADER - 20.0) * 0.5;
            let r = Rect::from_min_size(tl + vec2(WALL_TITLE_X, top) * s, vec2(tr.size.x - WALL_TITLE_X - 40.0, 20.0) * s);
            strong = true;
            (title, EditTarget::Title, r, 14.0, false)
        }
        (ItemKind::BoardRef { .. }, _) => {
            strong = true;
            let top = tr.size.y - BOARD_ROW_H * 0.5 - 10.0;
            let r = Rect::from_min_size(tl + vec2(34.0, top) * s, vec2(tr.size.x - 34.0 - 64.0, 20.0) * s);
            (&item.name, EditTarget::BoardName, r, 13.0, false)
        }
        _ => {
            stop_editing(app);
            return;
        }
    };
    let current = current.clone();
    if app.canvas.edit_loaded != Some((id, field)) {
        app.canvas.edit_buf = current.clone();
        app.canvas.edit_loaded = Some((id, field));
        app.canvas.edit_cancel = false;
    }

    let mut buf = std::mem::take(&mut app.canvas.edit_buf);
    let edit = if multiline { egui::TextEdit::multiline(&mut buf) } else { egui::TextEdit::singleline(&mut buf) };
    let edit = edit
        .id_salt(("inline_edit", id))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(if strong { fonts.strong(font * s) } else { fonts.regular(font * s) })
        .text_color(text_col)
        .desired_width(area.width());
    let resp = ui.put(area, edit);
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.canvas.edit_cancel = true;
    }
    if resp.changed() && buf != current {
        let mut cmd = command::ItemUpdate { board: app.current, item: id, ..Default::default() };
        match target {
            EditTarget::Text => cmd.text = Some(buf.clone()),
            EditTarget::Title => cmd.title = Some(buf.clone()),
            EditTarget::Body => cmd.body = Some(buf.clone()),
            EditTarget::BoardName => {}
        }
        if target != EditTarget::BoardName {
            let _ = app.dispatch(Command::ItemUpdate(cmd));
        }
    }
    app.canvas.edit_buf = buf;

    if app.canvas.focus_edit {
        resp.request_focus();
        app.canvas.focus_edit = false;
    } else if !resp.has_focus() {
        let cancel = app.canvas.edit_cancel;
        let name = std::mem::take(&mut app.canvas.edit_buf);
        stop_editing(app);
        // Board names live in the workspace: rename the board on commit (Enter / click away), not on Escape.
        // The command trims the name and falls back to "Untitled".
        if target == EditTarget::BoardName && !cancel && name.trim() != current {
            let cmd = command::ItemUpdate { board: app.current, item: id, name: Some(name), ..Default::default() };
            let _ = app.dispatch(Command::ItemUpdate(cmd));
        }
    }
}

fn stop_editing(app: &mut FrankApp) {
    app.canvas.editing = None;
    app.canvas.edit_loaded = None;
    app.canvas.edit_cancel = false;
}

fn empty_hint(app: &FrankApp, painter: &Painter, rect: Rect) {
    if app.doc.items.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Drop images, GIFs or videos here, or double-click for a note",
            FontId::proportional(14.0),
            MUTED,
        );
    }
}

#[cfg(test)]
mod tests {
    //! Headless canvas: drives `show` with synthetic pointer events and checks that the model
    //! changed through commands as a user would expect.
    use super::*;

    struct Harness {
        ctx: egui::Context,
        app: FrankApp,
        t: f64,
        _dir: std::path::PathBuf,
    }

    impl Harness {
        /// An app on a fresh, empty project board.
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("fc-canvas-test-{}-{name}", std::process::id()));
            let mut app = FrankApp::new(Some(dir.clone()));
            let out = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
            app.open_board(out.boards[0]);
            let mut h = Harness { ctx: egui::Context::default(), app, t: 0.0, _dir: dir };
            for _ in 0..12 {
                h.frame(vec![]); // let the startup fit settle
            }
            h
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.t += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                time: Some(self.t),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| show(app, ui));
            out.textures_delta.clear(); // no renderer in tests
        }

        fn screen(&self, w: V2) -> Pos2 {
            self.app.canvas.cam.to_screen(self.app.canvas.rect, w)
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            let ev = egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            self.frame(vec![egui::Event::PointerMoved(pos), ev]);
        }

        fn click(&mut self, w: V2) {
            let p = self.screen(w);
            self.frame(vec![egui::Event::PointerMoved(p)]);
            self.button(p, true);
            self.button(p, false);
            self.frame(vec![]);
        }

        fn drag(&mut self, from: V2, to: V2) {
            let (a, b) = (self.screen(from), self.screen(to));
            self.frame(vec![egui::Event::PointerMoved(a)]);
            self.button(a, true);
            for k in 1..=10 {
                self.frame(vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / 10.0))]);
            }
            self.button(b, false);
            self.frame(vec![]);
        }

        fn create(&mut self, kind: ItemKind, pos: V2, size: V2) -> Id {
            let cmd = command::ItemCreate { board: self.app.current, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
            self.app.dispatch(Command::ItemCreate(cmd)).unwrap().items[0]
        }
    }

    #[test]
    fn note_tool_click_creates_a_note_and_typing_edits_it() {
        let mut h = Harness::new("note");
        h.app.set_tool(Tool::Note);
        h.click(v2(100.0, 50.0));
        assert_eq!(h.app.doc.items.len(), 1);
        let note = &h.app.doc.items[0];
        assert!(matches!(note.kind, ItemKind::Note { .. }));
        assert!((note.transform.pos - v2(100.0, 50.0)).length() < 1.0, "{:?}", note.transform.pos);
        assert_eq!(h.app.tool, Tool::Select);
        assert_eq!(h.app.canvas.editing.map(|e| e.0), Some(note.id));
        let id = note.id;

        h.frame(vec![egui::Event::Text("Boo".into())]);
        h.frame(vec![]);
        let text = match &h.app.doc.item(id).unwrap().kind {
            ItemKind::Note { text } => text.clone(),
            _ => unreachable!(),
        };
        assert_eq!(text, "Boo");
    }

    fn key(h: &mut Harness, key: egui::Key) {
        let ev = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        h.frame(vec![ev(true)]);
        h.frame(vec![ev(false)]);
        h.frame(vec![]);
    }

    /// Board tool click → name editor; returns the new board's id after typing `name` and pressing `end`.
    fn new_board_named(h: &mut Harness, name: &str, end: egui::Key) -> BoardId {
        h.t += 1.0; // not a double-click with the previous click
        h.app.set_tool(Tool::Board);
        h.click(v2(0.0, 0.0));
        let card = h.app.sel.single().unwrap();
        let ItemKind::BoardRef { board } = h.app.doc.item(card).unwrap().kind else { panic!("not a board card") };
        assert!(h.app.canvas.editing == Some((card, Field::Title)));
        // Select the whole name and replace it.
        let all = egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        h.frame(vec![all, egui::Event::Text(name.into())]);
        assert_eq!(h.app.ws.board(board).unwrap().name, "New board", "renamed only on commit");
        key(h, end);
        assert!(h.app.canvas.editing.is_none());
        board
    }

    #[test]
    fn board_card_rename_commits_on_enter_and_cancels_on_escape() {
        let mut h = Harness::new("rename");
        let b = new_board_named(&mut h, "Crypt", egui::Key::Enter);
        assert_eq!(h.app.ws.board(b).unwrap().name, "Crypt");
        let b = new_board_named(&mut h, "Nope", egui::Key::Escape);
        assert_eq!(h.app.ws.board(b).unwrap().name, "New board");
    }

    #[test]
    fn dragging_a_card_moves_it() {
        let mut h = Harness::new("move");
        let id = h.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(120.0, 120.0));
        h.frame(vec![]);
        h.drag(v2(0.0, 0.0), v2(150.0, 40.0));
        let pos = h.app.doc.item(id).unwrap().transform.pos;
        assert!((pos - v2(150.0, 40.0)).length() < 1.0, "{pos:?}");
        assert_eq!(h.app.sel.items, vec![id]);
    }

    #[test]
    fn dropping_a_card_on_a_wall_stacks_it_and_dragging_out_detaches_it() {
        let mut h = Harness::new("wall");
        let wall_id = h.create(ItemKind::Wall { title: "Mood".into() }, v2(0.0, 0.0), v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT));
        let note = h.create(ItemKind::Note { text: "a".into() }, v2(600.0, 0.0), v2(220.0, 120.0));
        h.frame(vec![]);
        h.drag(v2(600.0, 0.0), v2(0.0, 10.0));
        assert_eq!(h.app.doc.item(note).unwrap().parent, Some(wall_id));
        let p = h.app.doc.item(note).unwrap().transform.pos;
        h.drag(p, p + v2(700.0, 0.0));
        assert_eq!(h.app.doc.item(note).unwrap().parent, None);
    }

    /// Drags the bottom-right resize handle of `id` by `d` (world units).
    fn resize(h: &mut Harness, id: Id, d: V2) {
        h.app.sel.set(id);
        h.frame(vec![]);
        let corner = h.app.doc.item(id).unwrap().transform.corners()[2];
        h.t += 1.0;
        h.drag(corner, corner + d);
    }

    #[test]
    fn resizing_scales_path_points_and_text_font_from_the_drag_start() {
        let mut h = Harness::new("resize");
        let pts = vec![PathPoint { p: v2(0.0, 0.0), handle: V2::ZERO }, PathPoint { p: v2(100.0, 100.0), handle: V2::ZERO }];
        let out = h.app.dispatch(Command::PathCreate(command::PathCreate { board: h.app.current, points: pts, closed: false, name: None }));
        let path = out.unwrap().items[0];
        resize(&mut h, path, v2(100.0, 100.0));
        let it = h.app.doc.item(path).unwrap();
        assert!((it.transform.size - v2(200.0, 200.0)).length() < 1.0, "{:?}", it.transform.size);
        let ItemKind::Path { points, .. } = &it.kind else { unreachable!() };
        assert!((points[1].p - v2(100.0, 100.0)).length() < 1.0, "{:?}", points[1].p);

        let text = h.create(ItemKind::Text { text: "Boo".into(), font_size: 24.0 }, v2(400.0, 0.0), v2(60.0, 30.0));
        h.frame(vec![]); // auto-fit to the text
        let size0 = h.app.doc.item(text).unwrap().transform.size;
        resize(&mut h, text, size0); // aspect is locked: double both sides
        let ItemKind::Text { font_size, .. } = h.app.doc.item(text).unwrap().kind else { unreachable!() };
        assert!((font_size - 48.0).abs() < 1.5, "{font_size}");
    }

    #[test]
    fn rect_tool_drag_creates_a_rect_of_that_size() {
        let mut h = Harness::new("rect");
        h.app.set_tool(Tool::Rect);
        h.drag(v2(0.0, 0.0), v2(200.0, 100.0));
        assert_eq!(h.app.doc.items.len(), 1);
        let tr = h.app.doc.items[0].transform;
        assert!((tr.size - v2(200.0, 100.0)).length() < 2.0, "{:?}", tr.size);
        assert!((tr.pos - v2(100.0, 50.0)).length() < 2.0, "{:?}", tr.pos);
        assert_eq!(h.app.tool, Tool::Select);
    }
}
