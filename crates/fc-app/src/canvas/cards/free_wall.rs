//! Free wall (DR7.1) and zone frame (DR7.6) cards: titled areas at the back of a Draft board.
//!
//! A free wall is a rounded area with a header (title, highlight, a collapse chevron). What sits inside it moves
//! with it; that rule and the collapse are `fc_core::kinds::free_wall`. A zone is a tinted box with its title in the
//! top-left corner and its slide number; it groups nothing (`fc_core::kinds::zone`).

use super::{AddEntry, Card, CardPaint, CardView, DoubleClick, update};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{self, Anchor, Line, WALL_RADIUS, radius};
use crate::icons::Icon;
use crate::theme;
use eframe::egui::{self, Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind, epaint, vec2};
use fc_core::kinds::free_wall::{self, FreeWallCollapse, FreeWallCommand, FreeWallCreate, HeaderStyle};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command};
use crate::i18n::tr;
use crate::widgets::TooltipExt;

/// Where the title starts after the header bar, and where it starts without one (world units).
const TITLE_X: f32 = 28.0;
const TITLE_X_PLAIN: f32 = 16.0;
const TITLE_FONT: f32 = 16.0;
/// The header bar: width, height and left inset (world units).
const BAR_WIDTH: f32 = 4.0;
const BAR_HEIGHT: f32 = 20.0;
const BAR_X: f32 = 16.0;
/// The collapse chevron: size and inset from the right edge (world units).
const CHEVRON_SIZE: f32 = 16.0;
const CHEVRON_INSET: f32 = 24.0;
/// The chevron stops taking clicks below this size on screen (screen points).
const MIN_CONTROL_PX: f32 = 10.0;
/// A zone's title row and font (world units).
const ZONE_TITLE_FONT: f32 = 14.0;
const ZONE_TITLE_ROW: f32 = 32.0;
const ZONE_TITLE_X: f32 = 12.0;

/// Canvas menu entries: an empty free wall and a zone at the clicked point.
pub const ADD: &[AddEntry] = &[
    AddEntry { label: "Free wall", icon: Icon::SelectionAll, add: add_free_wall },
    AddEntry { label: "Zone frame", icon: Icon::CornersOut, add: add_zone },
];

fn add_free_wall(app: &mut crate::app::FrankApp, point: V2) {
    let create = FreeWallCreate { board: app.current, pos: Some(point), ..Default::default() };
    let result = app.dispatch(Command::FreeWall(FreeWallCommand::Create(create)));
    if let Ok(outcome) = result
        && let Some(&wall) = outcome.items.first()
    {
        app.sel.set(wall);
        app.canvas.start_editing(wall, Field::Title);
    }
}

fn add_zone(app: &mut crate::app::FrankApp, point: V2) {
    let create = command::ItemCreate {
        board: app.current,
        kind: ItemKind::Zone(Default::default()),
        pos: Some(point),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    if let Ok(outcome) = app.dispatch(Command::ItemCreate(create))
        && let Some(&zone) = outcome.items.first()
    {
        app.sel.set(zone);
        app.canvas.start_editing(zone, Field::Title);
    }
}

/// Item menu entries: "Group in a free wall", and for selected free walls a Free wall ▸ submenu (collapse, header
/// highlight, colour themes).
pub fn menu_section(app: &mut crate::app::FrankApp, ui: &mut egui::Ui) -> std::ops::ControlFlow<()> {
    use crate::canvas::menu::{entry, submenu};
    if app.sel.items.is_empty() {
        return std::ops::ControlFlow::Continue(());
    }
    if entry(ui, "Group in a free wall", "") {
        wrap_selection(app);
        ui.close();
    }
    let walls: Vec<fc_core::Id> = app
        .sel
        .items
        .iter()
        .copied()
        .filter(|id| app.doc.item(*id).is_some_and(|item| free_wall::is_free_wall(&item.kind)))
        .collect();
    if walls.is_empty() {
        return std::ops::ControlFlow::Continue(());
    }
    let board = app.current;
    let mut commands: Vec<Command> = Vec::new();
    submenu(ui, "Free wall", true, |ui| {
        let is_any_expanded = walls.iter().any(|id| {
            let item = app.doc.item(*id);
            item.is_some_and(|item| matches!(&item.kind, ItemKind::FreeWall(wall) if wall.collapsed.is_none()))
        });
        let label = if is_any_expanded { "Collapse to the title" } else { "Expand" };
        if entry(ui, label, "") {
            for item in &walls {
                let collapse = FreeWallCollapse { board, item: *item, is_collapsed: is_any_expanded };
                commands.push(Command::FreeWall(FreeWallCommand::Collapse(collapse)));
            }
        }
        submenu(ui, "Header", true, |ui| {
            for (header, label) in HEADER_CHOICES {
                if entry(ui, label, "") {
                    for item in &walls {
                        let update = free_wall::FreeWallUpdate { board, item: *item, header: Some(header) };
                        commands.push(Command::FreeWall(FreeWallCommand::Update(update)));
                    }
                }
            }
        });
        for (label, recolors_only_notes) in [("Theme", false), ("Recolour notes only", true)] {
            submenu(ui, label, true, |ui| {
                for theme in free_wall::WallTheme::ALL {
                    if entry(ui, theme.label(), "") {
                        commands.push(theme_command(board, &walls, Some(theme), recolors_only_notes));
                    }
                }
                if entry(ui, "Default colours", "") {
                    commands.push(theme_command(board, &walls, None, recolors_only_notes));
                }
            });
        }
    });
    if !commands.is_empty() {
        for cmd in commands {
            // A refusal goes to the status line; the rest of the batch still runs.
            let _ = app.dispatch(cmd);
        }
        ui.close();
    }
    std::ops::ControlFlow::Continue(())
}

const HEADER_CHOICES: [(HeaderStyle, &str); 4] = [
    (HeaderStyle::Bar, "Bar"),
    (HeaderStyle::Underline, "Underline"),
    (HeaderStyle::Filled, "Filled"),
    (HeaderStyle::Plain, "Plain"),
];

fn theme_command(
    board: BoardId,
    walls: &[fc_core::Id],
    theme: Option<free_wall::WallTheme>,
    recolors_only_notes: bool,
) -> Command {
    let apply = free_wall::FreeWallThemeApply { board, walls: walls.to_vec(), theme, recolors_only_notes };
    Command::FreeWall(FreeWallCommand::Theme(apply))
}

/// Wraps the selection in a new free wall (item menu "Group in a free wall", DR7.1.1).
pub fn wrap_selection(app: &mut crate::app::FrankApp) {
    if app.sel.items.is_empty() {
        return;
    }
    let create = FreeWallCreate { board: app.current, items: app.sel.items.clone(), ..Default::default() };
    if let Ok(outcome) = app.dispatch(Command::FreeWall(FreeWallCommand::Create(create)))
        && let Some(&wall) = outcome.items.first()
    {
        app.sel.set(wall);
        app.canvas.start_editing(wall, Field::Title);
    }
}

pub struct FreeWallCard;

impl Card for FreeWallCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::FreeWall(wall) = &view.item.kind else { return None };
        let geo = view.geo;
        let painter = paint.painter;
        let body = wall_body(view);
        let themed = |color: fc_core::Rgba| theme::color(paint::surface(color), 1.0);
        let header_color = wall.header_color.map_or_else(theme::accent, themed);
        let corners = radius(WALL_RADIUS * geo.scale);
        let edge = Stroke::new(1.0, theme::border().gamma_multiply(geo.opacity));
        let fill = body.gamma_multiply(geo.opacity);
        let shape = epaint::RectShape::new(geo.full(), corners, fill, edge, StrokeKind::Inside);
        painter.add(shape.with_angle(geo.rotation));
        let header_height = free_wall::HEADER.min(geo.size.y);
        match wall.header {
            HeaderStyle::Bar => {
                let top = (header_height - BAR_HEIGHT) * 0.5;
                let bar_corners = radius(BAR_WIDTH * geo.scale * 0.5);
                geo.fill(painter, vec2(BAR_X, top), vec2(BAR_WIDTH, BAR_HEIGHT), bar_corners, header_color);
            }
            HeaderStyle::Underline => {
                geo.fill(painter, vec2(0.0, header_height - 2.0), vec2(geo.size.x, 2.0), radius(0.0), header_color);
            }
            HeaderStyle::Filled => {
                let top_corners = paint::radius_top(WALL_RADIUS * geo.scale);
                geo.fill(painter, vec2(0.0, 0.0), vec2(geo.size.x, header_height), top_corners, header_color);
            }
            HeaderStyle::Plain => {}
        }
        if !geo.shows_text(TITLE_FONT) {
            return None;
        }
        let header_surface = if wall.header == HeaderStyle::Filled { header_color } else { body };
        let title_color = theme::color(paint::ink(view.item.style.text_color, rgba(header_surface)), 1.0);
        let chevron = if wall.collapsed.is_some() { Icon::CaretRight } else { Icon::CaretDown };
        let chevron_center = vec2(geo.size.x - CHEVRON_INSET, header_height * 0.5);
        geo.icon(painter, chevron, chevron_center, CHEVRON_SIZE, title_color);
        if view.editing != Some(Field::Title) {
            let (text, color) = if wall.title.is_empty() {
                ("Untitled wall", paint::ink_secondary(rgba(header_surface)))
            } else {
                (wall.title.as_str(), title_color)
            };
            let title_x = title_x(wall.header);
            let max_width = geo.size.x - title_x - CHEVRON_INSET - CHEVRON_SIZE;
            let line = Line { text, font: paint.fonts.strong(TITLE_FONT), color };
            geo.content_line_mid(painter, line, vec2(title_x, header_height * 0.5), max_width, Anchor::Start);
        }
        None
    }

    fn outline_radius(&self) -> f32 {
        WALL_RADIUS
    }

    fn double_click(&self, _item: &Item, local: V2, _size: V2) -> DoubleClick {
        if local.y < free_wall::HEADER { DoubleClick::Edit(Field::Title) } else { DoubleClick::AddNote }
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::FreeWall(wall) = &item.kind else { return None };
        let title_x = title_x(wall.header);
        Some(EditorSpec {
            text: wall.title.clone(),
            target: EditTarget::Title,
            min: vec2(title_x, (free_wall::HEADER - 24.0) * 0.5),
            size: vec2((size.x - title_x - CHEVRON_INSET - CHEVRON_SIZE).max(40.0), 24.0),
            font_size: TITLE_FONT,
            is_multiline: false,
            is_strong: true,
        })
    }

    fn interact(&self, ui: &egui::Ui, paint: &mut CardPaint<'_>, view: &CardView<'_>) {
        let ItemKind::FreeWall(wall) = &view.item.kind else { return };
        let geo = view.geo;
        if geo.rotation != 0.0 || CHEVRON_SIZE * geo.scale < MIN_CONTROL_PX {
            return;
        }
        let header_height = free_wall::HEADER.min(geo.size.y);
        let center = vec2(geo.size.x - CHEVRON_INSET, header_height * 0.5);
        let target = Rect::from_center_size(geo.at(center), egui::Vec2::splat(CHEVRON_SIZE * 1.5 * geo.scale));
        let is_on_target = |pointer: egui::Pos2| target.contains(pointer) && paint.rect.contains(pointer);
        let is_over = ui.ctx().pointer_hover_pos().is_some_and(is_on_target);
        if !is_over {
            return;
        }
        let response = ui.interact(target, egui::Id::unique(("fc-free-wall-collapse", view.item.id)), Sense::click());
        let hint = if wall.collapsed.is_some() { "Expand" } else { "Collapse to the title" };
        if response.on_hover_cursor(CursorIcon::PointingHand).tooltip(hint).clicked() {
            let is_collapsed = wall.collapsed.is_none();
            let collapse = FreeWallCollapse { board: paint.board, item: view.item.id, is_collapsed };
            paint.commands.push(Command::FreeWall(FreeWallCommand::Collapse(collapse)));
        }
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::FreeWall(wall) = &item.kind else { return };
        let mut title = wall.title.clone();
        if ui.text_edit_singleline(&mut title).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { title: Some(title), ..update(board, item.id) }));
        }
        let mut is_collapsed = wall.collapsed.is_some();
        if ui.checkbox(&mut is_collapsed, tr("Collapsed to the title")).changed() {
            let collapse = FreeWallCollapse { board, item: item.id, is_collapsed };
            edits.push(Command::FreeWall(FreeWallCommand::Collapse(collapse)));
        }
    }
}

fn title_x(header: HeaderStyle) -> f32 {
    if header == HeaderStyle::Bar { TITLE_X } else { TITLE_X_PLAIN }
}

/// A free wall's body colour: the theme's wall colour until a theme or a fill gives it one.
fn wall_body(view: &CardView<'_>) -> Color32 {
    if view.item.style.fill == free_wall::DEFAULT_FILL {
        theme::bg_wall()
    } else {
        theme::color(paint::surface(view.item.style.fill), 1.0)
    }
}

fn rgba(color: Color32) -> fc_core::Rgba {
    fc_core::Rgba::rgb(color.r(), color.g(), color.b())
}

pub struct ZoneCard;

impl Card for ZoneCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Zone(zone) = &view.item.kind else { return None };
        let geo = view.geo;
        let painter = paint.painter;
        let fill = theme::color(view.item.style.fill, geo.opacity);
        let edge_color = theme::color(view.item.style.stroke, geo.opacity);
        let edge = Stroke::new(view.item.style.stroke_width.min(2.0), edge_color);
        let shape = epaint::RectShape::new(geo.full(), radius(4.0 * geo.scale), fill, edge, StrokeKind::Inside);
        painter.add(shape.with_angle(geo.rotation));
        if !geo.shows_text(ZONE_TITLE_FONT) || view.editing == Some(Field::Title) {
            return None;
        }
        let slides = fc_core::kinds::zone::slides(paint.doc);
        let slide = slides.iter().position(|id| *id == view.item.id).map_or(0, |index| index + 1);
        let title = if zone.title.is_empty() { "Zone" } else { zone.title.as_str() };
        let text = format!("{slide} · {title}");
        let color = theme::text_secondary();
        let line = Line { text: &text, font: paint.fonts.strong(ZONE_TITLE_FONT), color };
        let at = vec2(ZONE_TITLE_X, ZONE_TITLE_ROW * 0.5);
        geo.content_line_mid(painter, line, at, geo.size.x - 2.0 * ZONE_TITLE_X, Anchor::Start);
        None
    }

    fn double_click(&self, _item: &Item, local: V2, _size: V2) -> DoubleClick {
        if local.y < ZONE_TITLE_ROW { DoubleClick::Edit(Field::Title) } else { DoubleClick::AddNote }
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::Zone(zone) = &item.kind else { return None };
        Some(EditorSpec {
            text: zone.title.clone(),
            target: EditTarget::Title,
            min: vec2(ZONE_TITLE_X, (ZONE_TITLE_ROW - 20.0) * 0.5),
            size: vec2((size.x - 2.0 * ZONE_TITLE_X).max(40.0), 20.0),
            font_size: ZONE_TITLE_FONT,
            is_multiline: false,
            is_strong: true,
        })
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Zone(zone) = &item.kind else { return };
        let mut title = zone.title.clone();
        if ui.text_edit_singleline(&mut title).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { title: Some(title), ..update(board, item.id) }));
        }
        ui.label(tr("A zone marks an area for presenting and exporting. It doesn't move what is inside it."));
    }
}
