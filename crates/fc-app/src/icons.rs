//! Phosphor duotone icons (official SVGs from @phosphor-icons/core, MIT), rasterized and cached as textures.
//!
//! OWNER: agent `theme-icons`. The enum and the two function signatures are the contract;
//! the bodies are stubs that draw a placeholder so other modules can compile and run.

use eframe::egui::{self, Color32, Painter, Rect, Response, Sense, Ui, Vec2};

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
}

/// Paints `icon` inside `rect` tinted with `color` (duotone: 20% fill layer + full stroke layer).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let _ = icon;
    painter.rect_stroke(rect.shrink(rect.width() * 0.2), 2.0, egui::Stroke::new(1.5, color), egui::StrokeKind::Inside);
}

/// Allocates `size`×`size` and paints the icon. Returns the response (for hover/click).
pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint(ui.painter(), rect, icon, color);
    resp
}
