//! The note and text/heading bar (pen `eGS4e` X-03, X-09, section 6): Colour | Aa | Text style | Bold, Strike,
//! Link, List | Align | More. `is_text` is a text or heading label: its colour popover holds the text colour and the
//! highlight instead of the note's colour.
//!
//! The card is selected, not edited, so every choice applies to its whole text, as FigJam does: a text style sets
//! every line's block style, Bold wraps every line. The text changes with the same pure edits as the text toolbar
//! (`fc_core::richtext::edit`) and is stored with the card's `item_update`; colours go through `item_style`, Turn
//! into a page and Convert through `arrange_convert`, Lock and Delete through the clipboard's helpers (MCP parity).

use super::BarTarget;
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::richtext::look::color32;
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{Ui, vec2};
use fc_core::arrange::{ArrangeCommand, ConvertTarget, ItemsConvert};
use fc_core::color::ColorRef;
use fc_core::color::palette::{self, HIGHLIGHT_COLORS, PaletteColor, Theme};
use fc_core::command::{ItemStyle, ItemUpdate};
use fc_core::richtext::edit::{self, BlockStyle, ColorAttribute, InlineMark, Selection};
use fc_core::richtext::lines::{LineInfo, LineKind, lines};
use fc_core::richtext::span_edit;
use fc_core::richtext::{Align, HeadingLevel, TextSize};
use fc_core::{BoardId, Command, Id, ItemKind, Rgba};

/// Widths of the parts and popovers (pen `Bar/Note`, `Pop/*`).
const FONT_MENU_WIDTH: f32 = 44.0;
const STYLE_SELECT_WIDTH: f32 = 136.0;
const FONT_LIST_WIDTH: f32 = 116.0;
const LIST_LIST_WIDTH: f32 = 144.0;
const MORE_MENU_WIDTH: f32 = 184.0;
const SUBMENU_WIDTH: f32 = 160.0;
const LINK_FIELD_WIDTH: f32 = 240.0;

/// The note colours, in the pen's order (`Pop/Note colour`): a row of solid colours, then the soft tones. The pen
/// draws its own hues; the app's palette entries stand in for them by name (the pen's "sky" is the palette's light
/// blue, its "blue" the palette's cobalt), because a note's stored colour is a palette fill.
const NOTE_SOLIDS: [PaletteColor; 12] = [
    PaletteColor::Grey,
    PaletteColor::Charcoal,
    PaletteColor::Teal,
    PaletteColor::Green,
    PaletteColor::Brown,
    PaletteColor::Yellow,
    PaletteColor::Orange,
    PaletteColor::Red,
    PaletteColor::Pink,
    PaletteColor::Purple,
    PaletteColor::Blue,
    PaletteColor::Cobalt,
];
// ponytail: the pen's pastel row has eight dots (white plus seven tints, lavender and peach among them); the palette
// has seven soft tones, so the row shows those.
const NOTE_SOFTS: [PaletteColor; 7] = [
    PaletteColor::White,
    PaletteColor::Paper,
    PaletteColor::Mist,
    PaletteColor::Butter,
    PaletteColor::Mint,
    PaletteColor::Sky,
    PaletteColor::Blush,
];
/// The text colours after Default, in the pen's order (`Pop/Text colour`).
const TEXT_COLORS: [PaletteColor; 6] = [
    PaletteColor::Grey,
    PaletteColor::Red,
    PaletteColor::Orange,
    PaletteColor::Green,
    PaletteColor::Blue,
    PaletteColor::Purple,
];

/// The font styles of the Aa list (FigJam's four). The family each one sets on a text label.
// ponytail: Serif and Hand are my picks of Google Fonts (Lora, Caveat); the app bundles no serif or hand font, so
// they load like any font the picker adds. Review with the design pass.
const FONT_STYLES: [(&str, &str); 4] = [("Sans", ""), ("Serif", "Lora"), ("Mono", "Geist Mono"), ("Hand", "Caveat")];

/// Popover names (one open at a time, `parts::toggle_popover`).
const COLOR_POPOVER: &str = "note_color";
const FONT_POPOVER: &str = "note_font";
const STYLE_POPOVER: &str = "note_style";
const LINK_POPOVER: &str = "note_link";
const LIST_POPOVER: &str = "note_list";
const ALIGN_POPOVER: &str = "note_align";
const MORE_POPOVER: &str = "note_more";

/// The text styles of the select (X-09), from `richtext::tree`'s blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextStyle {
    Small,
    Body,
    Heading3,
    Heading2,
    Heading1,
}

const TEXT_STYLES: [TextStyle; 5] =
    [TextStyle::Small, TextStyle::Body, TextStyle::Heading3, TextStyle::Heading2, TextStyle::Heading1];

impl TextStyle {
    fn label(self) -> &'static str {
        match self {
            TextStyle::Small => "Small",
            TextStyle::Body => "Body",
            TextStyle::Heading3 => "Heading 3",
            TextStyle::Heading2 => "Heading 2",
            TextStyle::Heading1 => "Heading 1",
        }
    }

    fn block(self) -> BlockStyle {
        match self {
            TextStyle::Small => BlockStyle::Small,
            TextStyle::Body => BlockStyle::Body,
            TextStyle::Heading3 => BlockStyle::Heading(HeadingLevel::Three),
            TextStyle::Heading2 => BlockStyle::Heading(HeadingLevel::Two),
            TextStyle::Heading1 => BlockStyle::Heading(HeadingLevel::One),
        }
    }

    /// The row's label font and height in the list (`Pop/Text style`): each style previews its own size.
    fn row(self) -> (eframe::egui::FontId, f32) {
        match self {
            TextStyle::Small => (theme::medium(11.0), 24.0),
            TextStyle::Body => (theme::medium(13.0), 24.0),
            TextStyle::Heading3 => (theme::semibold(15.0), 28.0),
            TextStyle::Heading2 => (theme::semibold(18.0), 32.0),
            TextStyle::Heading1 => (theme::semibold(22.0), 36.0),
        }
    }

    /// The style a line has. Lists, quotes and callouts read as Body: they are body-sized text.
    fn of(kind: LineKind) -> TextStyle {
        match kind {
            LineKind::Paragraph(TextSize::Small) => TextStyle::Small,
            LineKind::Heading(HeadingLevel::Three) => TextStyle::Heading3,
            LineKind::Heading(HeadingLevel::Two) => TextStyle::Heading2,
            LineKind::Heading(HeadingLevel::One) => TextStyle::Heading1,
            _ => TextStyle::Body,
        }
    }
}

/// The lists of the List popover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListKind {
    Bulleted,
    Numbered,
    Checklist,
}

impl ListKind {
    const ALL: [ListKind; 3] = [ListKind::Bulleted, ListKind::Numbered, ListKind::Checklist];

    fn label(self) -> &'static str {
        match self {
            ListKind::Bulleted => "Bulleted",
            ListKind::Numbered => "Numbered",
            ListKind::Checklist => "Checklist",
        }
    }

    fn icon(self) -> Icon {
        match self {
            ListKind::Bulleted => Icon::ListBullets,
            ListKind::Numbered => Icon::ListNumbers,
            ListKind::Checklist => Icon::ListChecks,
        }
    }

    fn block(self) -> BlockStyle {
        match self {
            ListKind::Bulleted => BlockStyle::Bullet,
            ListKind::Numbered => BlockStyle::Numbered,
            ListKind::Checklist => BlockStyle::Check,
        }
    }

    fn of(kind: LineKind) -> Option<ListKind> {
        match kind {
            LineKind::Bullet(_) => Some(ListKind::Bulleted),
            LineKind::Numbered(_) => Some(ListKind::Numbered),
            LineKind::Check { .. } => Some(ListKind::Checklist),
            _ => None,
        }
    }
}

/// What the text's lines agree on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shared<T> {
    /// No line has words.
    Empty,
    All(T),
    Mixed,
}

impl<T: PartialEq + Copy> Shared<T> {
    fn of(values: impl IntoIterator<Item = T>) -> Shared<T> {
        let mut shared = Shared::Empty;
        for value in values {
            shared = match shared {
                Shared::Empty => Shared::All(value),
                Shared::All(first) if first == value => Shared::All(first),
                _ => return Shared::Mixed,
            };
        }
        shared
    }
}

/// The selected card, read once per frame.
struct Card {
    board: BoardId,
    id: Id,
    text: String,
    fill: Rgba,
    text_color: Rgba,
    default_text_color: Rgba,
    family: Option<String>,
    is_note: bool,
}

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, is_text: bool) {
    let Some(card) = card(app, target) else { return };
    if is_text {
        text_color_group(app, ui, target, &card);
    } else {
        note_color_group(app, ui, target, &card);
    }
    parts::divider(ui);
    font_group(app, ui, target, &card);
    parts::divider(ui);
    style_group(app, ui, target, &card);
    parts::divider(ui);
    format_group(app, ui, target, &card);
    parts::divider(ui);
    align_group(app, ui, target, &card);
    parts::divider(ui);
    more_group(app, ui, target, &card);
}

fn card(app: &FrankApp, target: &BarTarget) -> Option<Card> {
    let id = *target.items.first()?;
    let item = app.doc.item(id)?;
    let (text, is_note) = match &item.kind {
        ItemKind::Note { text } => (text.clone(), true),
        ItemKind::Text { text, .. } => (text.clone(), false),
        _ => return None,
    };
    Some(Card {
        board: target.board,
        id,
        text,
        fill: item.style.fill,
        text_color: item.style.text_color,
        default_text_color: item.kind.default_style().text_color,
        family: item.typeface.as_ref().and_then(|typeface| typeface.family.clone()),
        is_note,
    })
}

// ------------------------------------------------------------------ colour

/// A note's colour: the swatch, and the palette of solid and soft colours plus a custom colour.
fn note_color_group(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let state = parts::state_for(ui.ctx(), COLOR_POPOVER, ButtonState::Rest);
    let anchor = parts::color(ui, Some(color32(card.fill)), "Colour", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), COLOR_POPOVER);
    }
    let mut picked = None;
    parts::popover(ui, COLOR_POPOVER, &anchor, target.is_below, |ui| {
        let is_palette = NOTE_SOLIDS.iter().chain(&NOTE_SOFTS).any(|color| color.fill(Theme::Light) == card.fill);
        for (index, row) in [&NOTE_SOLIDS[..], &NOTE_SOFTS[..]].into_iter().enumerate() {
            ui.horizontal(|ui| {
                for color in row {
                    let fill = color.fill(Theme::Light);
                    if parts::color_dot(ui, color32(fill), fill == card.fill, &parts::color_name(color.name())).clicked() {
                        picked = Some(fill);
                    }
                }
                if index == 1 {
                    custom_dot(ui, COLOR_POPOVER, !is_palette);
                }
            });
        }
        picked = picked.or(custom_field(ui, COLOR_POPOVER, card.fill));
    });
    if let Some(fill) = picked {
        emit_style(app, ItemStyle { fill: Some(fill), ..style(card) });
    }
}

/// A label's text colour and highlight (`Pop/Text colour`): Default, six colours and a custom one, then No
/// highlight and six highlights.
fn text_color_group(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let state = parts::state_for(ui.ctx(), COLOR_POPOVER, ButtonState::Rest);
    let anchor = parts::color(ui, Some(color32(card.text_color)), "Text colour", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), COLOR_POPOVER);
    }
    let mut text_color = None;
    let mut highlight = None;
    parts::popover(ui, COLOR_POPOVER, &anchor, target.is_below, |ui| {
        let colors: Vec<(String, Rgba)> = std::iter::once(("Default".to_owned(), card.default_text_color))
            .chain(TEXT_COLORS.iter().map(|color| (parts::color_name(color.name()), readable_text(*color))))
            .collect();
        let is_listed = colors.iter().any(|(_, color)| *color == card.text_color);
        ui.horizontal(|ui| {
            for (name, color) in &colors {
                if parts::color_dot(ui, color32(*color), *color == card.text_color, name).clicked() {
                    text_color = Some(*color);
                }
            }
            custom_dot(ui, COLOR_POPOVER, !is_listed);
        });
        let current = whole_highlight(&card.text);
        ui.horizontal(|ui| {
            if parts::icon_dot(ui, Icon::EyeSlash, current == Shared::Empty, "No highlight").clicked() {
                highlight = Some(None);
            }
            for color in HIGHLIGHT_COLORS {
                let fill = palette::highlight_fill(ColorRef::Palette { name: color }, Theme::Light, &[]);
                let is_current = current == Shared::All(Some(color));
                if parts::highlight_dot(ui, color32(fill), is_current, &parts::color_name(color.name())).clicked() {
                    highlight = Some(Some(color));
                }
            }
        });
        text_color = text_color.or(custom_field(ui, COLOR_POPOVER, card.text_color));
    });
    if let Some(color) = text_color {
        emit_style(app, ItemStyle { text_color: Some(color), ..style(card) });
    }
    if let Some(color) = highlight {
        set_text(app, card, set_highlight(&card.text, color));
    }
}

/// The rainbow dot: a click shows or hides the HEX field under the palette ([`custom_field`] picks).
fn custom_dot(ui: &mut Ui, popover: &str, is_current: bool) {
    let id = eframe::egui::Id::unique(("bar_custom_open", popover));
    if parts::custom_dot(ui, is_current).clicked() {
        let is_open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
        ui.data_mut(|data| data.insert_temp(id, !is_open));
    }
}

/// The HEX field, while the custom dot has it open.
fn custom_field(ui: &mut Ui, popover: &str, current: Rgba) -> Option<Rgba> {
    let id = eframe::egui::Id::unique(("bar_custom_open", popover));
    if !ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false) {
        return None;
    }
    parts::custom_color_field(ui, popover, current)
}

/// A palette colour as text: moved toward black until it reads on a white card (4.5:1).
fn readable_text(color: PaletteColor) -> Rgba {
    palette::readable(color.fill(Theme::Light), palette::LIGHT_BACKGROUND)
}

// ------------------------------------------------------------------ font and text style

/// Aa: the font style of a text label. Notes are drawn in the app font only, so it is off on a note.
fn font_group(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    // ponytail: `item_style`'s font family is for text labels; a note's typeface needs the core and its card to
    // take one (requested from the lead).
    let base = if card.is_note { ButtonState::Disabled } else { ButtonState::Rest };
    let state = parts::state_for(ui.ctx(), FONT_POPOVER, base);
    let tooltip = if card.is_note { "Font style (text labels only for now)" } else { "Font style" };
    let anchor = parts::text_menu(ui, "Aa", FONT_MENU_WIDTH, false, tooltip, state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), FONT_POPOVER);
    }
    let mut picked = None;
    parts::popover(ui, FONT_POPOVER, &anchor, target.is_below, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let current = card.family.as_deref().unwrap_or("");
        for (label, family) in FONT_STYLES {
            let size = vec2(FONT_LIST_WIDTH, parts::ROW_HEIGHT);
            let is_current = family.eq_ignore_ascii_case(current);
            if parts::list_row(ui, label, None, theme::medium(theme::UI_XS), size, is_current).clicked() {
                picked = Some(family);
            }
        }
    });
    if let Some(family) = picked {
        parts::close_popover(ui.ctx());
        emit_style(app, ItemStyle { font_family: Some(family.to_owned()), ..style(card) });
    }
}

/// The text style select (X-09): the whole text's style, "Mixed" when its lines differ.
fn style_group(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let current = whole_style(&card.text);
    let (label, base) = match current {
        Shared::Empty => (TextStyle::Body.label(), ButtonState::Rest),
        Shared::All(style) => (style.label(), ButtonState::Rest),
        Shared::Mixed => ("Mixed", ButtonState::Mixed),
    };
    let state = parts::state_for(ui.ctx(), STYLE_POPOVER, base);
    let anchor = parts::text_menu(ui, label, STYLE_SELECT_WIDTH, true, "Text style", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), STYLE_POPOVER);
    }
    let mut picked = None;
    parts::popover(ui, STYLE_POPOVER, &anchor, target.is_below, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for style in TEXT_STYLES {
            let (font, height) = style.row();
            let is_current = current == Shared::All(style) || (current == Shared::Empty && style == TextStyle::Body);
            let size = vec2(STYLE_SELECT_WIDTH, height);
            if parts::list_row(ui, style.label(), None, font, size, is_current).clicked() {
                picked = Some(style);
            }
        }
    });
    if let Some(style) = picked {
        parts::close_popover(ui.ctx());
        set_text(app, card, set_block_everywhere(&card.text, style.block()));
    }
}

// ------------------------------------------------------------------ bold, strike, link, list

fn format_group(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let marks = [(InlineMark::Bold, Icon::TextB, "Bold\tCtrl+B"), (InlineMark::Strike, Icon::TextStrikethrough, "Strikethrough\tCtrl+Shift+X")];
    for (mark, icon, tooltip) in marks {
        let state = match whole_mark(&card.text, mark) {
            Shared::All(true) => ButtonState::On,
            Shared::Mixed => ButtonState::Mixed,
            Shared::All(false) | Shared::Empty => ButtonState::Rest,
        };
        if parts::button(ui, icon, tooltip, state).clicked() {
            set_text(app, card, toggle_mark_everywhere(&card.text, mark));
        }
    }
    link_button(app, ui, target, card);
    list_button(app, ui, target, card);
}

/// Link: the address the whole text links to, typed in a popover (Enter keeps it), or removed.
// ponytail: the pen shows no link popover for a selected card; this one is the editing bar's link row, in the bar's
// popover. Review with the design pass.
fn link_button(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let current = whole_link(&card.text);
    let base = match current {
        Shared::All(Some(_)) => ButtonState::On,
        Shared::Mixed => ButtonState::Mixed,
        _ if card.text.trim().is_empty() => ButtonState::Disabled,
        _ => ButtonState::Rest,
    };
    let state = parts::state_for(ui.ctx(), LINK_POPOVER, base);
    let tooltip = if base == ButtonState::Disabled { "Link (write some text first)" } else { "Link\tCtrl+K" };
    let anchor = parts::button(ui, Icon::Link, tooltip, state);
    let field_id = ui.make_persistent_id("note_link_address");
    if anchor.clicked() {
        let address = match &current {
            Shared::All(Some(url)) => url.clone(),
            _ => String::new(),
        };
        ui.data_mut(|data| data.insert_temp(field_id, address));
        parts::toggle_popover(ui.ctx(), LINK_POPOVER);
    }
    let mut change = None;
    parts::popover(ui, LINK_POPOVER, &anchor, target.is_below, |ui| {
        ui.horizontal(|ui| {
            let mut address: String = ui.data(|data| data.get_temp(field_id)).unwrap_or_default();
            let field = widgets::Input::new(&mut address)
                .hint("Paste or type an address")
                .width(LINK_FIELD_WIDTH)
                .id_salt(field_id)
                .show(ui);
            if field.lost_focus() && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter)) {
                change = Some(Some(address.trim().to_owned()).filter(|url| !url.is_empty()));
            }
            ui.data_mut(|data| data.insert_temp(field_id, address));
            let can_remove = matches!(current, Shared::All(Some(_)) | Shared::Mixed);
            let remove = if can_remove { ButtonState::Rest } else { ButtonState::Disabled };
            if parts::button(ui, Icon::LinkBreak, "Remove link", remove).clicked() {
                change = Some(None);
            }
        });
    });
    if let Some(url) = change {
        parts::close_popover(ui.ctx());
        set_text(app, card, set_link_everywhere(&card.text, url.as_deref()));
    }
}

fn list_button(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let current = Shared::of(text_lines(&card.text).iter().map(|line| ListKind::of(line.kind)));
    let icon = match current {
        Shared::All(Some(list)) => list.icon(),
        _ => Icon::ListBullets,
    };
    let state = parts::state_for(ui.ctx(), LIST_POPOVER, ButtonState::Rest);
    let anchor = parts::menu_button(ui, icon, "List", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), LIST_POPOVER);
    }
    let mut picked = None;
    parts::popover(ui, LIST_POPOVER, &anchor, target.is_below, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let size = vec2(LIST_LIST_WIDTH, parts::ROW_HEIGHT);
        let font = theme::medium(theme::UI_XS);
        for list in ListKind::ALL {
            let is_current = current == Shared::All(Some(list));
            if parts::list_row(ui, list.label(), Some(list.icon()), font.clone(), size, is_current).clicked() {
                picked = Some(list.block());
            }
        }
        widgets::menu_separator(ui);
        if parts::list_row(ui, "No list", Some(Icon::X), font, size, current == Shared::All(None)).clicked() {
            picked = Some(BlockStyle::Body);
        }
    });
    if let Some(block) = picked {
        parts::close_popover(ui.ctx());
        set_text(app, card, set_block_everywhere(&card.text, block));
    }
}

// ------------------------------------------------------------------ align and more

fn align_group(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let current = Shared::of(text_lines(&card.text).iter().map(|line| line.align));
    let icon = if current == Shared::All(Align::Center) { Icon::TextAlignCenter } else { Icon::TextAlignLeft };
    let state = parts::state_for(ui.ctx(), ALIGN_POPOVER, ButtonState::Rest);
    let anchor = parts::menu_button(ui, icon, "Align", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), ALIGN_POPOVER);
    }
    let mut picked = None;
    parts::popover(ui, ALIGN_POPOVER, &anchor, target.is_below, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = parts::BAR_GAP_INSIDE;
            let choices = [(Align::Left, Icon::TextAlignLeft, "Left"), (Align::Center, Icon::TextAlignCenter, "Centre\tCtrl+\\")];
            for (align, icon, tooltip) in choices {
                let is_current = current == Shared::All(align) || (current == Shared::Empty && align == Align::Left);
                let state = if is_current { ButtonState::On } else { ButtonState::Rest };
                if parts::button(ui, icon, tooltip, state).clicked() {
                    picked = Some(align);
                }
            }
        });
    });
    if let Some(align) = picked {
        parts::close_popover(ui.ctx());
        set_text(app, card, set_align_everywhere(&card.text, align));
    }
}

/// ⋯: Turn into a page, Copy link, Convert to ›, Lock, Delete (pen "More open"). A text label can't become a page.
fn more_group(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, card: &Card) {
    let state = parts::state_for(ui.ctx(), MORE_POPOVER, ButtonState::Rest);
    let anchor = parts::button(ui, Icon::DotsThree, "More", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), MORE_POPOVER);
    }
    let mut action = None;
    parts::popover(ui, MORE_POPOVER, &anchor, target.is_below, |ui| {
        ui.set_width(MORE_MENU_WIDTH);
        ui.spacing_mut().item_spacing.y = 0.0;
        if card.is_note && widgets::menu_row(ui, MenuRowKind::Default, None, "Turn into a page", "").clicked() {
            action = Some(More::Convert(ConvertTarget::Page));
        }
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Copy link", "").clicked() {
            action = Some(More::CopyLink);
        }
        if card.is_note {
            let row = widgets::menu_row(ui, MenuRowKind::Submenu, None, "Convert to", "");
            parts::submenu(ui, &row, |ui| {
                ui.set_width(SUBMENU_WIDTH);
                for (label, to) in [("Page", ConvertTarget::Page), ("To-do list", ConvertTarget::Todo)] {
                    if widgets::menu_row(ui, MenuRowKind::Default, None, label, "").clicked() {
                        action = Some(More::Convert(to));
                    }
                }
            });
        }
        widgets::menu_separator(ui);
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Lock", "Ctrl+Shift+L").clicked() {
            action = Some(More::Lock);
        }
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Delete", "Del").clicked() {
            action = Some(More::Delete);
        }
    });
    let Some(action) = action else { return };
    parts::close_popover(ui.ctx());
    match action {
        More::Convert(to) => {
            let convert = ItemsConvert { board: card.board, items: vec![card.id], to, status_column: None };
            if let Ok(outcome) = app.dispatch(Command::Arrange(ArrangeCommand::Convert(convert))) {
                app.sel.items = outcome.items;
            }
        }
        More::CopyLink => {
            let link = fc_core::deep_link::DeepLink::Item { board: card.board, item: card.id };
            ui.ctx().copy_text(link.to_link());
            app.status = "Link copied".to_owned();
        }
        More::Lock => crate::clipboard::toggle_lock(app),
        More::Delete => crate::clipboard::delete_selection(app),
    }
}

#[derive(Clone, Copy)]
enum More {
    Convert(ConvertTarget),
    CopyLink,
    Lock,
    Delete,
}

// ------------------------------------------------------------------ commands

fn style(card: &Card) -> ItemStyle {
    ItemStyle { board: card.board, item: card.id, ..Default::default() }
}

fn emit_style(app: &mut FrankApp, style: ItemStyle) {
    crate::canvas::emit(app, Command::ItemStyle(style));
}

/// Stores the card's new text (the same `item_update` as typing in it), when it changed.
fn set_text(app: &mut FrankApp, card: &Card, text: String) {
    if text == card.text {
        return;
    }
    let update = ItemUpdate { board: card.board, item: card.id, text: Some(text), ..Default::default() };
    crate::canvas::emit(app, Command::ItemUpdate(update));
}

// ------------------------------------------------------------------ whole-text edits (pure)

/// The text lines that hold words, top to bottom.
fn text_lines(text: &str) -> Vec<LineInfo> {
    lines(text).into_iter().filter(|line| line.is_text() && !text[line.content.clone()].trim().is_empty()).collect()
}

/// The line's words without the spaces around them.
fn trimmed(text: &str, line: &LineInfo) -> std::ops::Range<usize> {
    let content = &text[line.content.clone()];
    let start = line.content.start + (content.len() - content.trim_start().len());
    start..start + content.trim().len()
}

fn whole_style(text: &str) -> Shared<TextStyle> {
    Shared::of(text_lines(text).iter().map(|line| TextStyle::of(line.kind)))
}

/// Every line in `block` (a text style or a list), the whole text being the selection.
fn set_block_everywhere(text: &str, block: BlockStyle) -> String {
    if text.is_empty() {
        return String::new();
    }
    edit::set_block_style(text, Selection::new(0, text.len()), block).text
}

fn is_marked(text: &str, line: &LineInfo, mark: InlineMark) -> bool {
    let words = &text[trimmed(text, line)];
    let delimiter = mark.delimiter();
    words.len() > delimiter.len() * 2 && words.starts_with(delimiter) && words.ends_with(delimiter)
}

/// Whether every line's words are wrapped in `mark`.
fn whole_mark(text: &str, mark: InlineMark) -> Shared<bool> {
    Shared::of(text_lines(text).iter().map(|line| is_marked(text, line, mark)))
}

/// Unwraps `mark` from every line when all have it, else wraps the lines that don't. Lines are edited bottom-up so
/// the offsets of the ones above stay true.
fn toggle_mark_everywhere(text: &str, mark: InlineMark) -> String {
    let is_on = whole_mark(text, mark) == Shared::All(true);
    let length = mark.delimiter().len();
    let mut edited = text.to_owned();
    for line in text_lines(text).iter().rev() {
        let words = trimmed(text, line);
        let selection = match (is_on, is_marked(text, line, mark)) {
            (true, _) => Selection::new(words.start + length, words.end - length),
            (false, true) => continue,
            (false, false) => Selection::new(words.start, words.end),
        };
        edited = edit::toggle_mark(&edited, selection, mark).text;
    }
    edited
}

/// The address a line's words link to when the whole line is one link.
fn line_link(text: &str, line: &LineInfo) -> Option<String> {
    let words = trimmed(text, line);
    let link = span_edit::link_at(text, words.start + 1)?;
    let is_whole = link.label.start == words.start + 1 && link.url.end + 1 == words.end;
    is_whole.then(|| span_edit::link_url_at(text, words.start + 1)).flatten()
}

fn whole_link(text: &str) -> Shared<Option<String>> {
    let links: Vec<Option<String>> = text_lines(text).iter().map(|line| line_link(text, line)).collect();
    let mut shared = Shared::Empty;
    for link in links {
        shared = match shared {
            Shared::Empty => Shared::All(link),
            Shared::All(first) if first == link => Shared::All(first),
            _ => return Shared::Mixed,
        };
    }
    shared
}

/// Links every line's words to `url`, or removes the whole-line links (`None`).
fn set_link_everywhere(text: &str, url: Option<&str>) -> String {
    let mut edited = text.to_owned();
    for line in text_lines(text).iter().rev() {
        let words = trimmed(text, line);
        let inside = words.start + 1;
        let is_link = line_link(text, line).is_some();
        edited = match (url, is_link) {
            (None, true) => span_edit::remove_link(&edited, inside).map_or(edited, |done| done.text),
            (None, false) => edited,
            (Some(url), true) => span_edit::set_link_url(&edited, inside, url).map_or(edited, |done| done.text),
            (Some(url), false) => {
                let linked = edit::insert_link(&edited, Selection::new(words.start, words.end)).text;
                span_edit::set_link_url(&linked, inside, url).map_or(linked, |done| done.text)
            }
        };
    }
    edited
}

fn set_align_everywhere(text: &str, align: Align) -> String {
    let current = Shared::of(text_lines(text).iter().map(|line| line.align));
    if current == Shared::All(align) || current == Shared::Empty {
        return text.to_owned();
    }
    let whole = |text: &str| Selection::new(0, text.len());
    let once = edit::toggle_center(text, whole(text)).text;
    // From a mix, one toggle centres every line; to go left it takes a second.
    if align == Align::Left && current == Shared::Mixed { edit::toggle_center(&once, whole(&once)).text } else { once }
}

/// Where the line's own highlight span sits, when the whole line is one: `[words]{highlight=name}`. Returns the
/// colour and the inner words' range.
fn line_highlight(text: &str, line: &LineInfo) -> Option<(PaletteColor, std::ops::Range<usize>)> {
    const KEY: &str = "]{highlight=";
    let words = trimmed(text, line);
    let span = &text[words.clone()];
    if !span.starts_with('[') || !span.ends_with('}') {
        return None;
    }
    let close = span.rfind(KEY)?;
    let name = &span[close + KEY.len()..span.len() - 1];
    // The `[` at the start must be the one this `]` closes.
    let mut depth = 0usize;
    for (index, byte) in span.bytes().enumerate() {
        match byte {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    if index != close {
                        return None;
                    }
                    break;
                }
            }
            _ => {}
        }
    }
    let color = PaletteColor::from_name(name)?;
    Some((color, words.start + 1..words.start + close))
}

fn whole_highlight(text: &str) -> Shared<Option<PaletteColor>> {
    let shared = Shared::of(text_lines(text).iter().map(|line| line_highlight(text, line).map(|(color, _)| color)));
    // No highlight anywhere reads like an empty text: "No highlight" is current.
    if shared == Shared::All(None) { Shared::Empty } else { shared }
}

/// Highlights every line in `color`, or removes the whole-line highlights (`None`).
fn set_highlight(text: &str, color: Option<PaletteColor>) -> String {
    let mut cleared = text.to_owned();
    for line in text_lines(text).iter().rev() {
        let Some((_, inner)) = line_highlight(text, line) else { continue };
        let words = trimmed(text, line);
        cleared = format!("{}{}{}", &cleared[..words.start], &text[inner], &cleared[words.end..]);
    }
    let Some(color) = color else { return cleared };
    let selection = Selection::new(0, cleared.len());
    edit::set_color(&cleared, selection, ColorAttribute::Highlight, ColorRef::Palette { name: color }).text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_style_applies_to_every_line_and_reads_back_mixed_when_lines_differ() {
        let text = "Title\nbody";
        let headed = set_block_everywhere(text, TextStyle::Heading1.block());
        assert_eq!(headed, "# Title\n# body");
        assert_eq!(whole_style(&headed), Shared::All(TextStyle::Heading1));
        assert_eq!(whole_style("# Title\nbody"), Shared::Mixed);
        assert_eq!(whole_style(""), Shared::Empty);
        assert_eq!(set_block_everywhere("", BlockStyle::Small), "");
    }

    #[test]
    fn bold_wraps_every_line_and_a_second_click_unwraps_them() {
        let text = "one\n- two";
        let bold = toggle_mark_everywhere(text, InlineMark::Bold);
        assert_eq!(bold, "**one**\n- **two**");
        assert_eq!(whole_mark(&bold, InlineMark::Bold), Shared::All(true));
        assert_eq!(toggle_mark_everywhere(&bold, InlineMark::Bold), text);
        let half = "**one**\ntwo";
        assert_eq!(whole_mark(half, InlineMark::Bold), Shared::Mixed);
        assert_eq!(toggle_mark_everywhere(half, InlineMark::Bold), "**one**\n**two**", "a mix gets bold everywhere");
    }

    #[test]
    fn a_link_covers_every_line_and_comes_off_again() {
        let linked = set_link_everywhere("see this\nand that", Some("https://x.y"));
        assert_eq!(linked, "[see this](https://x.y)\n[and that](https://x.y)");
        assert_eq!(whole_link(&linked), Shared::All(Some("https://x.y".to_owned())));
        assert_eq!(set_link_everywhere(&linked, None), "see this\nand that");
        assert_eq!(whole_link("plain"), Shared::All(None));
    }

    #[test]
    fn align_left_from_a_mix_puts_every_line_left() {
        let centred = set_align_everywhere("a\nb", Align::Center);
        assert_eq!(Shared::of(text_lines(&centred).iter().map(|line| line.align)), Shared::All(Align::Center));
        let mixed = format!("{}\nb", centred.lines().next().unwrap());
        let left = set_align_everywhere(&mixed, Align::Left);
        assert_eq!(Shared::of(text_lines(&left).iter().map(|line| line.align)), Shared::All(Align::Left));
    }

    #[test]
    fn a_highlight_replaces_the_one_before_and_no_highlight_removes_it() {
        let yellow = set_highlight("a\nb", Some(PaletteColor::Yellow));
        assert_eq!(yellow, "[a]{highlight=yellow}\n[b]{highlight=yellow}");
        assert_eq!(whole_highlight(&yellow), Shared::All(Some(PaletteColor::Yellow)));
        let green = set_highlight(&yellow, Some(PaletteColor::Green));
        assert_eq!(green, "[a]{highlight=green}\n[b]{highlight=green}");
        assert_eq!(set_highlight(&green, None), "a\nb");
        assert_eq!(whole_highlight("a"), Shared::Empty);
        // A line that only ends in a highlight is not a whole-line highlight.
        assert_eq!(line_highlight("[x](u) [b]{highlight=yellow}", &text_lines("[x](u) [b]{highlight=yellow}")[0]), None);
    }
}
