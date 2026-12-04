//! The preview on the right of each step (pen O-01 to O-05): a small picture of what the step is about, painted
//! on a 640 × 700 stage scaled to the panel. Pictures are coloured blocks in the palette's content colours.
// ponytail: the pen's previews hold stock photos; the app ships none, so the cards are flat colour blocks until the
// sample project's own pictures can be shown here.

use super::{StartChoice, Step};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use fc_core::color::palette::PaletteColor;

/// The stage the pictures are drawn on, in stage units, fitted inside the panel with [`STAGE_MARGIN`] around it.
const STAGE: egui::Vec2 = egui::Vec2::new(640.0, 700.0);
const STAGE_MARGIN: f32 = 32.0;
/// Corner radius of the cards on the stage.
const CARD_RADIUS: f32 = 6.0;

/// What the previews show of the user: their name and colour.
pub(super) struct Seen {
    pub name: String,
    pub color: Color32,
}

/// A stage scaled into a panel: turns stage units into screen points.
struct Stage<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
}

impl Stage<'_> {
    fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(self.origin + vec2(x, y) * self.scale, vec2(width, height) * self.scale)
    }

    fn pos(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn font(&self, size: f32) -> FontId {
        theme::regular(size * self.scale)
    }

    fn strong(&self, size: f32) -> FontId {
        theme::semibold(size * self.scale)
    }

    /// A card: a filled rounded block.
    fn block(&self, x: f32, y: f32, width: f32, height: f32, fill: Color32) -> Rect {
        let rect = self.rect(x, y, width, height);
        self.painter.rect_filled(rect, CARD_RADIUS * self.scale, fill);
        rect
    }

    /// A picture card: two content colours, the lower one a hill over the upper, so it reads as a photo.
    fn picture(&self, x: f32, y: f32, width: f32, height: f32, sky: PaletteColor, ground: PaletteColor) -> Rect {
        let rect = self.block(x, y, width, height, content(sky));
        let hill = Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.62), rect.max);
        let radius = (CARD_RADIUS * self.scale) as u8;
        let corners = egui::CornerRadius { sw: radius, se: radius, ..Default::default() };
        self.painter.rect_filled(hill, corners, content(ground));
        rect
    }

    fn text(&self, x: f32, y: f32, text: &str, font: FontId, color: Color32) {
        self.painter.text(self.pos(x, y), Align2::LEFT_TOP, text, font, color);
    }

    /// A pointer in `color` with a name tag under it.
    fn cursor(&self, x: f32, y: f32, color: Color32, name: &str) {
        let tip = self.pos(x, y);
        let size = 20.0 * self.scale;
        let arrow = Rect::from_min_size(tip, egui::Vec2::splat(size));
        icons::paint(self.painter, arrow, Icon::Cursor, color);
        let font = theme::medium(12.0 * self.scale);
        let galley = self.painter.layout_no_wrap(name.to_owned(), font, Color32::WHITE);
        let pad = vec2(8.0, 3.0) * self.scale;
        let tag = Rect::from_min_size(pos2(tip.x + size * 0.6, arrow.bottom()), galley.size() + pad * 2.0);
        self.painter.rect_filled(tag, tag.height() / 2.0, color);
        self.painter.galley(tag.min + pad, galley, ink_on(color));
    }
}

/// A palette colour as the open theme shows content in it.
fn content(color: PaletteColor) -> Color32 {
    let entry = color.entry();
    let fill = match theme::mode() {
        theme::ThemeMode::Light => entry.light,
        theme::ThemeMode::Dark => entry.dark,
    };
    // Pulled a quarter of the way to the panel, so the pictures sit back behind the step's text.
    theme::color(fill, 1.0).lerp_to_gamma(theme::bg_panel(), 0.25)
}

/// Black or white, whichever reads better on `fill`.
fn ink_on(fill: Color32) -> Color32 {
    if theme::contrast_ratio(Color32::BLACK, fill) >= theme::contrast_ratio(Color32::WHITE, fill) {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// Paints the preview of `step` inside `panel`.
pub(super) fn paint(painter: &Painter, panel: Rect, step: Step, start: StartChoice, seen: &Seen) {
    let room = panel.shrink(STAGE_MARGIN);
    let scale = (room.width() / STAGE.x).min(room.height() / STAGE.y).clamp(0.3, 1.2);
    let origin = room.center() - STAGE * scale / 2.0;
    let stage = Stage { painter, origin, scale };
    match step {
        Step::Welcome => board(&stage),
        Step::Profile => profile(&stage, seen),
        Step::Modes => modes(&stage),
        Step::Agent => agent(&stage),
        Step::Start => start_picture(&stage, start),
    }
}

/// O-01: a mood board with a story under it and a Motion frame card.
fn board(stage: &Stage<'_>) {
    stage.picture(0.0, 0.0, 272.0, 352.0, PaletteColor::Mist, PaletteColor::Green);
    stage.picture(296.0, 0.0, 168.0, 200.0, PaletteColor::Charcoal, PaletteColor::Orange);
    note(stage, 488.0, 0.0, 152.0, "A lantern in the fog. Cozy, never gory.");
    stage.picture(296.0, 224.0, 344.0, 208.0, PaletteColor::Brown, PaletteColor::Orange);
    let swatches =
        [PaletteColor::Charcoal, PaletteColor::Green, PaletteColor::Brown, PaletteColor::Yellow, PaletteColor::Paper];
    for (index, swatch) in swatches.into_iter().enumerate() {
        let x = index as f32 * 54.4;
        stage.painter.rect_filled(stage.rect(x, 376.0, 54.4, 56.0), 0.0, content(swatch));
    }
    stage.text(0.0, 480.0, tr("Trailer story"), stage.strong(20.0), theme::text_primary());
    stage.picture(0.0, 524.0, 184.0, 120.0, PaletteColor::Charcoal, PaletteColor::Brown);
    stage.picture(240.0, 524.0, 184.0, 120.0, PaletteColor::Grey, PaletteColor::Teal);
    let link = Stroke::new(1.5 * stage.scale, theme::text_tertiary());
    stage.painter.line_segment([stage.pos(184.0, 584.0), stage.pos(240.0, 584.0)], link);
    frame_card(stage, 456.0, 480.0);
}

/// A note card in the yellow of notes.
fn note(stage: &Stage<'_>, x: f32, y: f32, width: f32, text: &str) {
    let fill = content(PaletteColor::Yellow);
    let wrap_width = (width - 24.0) * stage.scale;
    let galley = stage.painter.layout(tr(text).to_owned(), stage.font(13.0), Color32::BLACK, wrap_width);
    let height = galley.size().y / stage.scale + 24.0;
    let rect = stage.block(x, y, width, height, fill);
    let ink = ink_on(fill);
    stage.painter.galley(rect.min + vec2(12.0, 12.0) * stage.scale, galley, ink);
}

/// The Draft card of a Motion composition: a dark thumbnail with a play mark, its name and length.
fn frame_card(stage: &Stage<'_>, x: f32, y: f32) {
    let card = stage.rect(x, y, 184.0, 140.0);
    stage.painter.rect_filled(card, 8.0 * stage.scale, theme::bg_panel());
    stage.painter.rect_stroke(card, 8.0 * stage.scale, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    let thumb = stage.block(x + 8.0, y + 8.0, 168.0, 96.0, content(PaletteColor::Charcoal));
    let play = Rect::from_center_size(thumb.center(), egui::Vec2::splat(24.0 * stage.scale));
    icons::paint(stage.painter, play, Icon::Play, Color32::WHITE);
    stage.text(x + 8.0, y + 114.0, "Hero", stage.font(12.0), theme::text_primary());
    let time = stage.pos(x + 176.0, y + 114.0);
    stage.painter.text(time, Align2::RIGHT_TOP, "0:06", stage.font(12.0), theme::text_secondary());
}

/// O-02: your cursor with your name over a board, next to an agent's.
fn profile(stage: &Stage<'_>, seen: &Seen) {
    stage.picture(40.0, 140.0, 300.0, 220.0, PaletteColor::Mist, PaletteColor::Green);
    let note_rect = stage.block(364.0, 140.0, 196.0, 84.0, theme::bg_panel());
    let edge = Stroke::new(1.0, theme::border());
    stage.painter.rect_stroke(note_rect, CARD_RADIUS * stage.scale, edge, StrokeKind::Inside);
    stage.text(376.0, 152.0, tr("Opening shot: the lantern"), stage.font(13.0), theme::text_primary());
    stage.text(376.0, 170.0, tr("swings into frame."), stage.font(13.0), theme::text_primary());
    let author = crate::i18n::trf("Added by {}", &[&seen.name]);
    stage.text(376.0, 196.0, &author, stage.font(11.0), theme::text_secondary());
    stage.cursor(290.0, 330.0, seen.color, &seen.name);
    stage.cursor(470.0, 430.0, agent_color(), "Kiro · adding 6 images");
    let caption = tr("This is how others see you on a shared board.");
    stage.text(40.0, 620.0, caption, stage.font(13.0), theme::text_secondary());
}

/// The agent's colour in the pictures: the person colours' teal.
fn agent_color() -> Color32 {
    crate::widgets::person_color(2)
}

/// O-03: one tile per mode.
fn modes(stage: &Stage<'_>) {
    let tiles = [
        ("Draft · Mood board", theme::mode_draft()),
        ("Design · Landing page", theme::mode_design()),
        ("Motion · Hero", theme::mode_motion()),
    ];
    for (index, (title, color)) in tiles.into_iter().enumerate() {
        let top = index as f32 * 236.0;
        let tile = stage.rect(0.0, top, 640.0, 220.0);
        stage.painter.rect_filled(tile, 12.0 * stage.scale, theme::bg_canvas());
        stage.painter.circle_filled(stage.pos(20.0, top + 22.0), 4.0 * stage.scale, color);
        stage.text(32.0, top + 14.0, tr(title), theme::medium(12.0 * stage.scale), theme::text_primary());
        let art_top = top + 44.0;
        match index {
            0 => {
                stage.picture(16.0, art_top, 180.0, 160.0, PaletteColor::Mist, PaletteColor::Green);
                stage.picture(208.0, art_top, 180.0, 160.0, PaletteColor::Charcoal, PaletteColor::Orange);
                stage.picture(400.0, art_top, 100.0, 160.0, PaletteColor::Brown, PaletteColor::Orange);
                note(stage, 512.0, art_top, 112.0, "Cozy, never gory.");
            }
            1 => landing(stage, art_top),
            _ => timeline(stage, art_top),
        }
    }
}

/// A landing page in miniature: a nav, a title, two lines, a button and a picture.
fn landing(stage: &Stage<'_>, top: f32) {
    let page = content(PaletteColor::Charcoal);
    stage.block(16.0, top, 608.0, 160.0, page);
    let light = content(PaletteColor::Paper);
    stage.block(32.0, top + 14.0, 56.0, 8.0, light);
    for index in 0..3 {
        stage.block(500.0 + index as f32 * 40.0, top + 15.0, 28.0, 6.0, light.gamma_multiply(0.5));
    }
    stage.text(32.0, top + 44.0, "Hollow Pines", stage.strong(26.0), content(PaletteColor::Yellow));
    stage.block(32.0, top + 86.0, 180.0, 6.0, light.gamma_multiply(0.6));
    stage.block(32.0, top + 100.0, 140.0, 6.0, light.gamma_multiply(0.6));
    stage.block(32.0, top + 120.0, 72.0, 20.0, content(PaletteColor::Yellow));
    stage.picture(384.0, top + 36.0, 224.0, 112.0, PaletteColor::Grey, PaletteColor::Green);
}

/// A Motion timeline in miniature: four layers with their bars.
fn timeline(stage: &Stage<'_>, top: f32) {
    let layers = [
        ("Lantern glow", 0.0, 0.55, PaletteColor::Orange),
        ("Title", 0.2, 0.75, PaletteColor::Green),
        ("Skyline trim", 0.1, 0.9, PaletteColor::Purple),
        ("Fog", 0.0, 1.0, PaletteColor::Teal),
    ];
    for (index, (name, start, end, color)) in layers.into_iter().enumerate() {
        let y = top + 8.0 + index as f32 * 38.0;
        stage.text(16.0, y + 4.0, name, stage.font(11.0), theme::text_secondary());
        let bar = stage.rect(128.0 + start * 480.0, y, (end - start) * 480.0, 24.0);
        stage.painter.rect_filled(bar, 0.0, content(color));
    }
}

/// O-04: an agent placing pictures on a board, its note and the Undo turn toast.
fn agent(stage: &Stage<'_>) {
    stage.picture(40.0, 60.0, 240.0, 300.0, PaletteColor::Mist, PaletteColor::Green);
    stage.picture(304.0, 60.0, 200.0, 140.0, PaletteColor::Charcoal, PaletteColor::Red);
    stage.picture(304.0, 220.0, 200.0, 140.0, PaletteColor::Grey, PaletteColor::Brown);
    let arriving = stage.rect(528.0, 60.0, 112.0, 140.0);
    stage.painter.rect_filled(arriving, CARD_RADIUS * stage.scale, agent_color().gamma_multiply(0.12));
    let dash = egui::Shape::dashed_line(&rounded_outline(arriving), Stroke::new(1.5, agent_color()), 4.0, 4.0);
    stage.painter.extend(dash);
    stage.cursor(470.0, 190.0, agent_color(), "Kiro · placing 6 images");
    let fill = content(PaletteColor::Sky);
    let note_rect = stage.block(40.0, 384.0, 240.0, 96.0, fill);
    let ink = ink_on(fill);
    let text = tr("Grouped the night shots. The pumpkins could go on their own wall.");
    let galley = stage.painter.layout(text.to_owned(), stage.font(13.0), ink, 216.0 * stage.scale);
    stage.painter.galley(note_rect.min + vec2(12.0, 12.0) * stage.scale, galley, ink);
    stage.text(52.0, 456.0, "Kiro", theme::medium(11.0 * stage.scale), ink);
    toast(stage, 140.0, 620.0);
}

/// The corners of `rect`, closed, for a dashed outline.
fn rounded_outline(rect: Rect) -> Vec<Pos2> {
    vec![rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()]
}

/// The toast after an agent's turn: what it did, and Undo turn.
fn toast(stage: &Stage<'_>, x: f32, y: f32) {
    let palette = theme::palette();
    let rect = stage.rect(x, y, 380.0, 40.0);
    stage.painter.rect_filled(rect, 8.0 * stage.scale, palette.bg_tooltip);
    let icon = Rect::from_min_size(stage.pos(x + 14.0, y + 12.0), egui::Vec2::splat(16.0 * stage.scale));
    icons::paint(stage.painter, icon, Icon::Robot, palette.text_on_tooltip);
    let message = tr("Kiro added 6 images and a note");
    stage.text(x + 40.0, y + 12.0, message, stage.font(13.0), palette.text_on_tooltip);
    let action = stage.pos(x + 366.0, y + 12.0);
    stage.painter.text(action, Align2::RIGHT_TOP, tr("Undo turn"), theme::medium(13.0 * stage.scale), palette.accent);
}

/// O-05: the sample project's cover and its spaces, or what the other starts open.
fn start_picture(stage: &Stage<'_>, start: StartChoice) {
    match start {
        StartChoice::Sample => sample_cover(stage),
        StartChoice::EmptyBoard => empty_board(stage, Icon::NotePencil, "Start your idea"),
        StartChoice::ImportFiles => empty_board(stage, Icon::UploadSimple, "Drop files here"),
    }
}

/// The cover of Hollow Pines: dusk over the forest, the title and its four spaces.
fn sample_cover(stage: &Stage<'_>) {
    let cover = stage.rect(0.0, 0.0, 640.0, 700.0);
    // Dusk in both themes: the cover is a picture, not chrome.
    let top = theme::color(PaletteColor::Charcoal.entry().dark, 1.0);
    let bottom = theme::DARK.bg_canvas;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(cover.left_top(), top);
    mesh.colored_vertex(cover.right_top(), top);
    mesh.colored_vertex(cover.right_bottom(), bottom);
    mesh.colored_vertex(cover.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    stage.painter.add(egui::Shape::mesh(mesh));
    let white = Color32::WHITE;
    let soft = white.gamma_multiply(0.7);
    stage.text(40.0, 340.0, tr("Sample project"), theme::medium(12.0 * stage.scale), soft);
    stage.text(40.0, 364.0, "Hollow Pines", stage.strong(44.0), white);
    let spaces = [
        ("Mood board", "Draft", theme::DARK.mode_draft),
        ("Trailer story", "Draft", theme::DARK.mode_draft),
        ("Website", "Design", theme::DARK.mode_design),
        ("Hero animation", "Motion", theme::DARK.mode_motion),
    ];
    for (index, (space, mode, color)) in spaces.into_iter().enumerate() {
        let y = 440.0 + index as f32 * 48.0;
        let rule = Stroke::new(1.0, white.gamma_multiply(0.15));
        stage.painter.line_segment([stage.pos(40.0, y), stage.pos(600.0, y)], rule);
        stage.painter.circle_filled(stage.pos(44.0, y + 24.0), 4.0 * stage.scale, color);
        stage.text(60.0, y + 15.0, tr(space), stage.font(14.0), white);
        stage.painter.text(stage.pos(600.0, y + 16.0), Align2::RIGHT_TOP, mode, stage.font(13.0), soft);
    }
}

/// An empty board with the dot grid and one line in the middle.
fn empty_board(stage: &Stage<'_>, icon: Icon, line: &str) {
    let board = stage.rect(0.0, 0.0, 640.0, 700.0);
    stage.painter.rect_filled(board, 12.0 * stage.scale, theme::bg_canvas());
    let step = 24.0 * stage.scale;
    let dot = theme::bg_canvas_dot();
    let mut y = board.top() + step;
    while y < board.bottom() {
        let mut x = board.left() + step;
        while x < board.right() {
            stage.painter.circle_filled(pos2(x, y), 1.0, dot);
            x += step;
        }
        y += step;
    }
    let center = board.center();
    let icon_center = center - vec2(0.0, 20.0 * stage.scale);
    let icon_rect = Rect::from_center_size(icon_center, egui::Vec2::splat(32.0 * stage.scale));
    icons::paint(stage.painter, icon_rect, icon, theme::icon_secondary());
    let text_pos = center + vec2(0.0, 16.0 * stage.scale);
    stage.painter.text(text_pos, Align2::CENTER_TOP, tr(line), stage.strong(16.0), theme::text_primary());
}
