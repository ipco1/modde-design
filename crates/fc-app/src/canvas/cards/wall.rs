//! Wall card (Milanote column; the pen's `Container/Column`): a titled column with its card count. Cards whose
//! `parent` is the wall stack inside it; their layout is `fc_core::wall::layout`, run by the commands. An empty wall
//! shows a dashed "Drag cards here" slot (`overlays.rs` fills it while cards are dragged over it).

use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{self, Anchor, Geo, Line, WALL_RADIUS, radius};
use crate::theme;
use eframe::egui::{self, Color32, Painter, Rect, Shape, Stroke, StrokeKind, Vec2, epaint, vec2};
use fc_core::{BoardId, Command, Item, ItemKind, Rgba, V2, command, wall};

/// Where the title starts (world units from the wall's left edge).
pub const WALL_TITLE_X: f32 = 12.0;
/// A wall is never resized narrower than this (world units).
pub const MIN_WALL_WIDTH: f32 = 120.0;
const TITLE_FONT: f32 = 14.0;
const COUNT_FONT: f32 = 12.0;
const HINT_FONT: f32 = 12.0;
/// Inset of the card count from the right edge, and its widest size (world units).
const COUNT_INSET: f32 = 12.0;
const COUNT_MAX_WIDTH: f32 = 60.0;
/// Room kept between the title and the count (world units).
const TITLE_GAP: f32 = 8.0;
/// Height of the empty wall's drop slot (world units).
pub const DROP_SLOT_HEIGHT: f32 = 32.0;
/// Dash and gap of the drop slot's outline (screen points).
const DASH: f32 = 4.0;
const DASH_GAP: f32 = 3.0;
/// The fill and edge a new wall gets (`ItemKind::default_style`): they mean "the theme's column colours".
const DEFAULT_FILL: Rgba = Rgba::rgb(247, 247, 248);
const DEFAULT_STROKE: Rgba = Rgba::rgb(228, 228, 231);

pub fn is_wall_item(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Wall { .. })
}

pub struct WallCard;

impl Card for WallCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Wall { title } = &view.item.kind else { return None };
        let count = paint.wall_counts.get(&view.item.id).copied().unwrap_or(0);
        let geo = view.geo;
        let painter = paint.painter;
        let colors = WallColors::of(view.item);
        // Hairline stays 1 px on screen at any zoom.
        let stroke = Stroke::new(view.item.style.stroke_width.min(1.0), colors.edge.gamma_multiply(geo.opacity));
        let corners = radius(WALL_RADIUS * geo.scale);
        let shape = epaint::RectShape::new(
            geo.full(),
            corners,
            colors.body.gamma_multiply(geo.opacity),
            stroke,
            StrokeKind::Inside,
        );
        painter.add(shape.with_angle(geo.rotation));
        if count == 0 {
            paint_drop_slot(painter, geo, None);
        }
        if !geo.shows_text(TITLE_FONT) {
            return None;
        }
        let mid = wall::HEADER * 0.5;
        let count_text = count.to_string();
        let count_line = Line { text: &count_text, font: paint.fonts.regular(COUNT_FONT), color: colors.meta };
        let count_at = vec2(geo.size.x - COUNT_INSET, mid);
        let count_width = geo.line_mid(painter, count_line, count_at, COUNT_MAX_WIDTH, Anchor::End);
        if view.editing != Some(Field::Title) {
            let (text, text_color) = if title.is_empty() {
                ("Untitled", colors.meta)
            } else {
                (title.as_str(), colors.title)
            };
            let max_width = geo.size.x - WALL_TITLE_X - COUNT_INSET - count_width - TITLE_GAP;
            let line = Line { text, font: paint.fonts.strong(TITLE_FONT), color: text_color };
            geo.line_mid(painter, line, vec2(WALL_TITLE_X, mid), max_width, Anchor::Start);
        }
        if count == 0 && geo.shows_text(HINT_FONT) {
            paint_slot_hint(paint, geo, "Drag cards here", colors.meta);
        }
        None
    }

    fn outline_radius(&self) -> f32 {
        WALL_RADIUS
    }

    fn double_click(&self, _item: &Item, local: V2, _size: V2) -> DoubleClick {
        // Double-click inside a wall adds a note to it (Milanote column behaviour).
        if local.y < wall::HEADER { DoubleClick::Edit(Field::Title) } else { DoubleClick::AddNote }
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::Wall { title } = &item.kind else { return None };
        let top = (wall::HEADER - 20.0) * 0.5;
        Some(EditorSpec {
            text: title.clone(),
            target: EditTarget::Title,
            min: vec2(WALL_TITLE_X, top),
            size: vec2(size.x - WALL_TITLE_X - 40.0, 20.0),
            font_size: TITLE_FONT,
            is_multiline: false,
            is_strong: true,
        })
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Wall { title } = &item.kind else { return };
        let mut title = title.clone();
        if ui.text_edit_singleline(&mut title).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { title: Some(title), ..update(board, item.id) }));
        }
    }
}

/// A wall's colours in the active theme. The default wall takes the theme's column colours; a wall the user
/// coloured keeps its colour (its dark variant in dark mode) with text that reads on it.
struct WallColors {
    body: Color32,
    edge: Color32,
    title: Color32,
    meta: Color32,
}

impl WallColors {
    fn of(item: &Item) -> Self {
        let style = &item.style;
        if style.fill == DEFAULT_FILL {
            let edge = if style.stroke == DEFAULT_STROKE {
                theme::border()
            } else {
                theme::color(paint::surface(style.stroke), 1.0)
            };
            let title = theme::color(paint::ink(style.text_color, rgba(theme::bg_wall())), 1.0);
            return WallColors { body: theme::bg_wall(), edge, title, meta: theme::text_secondary() };
        }
        let body = paint::surface(style.fill);
        let edge = if style.stroke == DEFAULT_STROKE {
            theme::border()
        } else {
            theme::color(paint::surface(style.stroke), 1.0)
        };
        WallColors {
            body: theme::color(body, 1.0),
            edge,
            title: theme::color(paint::ink(style.text_color, body), 1.0),
            meta: paint::ink_secondary(body),
        }
    }
}

fn rgba(color: Color32) -> Rgba {
    Rgba::rgb(color.r(), color.g(), color.b())
}

/// A line of text centred in the empty wall's drop slot.
pub fn paint_slot_hint(paint: &CardPaint<'_>, geo: &Geo, text: &str, color: Color32) {
    slot_hint(paint.painter, geo, text, color);
}

fn slot_hint(painter: &Painter, geo: &Geo, text: &str, color: Color32) {
    let slot = drop_slot(geo.size);
    let galley = geo.galley(painter, text, theme::regular(HINT_FONT), color, slot.width());
    let size = galley.size() / geo.scale;
    let min = slot.center().to_vec2() - size * 0.5;
    painter.add(epaint::TextShape::new(geo.at(min), galley, color).with_angle(geo.rotation));
}

/// The empty wall's slot as a drop target while cards are dragged over it: the accent tint and `text`.
pub fn paint_drop_target(painter: &Painter, geo: &Geo, text: &str) {
    // Opaque, so the "Drag cards here" hint under it is covered.
    paint_drop_slot(painter, geo, Some(paint::flatten(theme::accent_subtle(), theme::bg_wall())));
    if geo.shows_text(HINT_FONT) {
        slot_hint(painter, geo, text, theme::accent_text());
    }
}

/// The empty wall's drop slot, in world units from the wall's top-left corner.
pub fn drop_slot(size: Vec2) -> Rect {
    let min = vec2(wall::PAD, wall::HEADER);
    let width = (size.x - wall::PAD * 2.0).max(1.0);
    Rect::from_min_size(min.to_pos2(), vec2(width, DROP_SLOT_HEIGHT))
}

/// Paints the dashed drop slot of an empty wall. `fill` is the drop-target tint while cards hover over it.
pub fn paint_drop_slot(painter: &Painter, geo: &Geo, fill: Option<Color32>) {
    let slot = drop_slot(geo.size);
    let edge = if fill.is_some() { theme::accent() } else { theme::border_strong() };
    if let Some(fill) = fill {
        let corners = radius(f32::from(theme::RADIUS_MD) * geo.scale);
        geo.fill(painter, slot.min.to_vec2(), slot.size(), corners, fill);
    }
    let stroke = Stroke::new(1.0, edge.gamma_multiply(geo.opacity));
    // ponytail: square dashed corners; egui has no dashed rounded rect, and at 32 units tall it reads the same.
    let outline = [slot.left_top(), slot.right_top(), slot.right_bottom(), slot.left_bottom(), slot.left_top()]
        .map(|corner| geo.at(corner.to_vec2()));
    painter.extend(Shape::dashed_line(&outline, stroke, DASH, DASH_GAP));
}
