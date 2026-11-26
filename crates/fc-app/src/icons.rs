//! Phosphor regular icons: the official SVGs from `@phosphor-icons/core@2.1.1` (MIT, see
//! `assets/icons/regular/LICENSE`), rasterized with resvg in white at the exact pixel size, cached as textures and
//! tinted when drawn. The whole regular set is vendored, so a new icon is one `Variant => "slug"` line in
//! `icon_table!` (slugs as on phosphoricons.com). `Icon::Cursor` is `navigation-arrow`, the select arrow without a
//! tail (owner's call).

// ponytail: temporary; toolbar/projects/breadcrumb don't call `paint`/`icon_button` yet. Remove once they do.
#![allow(dead_code)]

use crate::theme;
use eframe::egui::{
    self, Color32, ColorImage, Context, Id, Painter, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2, emath::GuiRounding, mutex::Mutex,
};
use resvg::{tiny_skia, usvg};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Cursor,
    Hand,
    Note,
    Columns,
    SquaresFour,
    FolderSimple,
    Image,
    FilmStrip,
    Gif,
    UploadSimple,
    FlowArrow,
    TextT,
    FilmSlate,
    Square,
    Circle,
    PenNib,
    Plus,
    CaretRight,
    CaretDown,
    ArrowLeft,
    House,
    MagnifyingGlass,
    DotsThree,
    Trash,
    Play,
    Pause,
    SpeakerSlash,
    SidebarSimple,
    Export,
    Ghost,
    Link,
    CheckSquare,
    Lock,
    Globe,
    MapPin,
    MapTrifold,
    PencilSimple,
    Highlighter,
    Eraser,
    Scissors,
    Check,
    X,
    Eye,
    EyeSlash,
    Scribble,
    Crop,
    Stack,
    Images,
    DownloadSimple,
    Copy,
    ArrowsClockwise,
    MagnifyingGlassPlus,
    MagnifyingGlassMinus,
    CaretLeft,
    // Rich text toolbar (DR6.3).
    TextB,
    TextItalic,
    TextUnderline,
    TextStrikethrough,
    Code,
    TextHOne,
    TextHTwo,
    ListBullets,
    ListChecks,
    Quotes,
    TextAlignCenter,
    Smiley,
    Hash,
    Palette,
    // Files, audio and video (DR5.7, DR5.8, DR5.9).
    File,
    FileDashed,
    FileDoc,
    FileImage,
    FilePdf,
    FileText,
    FileVideo,
    FileXls,
    FileZip,
    FileAudio,
    Calendar,
    Clock,
    MusicNotes,
    Repeat,
    Camera,
    ChatCircle,
    ArrowsOut,
    ArrowsIn,
    CheckCircle,
    Eyedropper,
    TextAa,
    // Table card (DR5.14).
    Table,
    Star,
    ArrowSquareOut,
    // Organisation (DR7.3, DR7.4).
    Tag,
    Tray,
    // History and trash (DR11).
    ClockCounterClockwise,
    // rightpanel: inspector, format bar, context menus.
    AlignLeft,
    AlignCenterHorizontal,
    AlignRight,
    AlignTop,
    AlignCenterVertical,
    AlignBottom,
    ArrowsOutLineHorizontal,
    ArrowsOutLineVertical,
    Rows,
    GridFour,
    Layout,
    CirclesThree,
    Path,
    Graph,
    LinkBreak,
    SelectionForeground,
    SelectionBackground,
    ArrowElbowDownRight,
    Paragraph,
    TextHThree,
    Lightbulb,
    TextAUnderline,
    ListNumbers,
    Swap,
    GearSix,
    Info,
    Diamond,
    BracketsCurly,
    HighlighterCircle,
}

macro_rules! icon_table {
    ($($variant:ident => $slug:literal),* $(,)?) => {
        impl Icon {
            /// Every variant, in declaration order.
            pub const ALL: &'static [Icon] = &[$(Icon::$variant),*];

            /// Phosphor name (`squares-four`), also usable as an accessible label.
            pub fn slug(self) -> &'static str {
                match self { $(Icon::$variant => $slug),* }
            }

            /// The vendored regular SVG.
            fn svg(self) -> &'static [u8] {
                match self {
                    $(Icon::$variant => include_bytes!(concat!("../assets/icons/regular/", $slug, ".svg"))),*
                }
            }
        }
    };
}

icon_table! {
    Cursor => "navigation-arrow",
    Hand => "hand",
    Note => "note",
    Columns => "columns",
    SquaresFour => "squares-four",
    FolderSimple => "folder-simple",
    Image => "image",
    FilmStrip => "film-strip",
    Gif => "gif",
    UploadSimple => "upload-simple",
    FlowArrow => "flow-arrow",
    TextT => "text-t",
    FilmSlate => "film-slate",
    Square => "square",
    Circle => "circle",
    PenNib => "pen-nib",
    Plus => "plus",
    CaretRight => "caret-right",
    CaretDown => "caret-down",
    ArrowLeft => "arrow-left",
    House => "house",
    MagnifyingGlass => "magnifying-glass",
    DotsThree => "dots-three",
    Trash => "trash",
    Play => "play",
    Pause => "pause",
    SpeakerSlash => "speaker-slash",
    SidebarSimple => "sidebar-simple",
    Export => "export",
    Ghost => "ghost",
    Link => "link",
    CheckSquare => "check-square",
    Lock => "lock",
    Globe => "globe",
    MapPin => "map-pin",
    MapTrifold => "map-trifold",
    PencilSimple => "pencil-simple",
    Highlighter => "highlighter",
    Eraser => "eraser",
    Scissors => "scissors",
    Check => "check",
    X => "x",
    Eye => "eye",
    EyeSlash => "eye-slash",
    Scribble => "scribble",
    Crop => "crop",
    Stack => "stack",
    Images => "images",
    DownloadSimple => "download-simple",
    Copy => "copy",
    ArrowsClockwise => "arrows-clockwise",
    MagnifyingGlassPlus => "magnifying-glass-plus",
    MagnifyingGlassMinus => "magnifying-glass-minus",
    CaretLeft => "caret-left",
    TextB => "text-b",
    TextItalic => "text-italic",
    TextUnderline => "text-underline",
    TextStrikethrough => "text-strikethrough",
    Code => "code",
    TextHOne => "text-h-one",
    TextHTwo => "text-h-two",
    ListBullets => "list-bullets",
    ListChecks => "list-checks",
    Quotes => "quotes",
    TextAlignCenter => "text-align-center",
    Smiley => "smiley",
    Hash => "hash",
    Palette => "palette",
    File => "file",
    FileDashed => "file-dashed",
    FileDoc => "file-doc",
    FileImage => "file-image",
    FilePdf => "file-pdf",
    FileText => "file-text",
    FileVideo => "file-video",
    FileXls => "file-xls",
    FileZip => "file-zip",
    FileAudio => "file-audio",
    Calendar => "calendar",
    Clock => "clock",
    MusicNotes => "music-notes",
    Repeat => "repeat",
    Camera => "camera",
    ChatCircle => "chat-circle",
    ArrowsOut => "arrows-out",
    ArrowsIn => "arrows-in",
    CheckCircle => "check-circle",
    Eyedropper => "eyedropper",
    TextAa => "text-aa",
    // Table card (DR5.14).
    Table => "table",
    Star => "star",
    ArrowSquareOut => "arrow-square-out",
    Tag => "tag",
    Tray => "tray",
    ClockCounterClockwise => "clock-counter-clockwise",
    // rightpanel: inspector, format bar, context menus.
    AlignLeft => "align-left",
    AlignCenterHorizontal => "align-center-horizontal",
    AlignRight => "align-right",
    AlignTop => "align-top",
    AlignCenterVertical => "align-center-vertical",
    AlignBottom => "align-bottom",
    ArrowsOutLineHorizontal => "arrows-out-line-horizontal",
    ArrowsOutLineVertical => "arrows-out-line-vertical",
    Rows => "rows",
    GridFour => "grid-four",
    Layout => "layout",
    CirclesThree => "circles-three",
    Path => "path",
    Graph => "graph",
    LinkBreak => "link-break",
    SelectionForeground => "selection-foreground",
    SelectionBackground => "selection-background",
    ArrowElbowDownRight => "arrow-elbow-down-right",
    Paragraph => "paragraph",
    TextHThree => "text-h-three",
    Lightbulb => "lightbulb",
    TextAUnderline => "text-a-underline",
    ListNumbers => "list-numbers",
    Swap => "swap",
    GearSix => "gear-six",
    Info => "info",
    Diamond => "diamond",
    BracketsCurly => "brackets-curly",
    HighlighterCircle => "highlighter-circle",
}

/// Largest raster we cache; bigger requests are drawn from this size (icons are chrome, not content).
const MAX_PX: u32 = 256;
/// Safety valve for continuous canvas zoom producing many sizes.
const MAX_CACHED: usize = 512;

type Cache = HashMap<(Icon, u32), TextureHandle>;

fn cache(ctx: &Context) -> Arc<Mutex<Cache>> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Cache>>>(Id::unique("fc-icons-cache")).clone())
}

/// Parses the icon with every `currentColor` replaced by white.
fn tree(icon: Icon) -> Option<usvg::Tree> {
    svg_tree(icon.svg())
}

/// Parses a Phosphor SVG with every `currentColor` replaced by white.
fn svg_tree(svg: &[u8]) -> Option<usvg::Tree> {
    let svg = std::str::from_utf8(svg).ok()?.replace("currentColor", "#FFFFFF");
    usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()
}

/// White, premultiplied raster of `icon` at `px`×`px`.
fn rasterize(icon: Icon, px: u32) -> Option<ColorImage> {
    rasterize_svg(icon.svg(), px)
}

/// White, premultiplied raster of a Phosphor SVG at `px`×`px`.
fn rasterize_svg(svg: &[u8], px: u32) -> Option<ColorImage> {
    let tree = svg_tree(svg)?;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data()))
}

fn texture(ctx: &Context, icon: Icon, px: u32) -> Option<TextureHandle> {
    let cache = cache(ctx);
    let mut map = cache.lock();
    if let Some(tex) = map.get(&(icon, px)) {
        return Some(tex.clone());
    }
    let image = rasterize(icon, px)?;
    if map.len() >= MAX_CACHED {
        map.clear();
    }
    let tex = ctx.load_texture(format!("icon-{}-{px}", icon.slug()), image, TextureOptions::LINEAR);
    map.insert((icon, px), tex.clone());
    Some(tex)
}

/// Paints `icon` inside `rect` tinted with `color`.
/// The icon is square, centred in `rect`, and snapped to the pixel grid so it stays crisp.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let ppp = painter.pixels_per_point();
    let side = rect.width().min(rect.height());
    if side <= 0.0 {
        return;
    }
    let px = ((side * ppp).round() as u32).clamp(1, MAX_PX);
    let draw_side = px as f32 / ppp;
    let min = (rect.center() - Vec2::splat(draw_side / 2.0)).round_to_pixels(ppp);
    let dest = Rect::from_min_size(min, Vec2::splat(draw_side));
    match texture(painter.ctx(), icon, px) {
        Some(tex) => {
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(tex.id(), dest, uv, color);
        }
        // Unreachable with the vendored SVGs (see the test); keeps the UI usable if one ever fails to parse.
        None => {
            painter.rect_stroke(dest.shrink(side * 0.2), 2.0, Stroke::new(1.5, color), StrokeKind::Inside);
        }
    }
}

type SvgCache = HashMap<(&'static str, u32), TextureHandle>;

/// Paints a Phosphor SVG that isn't one of [`Icon`]'s (such as the board icon library) inside `rect`,
/// tinted with `color`, the same way [`paint`] does. `key` names the SVG in the texture cache.
pub fn paint_svg(painter: &Painter, rect: Rect, key: &'static str, svg: &'static [u8], color: Color32) {
    let ppp = painter.pixels_per_point();
    let side = rect.width().min(rect.height());
    if side <= 0.0 {
        return;
    }
    let px = ((side * ppp).round() as u32).clamp(1, MAX_PX);
    let draw_side = px as f32 / ppp;
    let min = (rect.center() - Vec2::splat(draw_side / 2.0)).round_to_pixels(ppp);
    let dest = Rect::from_min_size(min, Vec2::splat(draw_side));
    let ctx = painter.ctx();
    let cache = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<SvgCache>>>(Id::unique("fc-svg-cache")).clone());
    let mut map = cache.lock();
    let texture = match map.get(&(key, px)) {
        Some(texture) => Some(texture.clone()),
        None => rasterize_svg(svg, px).map(|image| {
            if map.len() >= MAX_CACHED {
                map.clear();
            }
            let texture = ctx.load_texture(format!("svg-{key}-{px}"), image, TextureOptions::LINEAR);
            map.insert((key, px), texture.clone());
            texture
        }),
    };
    match texture {
        Some(texture) => {
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture.id(), dest, uv, color);
        }
        None => {
            painter.rect_stroke(dest.shrink(side * 0.2), 2.0, Stroke::new(1.5, color), StrokeKind::Inside);
        }
    }
}

/// Whether a Phosphor SVG parses and rasterizes with a solid layer (for tests of other icon tables).
#[cfg(test)]
pub fn svg_rasterizes(svg: &[u8]) -> bool {
    rasterize_svg(svg, 20).is_some_and(|image| image.pixels.iter().any(|pixel| pixel.a() > 200))
}

/// Allocates `size`×`size` and paints the icon. Returns the response (for hover/click).
pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint(ui.painter(), rect, icon, color);
    resp
}

/// Icon-only button: 36×36 hit area (grows with large icons), radius 8, HOVER on hover, ACTIVE when pressed or
/// `selected`. Idle icons use TEXT_2; hovered/selected use TEXT (isaac-dsgn §6.4). Add `.on_hover_text(..)` at the
/// call site for the tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, selected: bool) -> Response {
    let hit = Vec2::splat(36.0_f32.max(size + 8.0));
    let (rect, resp) = ui.allocate_exact_size(hit, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, icon.slug()));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let pressed = resp.is_pointer_button_down_on();
        let fill = if selected || pressed {
            theme::bg_pressed()
        } else if resp.hovered() {
            theme::bg_hover()
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, 8.0, fill);
        if resp.has_focus() {
            painter.rect_stroke(rect, 8.0, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
        }
        let mut color = if selected || resp.hovered() { theme::text_primary() } else { theme::text_secondary() };
        if !ui.is_enabled() {
            color = color.gamma_multiply(0.5);
        }
        paint(painter, Rect::from_center_size(rect.center(), Vec2::splat(size)), icon, color);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_svg_parses() {
        for &icon in Icon::ALL {
            let tree = tree(icon).unwrap_or_else(|| panic!("{} failed to parse", icon.slug()));
            assert_eq!(tree.size().width(), 256.0, "{}: unexpected viewBox", icon.slug());
        }
    }

    #[test]
    fn every_icon_rasterizes_white_with_solid_strokes() {
        for &icon in Icon::ALL {
            let img = rasterize(icon, 20).unwrap_or_else(|| panic!("{} failed to rasterize", icon.slug()));
            let alphas: Vec<u8> = img.pixels.iter().map(|p| p.a()).collect();
            assert!(alphas.iter().any(|&a| a > 200), "{}: no solid stroke pixels", icon.slug());
            // White premultiplied: r == a everywhere (no stray colour left from currentColor).
            assert!(img.pixels.iter().all(|p| p.r() == p.a()), "{}: not pure white", icon.slug());
        }
    }
}

