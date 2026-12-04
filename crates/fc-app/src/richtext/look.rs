//! How rich text looks: sizes and spacing per block style, and the egui text format of each run.
//!
//! Every size is in world units for a body size of [`REFERENCE_BODY`], and scales with the card's font size and
//! with the zoom (AGENTS.md card-text gotcha: world units in, `× scale` at layout). The values sit on the 4 px grid
//! at the reference size.

use crate::theme;
use eframe::egui::{Color32, FontFamily, FontId, Stroke, TextFormat};
use fc_core::Rgba;
use fc_core::color::ColorRef;
use fc_core::project_info::{Label, ProjectColor};
use fc_core::richtext::SpanStyle;
use fc_core::richtext::inline::{Run, RunRole};
use fc_core::richtext::lines::LineKind;
use fc_core::color::palette::{self, Theme};
use fc_core::richtext::{CalloutTone, HeadingLevel, TextSize};
use fc_core::typography::{TextAlign, TextCase};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The body size every other size here is relative to (world units).
pub const REFERENCE_BODY: f32 = 14.0;

// ponytail: the type scale and spacing below are my call (v3 shows only body notes); review with the design pass.
/// Space above a heading that follows other text.
pub const HEADING_GAP: f32 = 8.0;
/// Padding inside code and callout boxes.
pub const BOX_PADDING: f32 = 8.0;
/// Space between a box (code, callout, table) and the text around it.
pub const BOX_GAP: f32 = 4.0;
/// Width of one indent level.
pub const INDENT_STEP: f32 = 20.0;
/// Room left of a list item's text for its bullet, number or checkbox.
pub const LIST_GUTTER: f32 = 20.0;
/// Room left of a quote's text for its bar.
pub const QUOTE_GUTTER: f32 = 16.0;
pub const QUOTE_BAR_WIDTH: f32 = 3.0;
/// The quote bar is the muted text colour at this opacity (`border/strong` on a white card).
pub const QUOTE_BAR_STRENGTH: f32 = 0.5;
/// Width of the coloured bar on a callout's left edge.
pub const CALLOUT_BAR_WIDTH: f32 = 3.0;
pub const CHECKBOX_SIZE: f32 = 12.0;
pub const BULLET_RADIUS: f32 = 2.5;
/// Room left of a toggle's summary for its arrow; also the indent of the toggle's content.
pub const TOGGLE_GUTTER: f32 = 20.0;
pub const TABLE_CELL_PADDING: f32 = 8.0;
pub const BOX_CORNER: f32 = 6.0;
/// A video's poster in a document: 16:9, as wide as the text area up to this height (reference units), with a small
/// gap above its caption.
pub const VIDEO_MAX_HEIGHT: f32 = 240.0;
pub const VIDEO_ASPECT: f32 = 16.0 / 9.0;
pub const VIDEO_GAP: f32 = 4.0;

/// Font size of markup the editor hides (screen points, not scaled). Small enough that a hidden marker takes no
/// visible room, big enough that the font code keeps a real glyph for the caret to step over.
pub const HIDDEN_FONT_SIZE: f32 = 0.01;

/// How far a callout's fill moves from its tone colour toward the background (1 = the background).
const CALLOUT_TINT: f32 = 0.85;
/// How much of a label's colour tints the chip behind its `#tag` (the same share as the label chips of a card's
/// footer, `organise::badges`).
const TAG_TINT: f32 = 0.25;

/// The look of one rich text: its body size, weight and colours. Part of the layout cache key.
#[derive(Clone, Debug, PartialEq)]
pub struct RichLook {
    /// Body text size in world units.
    pub font_size: f32,
    /// Weight of body text: regular in notes, semibold in headings (DR5.2).
    pub body_weight: Weight,
    pub text_color: Color32,
    /// What the text sits on. Coloured and highlighted text is adjusted to stay ≥ 4.5:1 on it.
    pub background: Color32,
    pub theme: Theme,
    /// `#word` shows as a tag (DR6.10, a project setting); otherwise it is plain text.
    pub shows_hashtags: bool,
    /// The project's labels, whose colour a `#tag` of the same name is drawn in (DR6.10). Empty while tags are not
    /// shown. Shared, like `project_colors`.
    pub tag_labels: Arc<[TagLabel]>,
    /// The project's colours, which `project-<id>` text colours and highlights resolve against. Shared, so a look
    /// is cheap to clone for every card.
    pub project_colors: Arc<[ProjectColor]>,
    /// A Design text label's settings (font, spacing, alignment, case, truncation). `None` everywhere else.
    pub typesetting: Option<Typesetting>,
    /// The text is a document (a page): a line that is only `![caption](video address)` keeps a poster box. In notes,
    /// line labels and tasks that line is an ordinary paragraph.
    pub is_document: bool,
}

/// A project label a `#tag` can take its colour from (DR6.10).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TagLabel {
    /// The label's name without spaces around it. A tag matches it whatever the case.
    pub name: String,
    pub color: ColorRef,
}

impl TagLabel {
    pub fn of(label: &Label) -> Self {
        TagLabel { name: label.name.trim().to_owned(), color: label.color }
    }

    /// Whether this is `label` as it is now, so a shared list is only rebuilt when a label changes.
    pub fn is_of(&self, label: &Label) -> bool {
        self.name == label.name.trim() && self.color == label.color
    }

    /// Whether `tag` (the name after a `#`) names this label, ignoring case and spaces around it.
    fn is_named(&self, tag: &str) -> bool {
        self.name.to_lowercase() == tag.trim().to_lowercase()
    }
}

/// The egui families a label's text draws with: its family at its weight, and the bolder face for bold spans.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontFaces {
    pub regular: FontFamily,
    pub bold: FontFamily,
}

/// How a Design text label sets its text (`fc_core::typography`), in the terms the layout uses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typesetting {
    /// The label's own faces; `None` draws the app font at the look's weight.
    pub faces: Option<FontFaces>,
    /// The faces of the other families spans of the text set for themselves (E12.1), by family name. A family whose
    /// faces aren't ready yet is missing, and its spans draw in the label's own face.
    pub span_faces: Vec<(String, FontFaces)>,
    /// Line height as a multiple of the font size; `None` keeps the block style's.
    pub line_height: Option<f32>,
    /// Extra room between letters as a multiple of the font size.
    pub letter_spacing: f32,
    /// Extra room above every paragraph but the first (world units).
    pub paragraph_spacing: f32,
    pub align: TextAlign,
    pub case: TextCase,
    /// Slant the glyphs (egui's synthetic italic; the families above are upright faces).
    pub is_italic: bool,
    /// Keep at most this many rows on the card, the last ending in "…".
    pub max_lines: Option<u32>,
}

impl Hash for Typesetting {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.faces.hash(state);
        self.span_faces.hash(state);
        self.line_height.map(f32::to_bits).hash(state);
        self.letter_spacing.to_bits().hash(state);
        self.paragraph_spacing.to_bits().hash(state);
        self.align.hash(state);
        self.case.hash(state);
        self.is_italic.hash(state);
        self.max_lines.hash(state);
    }
}

impl Default for RichLook {
    fn default() -> Self {
        RichLook {
            font_size: REFERENCE_BODY,
            body_weight: Weight::Regular,
            text_color: theme::text_primary(),
            background: theme::bg_panel(),
            // Palette colours (text colours, highlights) resolve for the app's light or dark mode.
            theme: content_theme(),
            shows_hashtags: false,
            tag_labels: Arc::from(Vec::new()),
            project_colors: Arc::from(Vec::new()),
            typesetting: None,
            is_document: false,
        }
    }
}

impl Hash for RichLook {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.font_size.to_bits().hash(state);
        self.body_weight.hash(state);
        self.text_color.hash(state);
        self.background.hash(state);
        self.theme.hash(state);
        self.shows_hashtags.hash(state);
        self.tag_labels.hash(state);
        for color in self.project_colors.iter() {
            color.id.0.hash(state);
            color.value.hash(state);
        }
        self.typesetting.hash(state);
        self.is_document.hash(state);
    }
}

impl RichLook {
    /// World units for a reference size, at this look's body size.
    pub fn world(&self, reference: f32) -> f32 {
        reference * self.font_size / REFERENCE_BODY
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Mono,
}

/// Size, line height (both at the reference body size), weight and colour of a line's text.
#[derive(Clone, Copy)]
pub struct LineMetrics {
    pub size: f32,
    pub line_height: f32,
    pub weight: Weight,
    pub color: Color32,
}

pub fn line_metrics(kind: LineKind, look: &RichLook) -> LineMetrics {
    let body = LineMetrics { size: 14.0, line_height: 20.0, weight: look.body_weight, color: look.text_color };
    match kind {
        LineKind::Heading(level) => {
            let (size, line_height) = match level {
                HeadingLevel::One => (22.0, 28.0),
                HeadingLevel::Two => (18.0, 24.0),
                HeadingLevel::Three => (16.0, 24.0),
            };
            LineMetrics { size, line_height, weight: Weight::Semibold, ..body }
        }
        LineKind::Paragraph(TextSize::Small) => LineMetrics { size: 12.0, line_height: 16.0, ..body },
        LineKind::Quote => LineMetrics { color: muted(look), ..body },
        LineKind::Check { is_checked: true, .. } => LineMetrics { color: muted(look), ..body },
        LineKind::ToggleStart { .. } if look.body_weight == Weight::Regular => {
            LineMetrics { weight: Weight::Medium, ..body }
        }
        LineKind::CodeLine | LineKind::CodeFence { .. } => LineMetrics { size: 13.0, weight: Weight::Mono, ..body },
        LineKind::TableHeader => LineMetrics { weight: Weight::Semibold, ..body },
        // A video's line is its caption, under the poster.
        LineKind::Video => LineMetrics { size: 12.0, line_height: 16.0, color: muted(look), ..body },
        LineKind::Paragraph(TextSize::Body)
        | LineKind::ToggleStart { .. }
        | LineKind::Callout(_)
        | LineKind::Bullet(_)
        | LineKind::Numbered(_)
        | LineKind::Check { is_checked: false, .. }
        | LineKind::Divider
        | LineKind::ToggleEnd
        | LineKind::TableDelimiter
        | LineKind::TableRow => body,
    }
}

pub fn font(weight: Weight, size: f32) -> FontId {
    match weight {
        Weight::Regular => theme::regular(size),
        Weight::Medium => theme::medium(size),
        Weight::Semibold => theme::semibold(size),
        Weight::Mono => theme::mono(size),
    }
}

/// Converts a core colour to egui.
pub fn color32(rgba: Rgba) -> Color32 {
    theme::color(rgba, 1.0)
}

fn rgba(color: Color32) -> Rgba {
    Rgba::rgb(color.r(), color.g(), color.b())
}

/// `color` moved toward black or white until it reads at ≥ 4.5:1 on `background`.
pub fn readable(color: Color32, background: Color32) -> Color32 {
    color32(palette::readable(rgba(color), rgba(background)))
}

/// The palette theme for content colours (notes, walls, lines, highlights), from the app's light or dark mode.
pub fn content_theme() -> Theme {
    match theme::mode() {
        theme::ThemeMode::Light => Theme::Light,
        theme::ThemeMode::Dark => Theme::Dark,
    }
}

/// Muted text for this look (quotes, done tasks, list numbers, revealed markers): `text/secondary` when the text
/// is the theme's own ink, otherwise the ink faded toward the background, kept at 4.5:1 on it. A white note's muted
/// text is the theme's grey; a teal note's is a lighter white, never a grey that disappears on teal.
pub fn muted(look: &RichLook) -> Color32 {
    if look.text_color == theme::text_primary() {
        return theme::text_secondary();
    }
    let background = rgba(look.background);
    let faded = palette::mix(rgba(look.text_color), background, MUTED_FADE);
    color32(palette::readable(faded, background))
}

/// How far muted text on a coloured card moves from the text colour toward the background.
const MUTED_FADE: f32 = 0.3;

/// A callout's fill and its bar colour.
pub fn callout_colors(tone: CalloutTone, look: &RichLook) -> (Color32, Color32) {
    let color = match tone {
        CalloutTone::Info => palette::PaletteColor::Blue,
        CalloutTone::Warning => palette::PaletteColor::Yellow,
        CalloutTone::Success => palette::PaletteColor::Green,
        CalloutTone::Error => palette::PaletteColor::Red,
    };
    let fill = color.fill(look.theme);
    let tinted = palette::mix(fill, rgba(look.background), CALLOUT_TINT);
    (color32(tinted), color32(fill))
}

/// The format a hidden marker gets: tiny and transparent.
pub fn hidden_format() -> TextFormat {
    let font_id = FontId::new(HIDDEN_FONT_SIZE, FontFamily::Proportional);
    TextFormat { font_id, color: Color32::TRANSPARENT, ..Default::default() }
}

/// Everything [`run_format`] needs about the line and the zoom.
pub struct FormatContext<'a> {
    pub look: &'a RichLook,
    pub metrics: LineMetrics,
    /// Screen points per world unit.
    pub scale: f32,
}

impl FormatContext<'_> {
    fn points(&self, reference: f32) -> f32 {
        self.look.world(reference) * self.scale
    }

    /// The line's plain format (also used for revealed markers, in a muted colour). A Design label's own font,
    /// line height and letter spacing apply here, so every run of the line gets them.
    pub fn base(&self) -> TextFormat {
        let size = self.points(self.metrics.size);
        let mut format = TextFormat {
            font_id: font(self.metrics.weight, size),
            color: self.metrics.color,
            line_height: Some(self.points(self.metrics.line_height)),
            ..Default::default()
        };
        let Some(typesetting) = &self.look.typesetting else { return format };
        if let Some(faces) = typesetting.faces.as_ref().filter(|_| self.metrics.weight != Weight::Mono) {
            format.font_id = FontId::new(size, faces.regular.clone());
        }
        if let Some(line_height) = typesetting.line_height {
            format.line_height = Some(size * line_height);
        }
        format.extra_letter_spacing = size * typesetting.letter_spacing;
        format.italics = typesetting.is_italic;
        format
    }

    /// The line height a row starts with (layout points): the label's own when it sets one.
    pub fn row_height(&self) -> f32 {
        let size = self.points(self.metrics.size);
        match self.look.typesetting.as_ref().and_then(|typesetting| typesetting.line_height) {
            Some(line_height) => size * line_height,
            None => self.points(self.metrics.line_height),
        }
    }

    /// A marker shown because the caret is in it: the line's font, muted.
    pub fn revealed_marker(&self) -> TextFormat {
        TextFormat { color: muted(self.look), ..self.base() }
    }
}

/// The chip a `#tag` is drawn on when the project has a label of that name (DR6.10): the label's colour tinted onto
/// what the text sits on, and the label's colour moved until it reads at 4.5:1 on that tint. `None`: no such label.
fn tag_chip_colors(look: &RichLook, tag: &str) -> Option<(Color32, Color32)> {
    let label = look.tag_labels.iter().find(|label| label.is_named(tag))?;
    let ink = label.color.fill(look.theme, &look.project_colors);
    let fill = palette::mix(rgba(look.background), ink, TAG_TINT);
    Some((color32(fill), color32(palette::readable(ink, fill))))
}

/// The format of a content run (text, code, mention, hashtag). Markers are formatted by the caller. `source` is the
/// text the run's ranges point into.
pub fn run_format(context: &FormatContext, run: &Run, source: &str) -> TextFormat {
    let look = context.look;
    let mut format = context.base();
    let style = &run.style;
    let highlight =
        style.highlight.map(|color| color32(palette::highlight_fill(color, look.theme, &look.project_colors)));
    // What the run's text sits on, which its colour is made readable against: a highlight, a tag's chip or the card.
    let mut background = highlight.unwrap_or(look.background);
    if let Some(color) = style.color {
        format.color = color32(color.fill(look.theme, &look.project_colors));
    }
    match &run.role {
        RunRole::Code => {
            format.font_id = theme::mono(context.points(context.metrics.size * 0.93));
            format.background = theme::bg_hover();
        }
        RunRole::Mention { .. } => {
            format.color = theme::accent();
            format.background = theme::accent_subtle();
        }
        RunRole::Hashtag { name } if look.shows_hashtags => {
            format.color = muted(look);
            format.font_id = font(Weight::Medium, format.font_id.size);
            let chip = source.get(name.clone()).and_then(|tag| tag_chip_colors(look, tag));
            if let Some((fill, ink)) = chip {
                format.color = ink;
                format.background = fill;
                background = highlight.unwrap_or(fill);
            }
        }
        RunRole::Hashtag { .. } | RunRole::Text | RunRole::Marker { .. } => {}
    }
    if style.link.is_some() {
        format.color = theme::accent();
    }
    if run.role != RunRole::Code {
        apply_span_font(context, style, &mut format);
    }
    format.italics |= style.is_italic;
    if let Some(fill) = highlight {
        format.background = fill;
    }
    format.color = readable(format.color, background);
    let stroke = Stroke::new(context.points(1.0).max(1.0), format.color);
    if style.is_underlined || style.link.is_some() {
        format.underline = stroke;
    }
    if style.is_struck {
        format.strikethrough = stroke;
    }
    format
}

/// Weights from this one up draw in the bold face; the app bundles Regular, Medium and SemiBold, so SemiBold is the
/// heaviest it can show (as in `canvas::cards::text::weight_of`).
const BOLD_FROM_WEIGHT: u16 = 600;
/// Weights from this one up (and under [`BOLD_FROM_WEIGHT`]) draw in Medium when the label has no faces of its own.
const MEDIUM_FROM_WEIGHT: u16 = 451;

/// A span's own size, weight, family and letter spacing (E3.3, E12.1) on top of the line's format: `size=…` sets the
/// text size and scales the line height with it, `**bold**` and `weight=…` pick the bold or regular face, `family=…`
/// the face of another family and `spacing=…` the room after each letter. Code and monospace lines keep theirs.
fn apply_span_font(context: &FormatContext, style: &SpanStyle, format: &mut TextFormat) {
    if let Some(size) = style.font_size {
        // A span's size is absolute, in world units like a label's own font size.
        let old_size = format.font_id.size.max(f32::EPSILON);
        let points = f32::from(size) * context.scale;
        let line_ratio = format.line_height.map_or(1.0, |height| height / old_size);
        format.font_id.size = points;
        format.line_height = Some(points * line_ratio);
        format.extra_letter_spacing *= points / old_size;
    }
    if let Some(percent) = style.letter_spacing {
        format.extra_letter_spacing = f32::from(percent) / 100.0 * format.font_id.size;
    }
    if context.metrics.weight == Weight::Mono {
        return;
    }
    let typesetting = context.look.typesetting.as_ref();
    let own_faces = style.font_family.as_deref().and_then(|family| {
        let known = typesetting?.span_faces.iter().find(|(name, _)| name.eq_ignore_ascii_case(family));
        known.map(|(_, faces)| faces)
    });
    // A span that only changes the family draws the regular face of that family (weight 0 picks it below).
    let Some(weight) = style.effective_weight().or(own_faces.map(|_| 0)) else { return };
    let faces = own_faces.or_else(|| typesetting.and_then(|typesetting| typesetting.faces.as_ref()));
    let size = format.font_id.size;
    format.font_id = match (faces, weight) {
        (Some(faces), BOLD_FROM_WEIGHT..) => FontId::new(size, faces.bold.clone()),
        (Some(faces), _) => FontId::new(size, faces.regular.clone()),
        (None, BOLD_FROM_WEIGHT..) => theme::semibold(size),
        (None, MEDIUM_FROM_WEIGHT..) => theme::medium(size),
        (None, _) => theme::regular(size),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::richtext::layout::{LayoutParams, Mode, layout};
    use fc_core::color::palette::{PaletteColor, contrast};

    /// The format of the section of `source`'s layout that reads `section_text`.
    fn format_of(look: &RichLook, source: &str, section_text: &str) -> TextFormat {
        let ctx = eframe::egui::Context::default();
        theme::apply(&ctx);
        ctx.run_ui(eframe::egui::RawInput::default(), |_| {}).textures_delta.clear();
        let mut found = None;
        let mut output = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
            let params = LayoutParams { width: 400.0, scale: 1.0, look: look.clone() };
            let laid_out = layout(ui.ctx(), source, &params, Mode::Display);
            let job = &laid_out.galley.job;
            let text_of = |section: &eframe::egui::text::LayoutSection| {
                &job.text[section.byte_range.start.0..section.byte_range.end.0]
            };
            let section = job.sections.iter().find(|section| text_of(section) == section_text);
            found = section.map(|section| section.format.clone());
        });
        output.textures_delta.clear();
        found.unwrap_or_else(|| panic!("no section {section_text:?} in the layout of {source:?}"))
    }

    fn tags_look(labels: Vec<TagLabel>) -> RichLook {
        let tag_labels: Arc<[TagLabel]> = labels.into();
        RichLook { shows_hashtags: true, tag_labels, ..RichLook::default() }
    }

    fn label(name: &str, color: PaletteColor) -> TagLabel {
        let color = ColorRef::Palette { name: color };
        TagLabel::of(&Label { id: fc_core::ids::LabelId(1), name: name.to_owned(), color })
    }

    #[test]
    fn a_tag_with_a_label_is_drawn_on_a_chip_of_the_labels_colour_that_reads_at_4_5_to_1() {
        let look = tags_look(vec![label("Mood", PaletteColor::Red)]);
        let tag = format_of(&look, "fog #mood here", "#mood");
        assert_ne!(tag.background, Color32::TRANSPARENT, "a chip behind the tag");
        let ratio = contrast(rgba(tag.color), rgba(tag.background));
        assert!(ratio >= 4.5, "tag text {:?} on its chip {:?} is {ratio}:1", tag.color, tag.background);
        let plain = format_of(&look, "fog #mood here", "fog ");
        assert_eq!(plain.background, Color32::TRANSPARENT, "only the tag has a chip");
    }

    #[test]
    fn a_tag_matches_its_label_whatever_the_case_and_a_tag_without_one_stays_plain() {
        let look = tags_look(vec![label("  Mood board ", PaletteColor::Blue)]);
        let upper = format_of(&look, "#{MOOD BOARD}", "#{MOOD BOARD}");
        assert_ne!(upper.background, Color32::TRANSPARENT);
        let unknown = format_of(&look, "a #other tag", "#other");
        assert_eq!(unknown.background, Color32::TRANSPARENT, "no label named other: the muted tag look");
    }

    #[test]
    fn labels_colour_tags_only_while_the_project_shows_tags_and_follow_the_theme() {
        let mut off = tags_look(vec![label("mood", PaletteColor::Red)]);
        off.shows_hashtags = false;
        assert_eq!(format_of(&off, "#mood", "#mood").background, Color32::TRANSPARENT, "tags off: plain text");
        let light = tags_look(vec![label("mood", PaletteColor::Red)]);
        let dark = RichLook { theme: Theme::Dark, background: Color32::from_rgb(24, 24, 27), ..light.clone() };
        assert_ne!(format_of(&light, "#mood", "#mood").background, format_of(&dark, "#mood", "#mood").background);
    }

    #[test]
    fn a_layout_made_with_other_labels_is_not_taken_from_the_cache() {
        let red = tags_look(vec![label("mood", PaletteColor::Red)]);
        let green = tags_look(vec![label("mood", PaletteColor::Green)]);
        let hash = |look: &RichLook| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            look.hash(&mut hasher);
            hasher.finish()
        };
        assert_ne!(hash(&red), hash(&green), "a label's colour is part of the look's cache key");
        assert_eq!(hash(&red), hash(&red.clone()));
    }
}
