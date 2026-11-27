//! The search box's results (pen D-12, H-06): grouped by what they are (projects, boards, notes, images, colours,
//! tasks, other items; or "Recent" for an empty search), each row with a leading tile (the board's icon, the
//! swatch's colour, the image itself, or the kind's icon), the matching text with the matches marked, and the kind
//! and path under it. Only the rows on screen are painted.
//!
//! The grouping and the tiles are worked out once per search run ([`arrange`]), not per frame.

use crate::boards::{self, IconStyle};
use crate::icons::{self, Icon};
use crate::media::{MediaCache, MediaFrame};
use crate::theme;
use crate::widgets;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use fc_core::board_icon;
use fc_core::color::palette::Theme;
use fc_core::search::{SearchHit, SearchResults};
use fc_core::workspace::Workspace;
use fc_core::{AssetId, BoardId, Document, Id, Item, ItemKind, MediaKind, Rgba};
use std::collections::HashMap;

const ROW_HEIGHT: f32 = 52.0;
const ROW_RADIUS: u8 = theme::RADIUS_MD;
const ROW_PADDING_X: f32 = 8.0;
const GROUP_HEADER_HEIGHT: f32 = 28.0;
/// The leading tile (pen: 36 × 36) and the icon inside it.
const TILE_SIDE: f32 = 32.0;
const TILE_GAP: f32 = 12.0;
const TITLE_SIZE: f32 = theme::UI_MD;
const META_SIZE: f32 = theme::UI_SM;
const LIST_MAX_HEIGHT: f32 = 420.0;

/// What a group of results is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Recent,
    Projects,
    Boards,
    Notes,
    Images,
    Colours,
    Tasks,
    Other,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Group::Recent => "Recent",
            Group::Projects => "Projects",
            Group::Boards => "Boards",
            Group::Notes => "Notes",
            Group::Images => "Images",
            Group::Colours => "Colours",
            Group::Tasks => "Tasks",
            Group::Other => "Other items",
        }
    }

    /// The group of a hit's kind, as the app names kinds (`ItemKind::label`, "Project", "Board", "Folder").
    fn of(kind: &str) -> Group {
        match kind {
            "Project" => Group::Projects,
            "Board" | "Folder" | "Board shortcut" => Group::Boards,
            "Note" | "Text" | "Page" | "Scene" => Group::Notes,
            "Image" | "GIF" | "Image stack" => Group::Images,
            "Swatch" => Group::Colours,
            "To-do" | "Ticket" | "Kanban" => Group::Tasks,
            _ => Group::Other,
        }
    }
}

/// The kinds each type filter of the box keeps (pen D-12: all, notes, images, colours, tasks).
/// Notes keep scenes too, as the Notes group does ([`Group::of`]).
pub(super) const NOTE_KINDS: &[&str] = &["Note", "Text", "Page", "Scene"];
pub(super) const IMAGE_KINDS: &[&str] = &["Image", "GIF", "Image stack"];
pub(super) const COLOUR_KINDS: &[&str] = &["Swatch"];
pub(super) const TASK_KINDS: &[&str] = &["To-do", "Ticket", "Kanban"];

/// The tile at the start of a row.
#[derive(Clone, Debug, PartialEq)]
enum Leading {
    Icon(Icon),
    /// A project or a board: its own icon, as the breadcrumb shows it.
    Board(BoardTile),
    Color(Color32),
    Image(AssetId, MediaKind),
}

/// A board's tile, resolved once per search run: its icon and its colour in each theme.
#[derive(Clone, Debug, PartialEq)]
struct BoardTile {
    icon: board_icon::ShownIcon,
    accent_light: Option<Rgba>,
    accent_dark: Option<Rgba>,
}

impl BoardTile {
    fn of(ws: &Workspace, board: BoardId) -> Option<BoardTile> {
        let found = ws.board(board)?;
        let icon = board_icon::resolve(&found.settings.icon, &found.name, found.kind);
        let project_colors = &ws.project_info(board).colors;
        let accent_in = |color_theme| found.settings.color.map(|color| color.fill(color_theme, project_colors));
        Some(BoardTile { icon, accent_light: accent_in(Theme::Light), accent_dark: accent_in(Theme::Dark) })
    }

    fn accent(&self) -> Option<Rgba> {
        match theme::mode() {
            theme::ThemeMode::Light => self.accent_light,
            theme::ThemeMode::Dark => self.accent_dark,
        }
    }
}

/// The results in the order the box shows them, with their groups and tiles.
#[derive(Default)]
pub(super) struct Arranged {
    /// Indexes into the results' hits, group by group.
    pub order: Vec<usize>,
    /// Each group and the range of `order` it covers.
    groups: Vec<(Group, std::ops::Range<usize>)>,
    /// One tile per hit, by the hit's index.
    leading: Vec<Leading>,
}

/// Groups the hits (keeping their rank inside each group) and works out each one's tile.
pub(super) fn arrange(results: &SearchResults, ws: &Workspace, open: (BoardId, &Document)) -> Arranged {
    let hits = &results.hits;
    let group_of = |hit: &SearchHit| if results.is_recent { Group::Recent } else { Group::of(&hit.kind) };
    let mut order: Vec<usize> = (0..hits.len()).collect();
    // A stable sort, so the ranking stays inside each group.
    order.sort_by_key(|index| group_of(&hits[*index]));
    let mut groups: Vec<(Group, std::ops::Range<usize>)> = Vec::new();
    for (position, index) in order.iter().enumerate() {
        let group = group_of(&hits[*index]);
        match groups.last_mut() {
            Some((last, range)) if *last == group => range.end = position + 1,
            _ => groups.push((group, position..position + 1)),
        }
    }
    let mut items = ItemLookup::new(ws, open);
    let leading = hits.iter().map(|hit| leading_of(hit, ws, &mut items)).collect();
    Arranged { order, groups, leading }
}

/// Finds items on boards, one map per board, built the first time a board is asked about.
struct ItemLookup<'a> {
    ws: &'a Workspace,
    open: (BoardId, &'a Document),
    boards: HashMap<BoardId, HashMap<Id, &'a Item>>,
}

impl<'a> ItemLookup<'a> {
    fn new(ws: &'a Workspace, open: (BoardId, &'a Document)) -> Self {
        ItemLookup { ws, open, boards: HashMap::new() }
    }

    fn item(&mut self, board: BoardId, item: Id) -> Option<&'a Item> {
        let (open_board, open_doc) = self.open;
        let ws = self.ws;
        let map = self.boards.entry(board).or_insert_with(|| {
            // The open board's document lives outside the workspace while it is open.
            let doc = if board == open_board { Some(open_doc) } else { ws.board(board).map(|found| &found.doc) };
            doc.map(|doc| doc.items.iter().map(|item| (item.id, item)).collect()).unwrap_or_default()
        });
        map.get(&item).copied()
    }
}

fn leading_of(hit: &SearchHit, ws: &Workspace, items: &mut ItemLookup<'_>) -> Leading {
    let Some(item_id) = hit.item else {
        return match BoardTile::of(ws, hit.board) {
            Some(tile) => Leading::Board(tile),
            None => Leading::Icon(kind_icon(&hit.kind)),
        };
    };
    let needs_item = matches!(hit.kind.as_str(), "Swatch" | "Image" | "GIF");
    if needs_item && let Some(item) = items.item(hit.board, item_id) {
        match &item.kind {
            ItemKind::Swatch(swatch) => {
                let colors = &ws.project_info(hit.board).colors;
                if let Some(color) = colors.iter().find(|color| color.id == swatch.color) {
                    return Leading::Color(theme::color(Rgba::from(color.value), 1.0));
                }
            }
            ItemKind::Media { asset, media: kind @ (MediaKind::Image | MediaKind::Gif) } => {
                return Leading::Image(asset.clone(), *kind);
            }
            _ => {}
        }
    }
    Leading::Icon(kind_icon(&hit.kind))
}

/// The icon of an item kind, as the app names kinds (`ItemKind::label`).
fn kind_icon(kind: &str) -> Icon {
    match kind {
        "Note" => Icon::Note,
        "Text" => Icon::TextT,
        "Page" => Icon::FileText,
        "Scene" => Icon::FilmSlate,
        "Rectangle" => Icon::Square,
        "Ellipse" => Icon::Circle,
        "Path" => Icon::PenNib,
        "Image" => Icon::Image,
        "GIF" => Icon::Gif,
        "Video" | "Web video" => Icon::FilmStrip,
        "Wall" => Icon::Columns,
        "Board" | "Project" => Icon::SquaresFour,
        "Folder" => Icon::FolderSimple,
        "Board shortcut" => Icon::ArrowSquareOut,
        "Link" => Icon::Link,
        "Map" => Icon::MapTrifold,
        "File" => Icon::File,
        "Image stack" => Icon::Stack,
        "Swatch" => Icon::Palette,
        "Font" => Icon::TextAa,
        "To-do" => Icon::CheckSquare,
        "Table" => Icon::Table,
        "Kanban" => Icon::Kanban,
        "Ticket" => Icon::Tag,
        "Drawing" => Icon::Scribble,
        "Comment" => Icon::ChatCircle,
        "Audio" => Icon::MusicNotes,
        "Guide step" => Icon::ListNumbers,
        _ => Icon::Note,
    }
}

/// What the result list needs to draw.
pub(super) struct ListPaint<'a> {
    pub hits: &'a [SearchHit],
    pub arranged: &'a Arranged,
    /// The picked row, as a position in `arranged.order`.
    pub selected: usize,
    /// Up or Down moved the pick this frame: scroll it into view.
    pub has_moved: bool,
    pub media: &'a mut MediaCache,
}

/// The grouped rows. Returns the position (in `order`) of the row clicked.
pub(super) fn show(ui: &mut Ui, paint: ListPaint<'_>) -> Option<usize> {
    let mut clicked = None;
    let arranged = paint.arranged;
    let rows = arranged.order.len() as f32;
    let headers = arranged.groups.len() as f32;
    let content_height = rows * ROW_HEIGHT + headers * GROUP_HEADER_HEIGHT;
    let height = content_height.min(LIST_MAX_HEIGHT);
    let scroll = egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height);
    let ListPaint { hits, selected, has_moved, media, .. } = paint;
    scroll.auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (group, range) in &arranged.groups {
            group_header(ui, *group);
            for position in range.clone() {
                let index = arranged.order[position];
                let leading = &arranged.leading[index];
                let response = row(ui, &hits[index], leading, position == selected, media);
                if response.clicked() {
                    clicked = Some(position);
                }
                if has_moved && position == selected {
                    response.scroll_to_me(None);
                }
            }
        }
    });
    clicked
}

fn group_header(ui: &mut Ui, group: Group) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), GROUP_HEADER_HEIGHT), Sense::hover());
    let pos = pos2(rect.left() + ROW_PADDING_X, rect.bottom() - 6.0);
    let font = theme::medium(theme::UI_SM);
    ui.painter().text(pos, Align2::LEFT_BOTTOM, group.label(), font, theme::text_secondary());
}

fn row(
    ui: &mut Ui,
    hit: &SearchHit,
    leading: &Leading,
    is_selected: bool,
    media: &mut MediaCache,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if is_selected {
        ui.painter().rect_filled(rect, ROW_RADIUS, theme::bg_pressed());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, ROW_RADIUS, theme::bg_hover());
    }
    let tile = Rect::from_min_size(
        pos2(rect.left() + ROW_PADDING_X, rect.center().y - TILE_SIDE / 2.0),
        Vec2::splat(TILE_SIDE),
    );
    paint_leading(ui, tile, leading, media);
    let text_left = tile.right() + TILE_GAP;
    let enter_width = if is_selected { paint_enter_key(ui, rect) } else { 0.0 };
    let text_width = (rect.right() - ROW_PADDING_X - enter_width - text_left).max(0.0);
    let title = ui.painter().layout_job(title_job(hit, text_width));
    let meta = ui.painter().layout_job(meta_job(hit, text_width));
    let block_height = title.size().y + 2.0 + meta.size().y;
    let top = rect.center().y - block_height / 2.0;
    let meta_top = top + title.size().y + 2.0;
    ui.painter().galley(pos2(text_left, top), title, theme::text_primary());
    ui.painter().galley(pos2(text_left, meta_top), meta, theme::text_secondary());
    response
}

/// The "Enter" key at the picked row's right end. Returns the width it took, gap included.
fn paint_enter_key(ui: &mut Ui, rect: Rect) -> f32 {
    let key_rect = Rect::from_min_max(pos2(rect.center().x, rect.top()), pos2(rect.right() - ROW_PADDING_X, rect.bottom()));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(key_rect).layout(layout));
    let key = widgets::shortcut_keys(&mut child, "Enter");
    key.rect.width() + TILE_GAP
}

fn paint_leading(ui: &Ui, tile: Rect, leading: &Leading, media: &mut MediaCache) {
    let painter = ui.painter();
    match leading {
        Leading::Icon(icon) => {
            painter.rect_filled(tile, theme::RADIUS_MD, theme::bg_hover());
            let icon_rect = Rect::from_center_size(tile.center(), Vec2::splat(theme::ICON_SIZE));
            icons::paint(painter, icon_rect, *icon, theme::icon_default());
        }
        Leading::Color(color) => {
            painter.rect_filled(tile, theme::RADIUS_MD, *color);
            painter.rect_stroke(tile, theme::RADIUS_MD, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
        }
        Leading::Image(asset, kind) => {
            let display_px = TILE_SIDE * ui.ctx().pixels_per_point();
            // A still, so a GIF result doesn't keep the search box repainting.
            match media.still_sized(ui.ctx(), asset, *kind, display_px) {
                MediaFrame::Ready { texture, size } => paint_image_filling(ui, texture, size, tile),
                MediaFrame::Loading | MediaFrame::Failed(_) => widgets::paint_skeleton(painter, tile, theme::RADIUS_MD),
            }
        }
        Leading::Board(board) => paint_board(ui, tile, board, media),
    }
}

/// A board's own icon centred in the tile, on its colour when it has one, else on the grey tile.
fn paint_board(ui: &Ui, tile: Rect, board: &BoardTile, media: &mut MediaCache) {
    let accent = board.accent();
    if accent.is_none() {
        ui.painter().rect_filled(tile, theme::RADIUS_MD, theme::bg_hover());
    }
    let style = IconStyle { accent, ink: theme::icon_default(), opacity: 1.0 };
    let icon_side = if accent.is_some() { TILE_SIDE } else { theme::ICON_SIZE };
    let icon_rect = Rect::from_center_size(tile.center(), Vec2::splat(icon_side));
    boards::paint_icon(ui.painter(), media, icon_rect, &board.icon, &style);
}

/// Paints `texture` (natural `size`) over `rect`, cropped to fill it without stretching.
fn paint_image_filling(ui: &Ui, texture: egui::TextureId, size: Vec2, rect: Rect) {
    let scale = (rect.width() / size.x.max(1.0)).max(rect.height() / size.y.max(1.0));
    let visible = rect.size() / scale;
    let margin = ((size - visible) * 0.5).max(Vec2::ZERO);
    let uv_min = pos2(margin.x / size.x.max(1.0), margin.y / size.y.max(1.0));
    let uv = Rect::from_min_max(uv_min, pos2(1.0 - uv_min.x, 1.0 - uv_min.y));
    let image = egui::Image::from_texture((texture, size)).uv(uv).corner_radius(theme::RADIUS_MD);
    image.paint_at(ui, rect);
}

/// The matching text on one line, its matches on the accent's soft fill.
// ponytail: the pen marks matches in yellow; the accent's soft fill keeps the chrome to one accent (owner, 2026-11-22).
fn title_job(hit: &SearchHit, width: f32) -> LayoutJob {
    let plain = TextFormat { font_id: theme::regular(TITLE_SIZE), color: theme::text_primary(), ..Default::default() };
    let marked = TextFormat {
        font_id: theme::semibold(TITLE_SIZE),
        background: theme::accent_subtle(),
        ..plain.clone()
    };
    let mut job = LayoutJob::default();
    let text = hit.snippet.as_str();
    let mut at = 0;
    for highlight in &hit.highlights {
        let (start, end) = (highlight.start.min(text.len()), highlight.end.min(text.len()));
        if start < at || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            continue;
        }
        job.append(&text[at..start], 0.0, plain.clone());
        job.append(&text[start..end], 0.0, marked.clone());
        at = end;
    }
    job.append(&text[at..], 0.0, plain);
    job.wrap = TextWrapping::truncate_at_width(width);
    job
}

/// "Note · Manor / Cellar".
fn meta_job(hit: &SearchHit, width: f32) -> LayoutJob {
    let path: Vec<&str> = hit.path.iter().map(|crumb| crumb.name.as_str()).collect();
    let text = format!("{} · {}", hit.kind, path.join(" / "));
    // `text_secondary`, not `text_tertiary`: the picked row's grey fill would take the tertiary under 4.5:1.
    let mut job = LayoutJob::simple_singleline(text, theme::regular(META_SIZE), theme::text_secondary());
    job.wrap = TextWrapping::truncate_at_width(width);
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_grouped_by_what_they_are_and_keep_their_rank_inside_a_group() {
        let hit = |kind: &str, item: Option<Id>| SearchHit {
            board: 1,
            item,
            kind: kind.to_owned(),
            path: Vec::new(),
            field: None,
            snippet: String::new(),
            highlights: Vec::new(),
            score: 0.0,
            changed_at_ms: None,
            seen_at_ms: None,
            link: String::new(),
        };
        let results = SearchResults {
            hits: vec![hit("Note", Some(1)), hit("Project", None), hit("Image", Some(2)), hit("Text", Some(3))],
            ..Default::default()
        };
        let ws = Workspace::default();
        let doc = Document::default();
        let arranged = arrange(&results, &ws, (1, &doc));
        assert_eq!(arranged.order, vec![1, 0, 3, 2], "projects, then notes in rank order, then images");
        let groups: Vec<Group> = arranged.groups.iter().map(|(group, _)| *group).collect();
        assert_eq!(groups, vec![Group::Projects, Group::Notes, Group::Images]);
        assert_eq!(arranged.leading[0], Leading::Icon(Icon::Note));
        assert_eq!(arranged.leading[1], Leading::Icon(Icon::SquaresFour), "a board that isn't there shows its kind");
        assert_eq!(arranged.leading[2], Leading::Icon(Icon::Image), "an image that isn't on the board shows its kind");
    }

    #[test]
    fn each_type_tab_keeps_exactly_the_kinds_its_group_shows() {
        let tabs = [
            (Group::Notes, NOTE_KINDS),
            (Group::Images, IMAGE_KINDS),
            (Group::Colours, COLOUR_KINDS),
            (Group::Tasks, TASK_KINDS),
        ];
        let kinds = ["Note", "Text", "Page", "Scene", "Image", "GIF", "Image stack", "Swatch", "To-do", "Ticket"];
        for (group, tab_kinds) in tabs {
            for kind in kinds.iter().chain(["Kanban", "Link", "Wall"].iter()) {
                let is_in_group = Group::of(kind) == group;
                assert_eq!(tab_kinds.contains(kind), is_in_group, "{kind} in the {} tab", group.label());
            }
        }
    }

    #[test]
    fn a_recent_list_is_one_group() {
        let results = SearchResults { is_recent: true, hits: Vec::new(), ..Default::default() };
        let arranged = arrange(&results, &Workspace::default(), (1, &Document::default()));
        assert!(arranged.groups.is_empty());
    }
}
