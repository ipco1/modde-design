//! The text toolbar above a card while its rich text is edited (`TextFormatBar/closed` and `/open` in the kit,
//! D-03): the block-style dropdown (DR6.2), inline marks and a link (DR6.3, DR6.8), text colour and highlight from
//! the shared palette (DR6.3, DR6.1), lists and centring (DR6.2, DR6.4), emoji (DR6.9), the project's hashtag
//! setting (DR6.10), and the suggestion to turn a long note into a page (DR5.1.3).
//!
//! The bar edits the editor's buffer only (`richtext::editor::edit_source`), with the same pure functions as the
//! keyboard shortcuts; the canvas editor stores the change with the card's update command like any keystroke. The
//! hashtag switch is a project setting and comes back as a `Command::Project`.
//!
//! The editor keeps keyboard focus while the pointer is over the bar's layer ([`layer`]), so the block dropdown and
//! the colour lists are drawn inside that same layer, under the bar, instead of as separate popups: a click in
//! them must not end editing.

use crate::icons::{self, Icon};
use crate::richtext::editor::{caret_byte, edit_source, open_emoji_picker, selection as editor_selection};
use crate::richtext::look::color32;
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, Align2, LayerId, Order, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::{HIGHLIGHT_COLORS, PaletteColor, TEXT_COLORS, Theme};
use fc_core::kinds::comment::{MAX_QUOTE_CHARS, TextQuote};
use fc_core::project_info::{ProjectCommand, ProjectInfo, ProjectUpdate};
use fc_core::richtext::edit::{self, BlockStyle, ColorAttribute, InlineMark, Selection, line_at};
use fc_core::richtext::span_edit::{self, FontAttribute};
use fc_core::richtext::lines::{LineKind, lines};
use fc_core::richtext::{CalloutTone, HeadingLevel, TextSize};
use fc_core::{BoardId, Command};

/// Side of a button (`IconButton/32`).
const BUTTON_SIDE: f32 = theme::TOOL_BUTTON_SIZE;
/// Width of the block-style dropdown button ("Paragraph ▾").
const BLOCK_BUTTON_WIDTH: f32 = 112.0;
/// Widths of the size and weight dropdown buttons ("24 ▾", "Semibold ▾").
const SIZE_BUTTON_WIDTH: f32 = 64.0;
const WEIGHT_BUTTON_WIDTH: f32 = 96.0;
/// Widths of the family and letter-spacing dropdown buttons ("Inter ▾", "-5% ▾").
const FAMILY_BUTTON_WIDTH: f32 = 120.0;
const SPACING_BUTTON_WIDTH: f32 = 80.0;
/// Longest family name the button shows whole (characters); longer ones end in "…".
const FAMILY_LABEL_CHARS: usize = 12;
/// Width of the size, weight, family and spacing lists.
const FONT_LIST_WIDTH: f32 = 160.0;
/// Width of the link popover's address field.
const LINK_FIELD_WIDTH: f32 = 280.0;
/// Inner padding left and right of the block-style button's text.
const BLOCK_BUTTON_PADDING: f32 = 8.0;
/// Size of the carets on the dropdown buttons.
const CARET_SIDE: f32 = 12.0;
/// Space between the bar and the card's top edge.
pub const BAR_GAP: f32 = 8.0;
/// Inner padding of the bar (the kit's menu frame).
const BAR_PADDING: f32 = 4.0;
/// Gap between the bar and the dropdown under it.
const DROPDOWN_GAP: f32 = 4.0;
/// Width of the block-style dropdown (`ContextMenu` rows).
const DROPDOWN_WIDTH: f32 = 240.0;
/// Side of a colour swatch in the colour lists.
const SWATCH_SIDE: f32 = 24.0;
/// Space between buttons.
const BUTTON_GAP: f32 = 4.0;
// ponytail: the sizes, weights, families and spacings the toolbar offers are my pick (the kit's bar has no such
// controls); any whole size from 4 to 1000, weight from 100 to 900, family name and spacing from -50 to 200 still
// reads and draws, an agent can set those through `design_apply` `rich_text`. Review with the design pass.
/// Text sizes in the size list (world units).
const SIZES: [u16; 11] = [12, 14, 16, 18, 20, 24, 32, 40, 48, 64, 96];
/// Weights in the weight list: name and CSS weight.
const WEIGHTS: [(&str, u16); 6] =
    [("Light", 300), ("Regular", 400), ("Medium", 500), ("Semibold", 600), ("Bold", 700), ("Heavy", 800)];

/// Letter spacings in the spacing list (percent of the text size).
const SPACINGS: [i16; 8] = [-5, -2, 0, 2, 5, 10, 20, 50];

/// A note with more words than this suggests becoming a page (DR5.1.3), the same number as the item menu's
/// suggestion. Words are counted on the source, so markup like `**` counts as part of a word, which is close enough.
pub const LONG_NOTE_WORDS: usize = fc_core::arrange::convert::PAGE_SUGGESTION_WORDS;

/// What one button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarAction {
    Mark(InlineMark),
    Block(BlockStyle),
    Center,
    Link,
    /// Opens or closes the list of text colours or of highlights.
    Colors(ColorAttribute),
    Emoji,
    Hashtags,
    /// Starts a comment thread that quotes the selected words (`BarOutput::comment_quote`).
    Comment,
}

struct BarButton {
    icon: Icon,
    label: &'static str,
    action: BarAction,
}

const fn button(icon: Icon, label: &'static str, action: BarAction) -> BarButton {
    BarButton { icon, label, action }
}

/// The buttons after the block-style dropdown, in groups separated by a divider, in the kit's order.
const GROUPS: [&[BarButton]; 4] = [
    &[
        button(Icon::TextB, "Bold (Ctrl+B)", BarAction::Mark(InlineMark::Bold)),
        button(Icon::TextItalic, "Italic (Ctrl+I)", BarAction::Mark(InlineMark::Italic)),
        button(Icon::TextUnderline, "Underline (Ctrl+U)", BarAction::Mark(InlineMark::Underline)),
        button(Icon::TextStrikethrough, "Strikethrough (Ctrl+Shift+X)", BarAction::Mark(InlineMark::Strike)),
        button(Icon::Code, "Inline code", BarAction::Mark(InlineMark::Code)),
        button(Icon::Link, "Link (Ctrl+K)", BarAction::Link),
    ],
    &[
        button(Icon::TextAUnderline, "Text colour", BarAction::Colors(ColorAttribute::Text)),
        button(Icon::HighlighterCircle, "Highlight", BarAction::Colors(ColorAttribute::Highlight)),
    ],
    &[
        button(Icon::ListBullets, "Bulleted list", BarAction::Block(BlockStyle::Bullet)),
        button(Icon::ListNumbers, "Numbered list", BarAction::Block(BlockStyle::Numbered)),
        button(Icon::ListChecks, "Checklist", BarAction::Block(BlockStyle::Check)),
        button(Icon::TextAlignCenter, "Centre (Ctrl+\\)", BarAction::Center),
    ],
    &[
        button(Icon::Smiley, "Emoji", BarAction::Emoji),
        button(Icon::Hash, "Show #words as tags in this project", BarAction::Hashtags),
    ],
];

/// The Comment button after the groups (DR10.5.1): a thread about the selected words.
const COMMENT_BUTTON: BarButton = button(Icon::ChatCircle, "Comment on the selected words", BarAction::Comment);

/// What a row of the block-style dropdown sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockChoice {
    Style(BlockStyle),
    /// A fenced code block, inserted at the caret on its own lines.
    CodeBlock,
}

struct BlockRow {
    icon: Icon,
    label: &'static str,
    shortcut: &'static str,
    choice: BlockChoice,
}

const fn block(icon: Icon, label: &'static str, shortcut: &'static str, choice: BlockChoice) -> BlockRow {
    BlockRow { icon, label, shortcut, choice }
}

/// The block-style dropdown, in the kit's order. The kit's "Toggle" is left out: toggles only show in documents
/// (pages), and a note's bar can't tell which it edits.
const BLOCK_ROWS: [BlockRow; 8] = [
    block(Icon::Paragraph, "Paragraph", "Ctrl+Shift+0", BlockChoice::Style(BlockStyle::Body)),
    block(Icon::TextHOne, "Heading 1", "Ctrl+Shift+1", BlockChoice::Style(BlockStyle::Heading(HeadingLevel::One))),
    block(Icon::TextHTwo, "Heading 2", "Ctrl+Shift+2", BlockChoice::Style(BlockStyle::Heading(HeadingLevel::Two))),
    block(Icon::TextHThree, "Heading 3", "", BlockChoice::Style(BlockStyle::Heading(HeadingLevel::Three))),
    block(Icon::TextAa, "Small text", "Ctrl+Shift+9", BlockChoice::Style(BlockStyle::Small)),
    block(Icon::Quotes, "Quote", "", BlockChoice::Style(BlockStyle::Quote)),
    block(Icon::BracketsCurly, "Code block", "", BlockChoice::CodeBlock),
    block(Icon::Lightbulb, "Callout", "", BlockChoice::Style(BlockStyle::Callout(CalloutTone::Info))),
];

/// A fenced code block and where the caret goes in it (on the empty line inside).
const CODE_BLOCK: &str = "```\n\n```";
const CODE_BLOCK_CARET: usize = 4;

/// The editor the bar acts on, and where.
pub struct BarFrame<'a> {
    pub editor_id: egui::Id,
    /// The card's box on screen; the bar sits above it.
    pub card: Rect,
    pub project: &'a ProjectInfo,
    pub board: BoardId,
    /// Words in a note's text, for the long-note suggestion. `None` for other cards.
    pub note_words: Option<usize>,
    /// The text can be quoted by a comment (a note or a text card), so the Comment button works on a selection.
    pub can_comment: bool,
}

/// What the bar did this frame.
pub struct BarOutput {
    /// The bar's layer, for `RichEditor::keeps_focus_over`.
    pub layer: LayerId,
    pub is_changed: bool,
    /// The link popover's field has the keyboard: the editor is not focused, and must not end editing.
    pub is_typing_in_bar: bool,
    /// Commands outside the text (the hashtag setting).
    pub commands: Vec<Command>,
    /// The long-note suggestion's button was clicked: the editor stores the text, then converts the note into a
    /// page (DR5.1.3, `arrange_menu::convert_note_to_page`).
    pub wants_page: bool,
    /// The Comment button was clicked: the selected words, for a thread that quotes them. The editor stores the
    /// text, then starts the thread (`cards::comment_on_words`).
    pub comment_quote: Option<TextQuote>,
}

/// Which list hangs under the bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Dropdown {
    #[default]
    Closed,
    Blocks,
    Colors(ColorAttribute),
    /// The size or weight list of a span (E3.3, E12.1).
    Font(FontAttribute),
    /// The font families a span can take (E12.1).
    Family,
    /// The letter spacings a span can take (E12.1).
    Spacing,
}

/// Remembered between frames (view state): which list is open, and the link popover's field.
#[derive(Clone, Default)]
struct BarState {
    dropdown: Dropdown,
    /// The address in the link popover's field while it is being typed.
    link_url: String,
    /// Where the link's words start in the text while its field has focus, so the edits keep finding the link even
    /// though the caret is not in the editor.
    link_anchor: Option<usize>,
}

/// The bar's layer for the editor `editor_id`.
pub fn layer(editor_id: egui::Id) -> LayerId {
    LayerId::new(Order::Foreground, editor_id.with("rich_text_bar"))
}

/// What [`show`] returns while the bar is left out (a text layer being created, QA 0.1.5b H5): nothing is drawn and
/// nothing was clicked.
pub fn hidden(editor_id: egui::Id) -> BarOutput {
    BarOutput {
        layer: layer(editor_id),
        is_changed: false,
        is_typing_in_bar: false,
        commands: Vec::new(),
        wants_page: false,
        comment_quote: None,
    }
}

/// Shows the bar above `frame.card` and applies its clicks to `buffer`.
pub fn show(ctx: &egui::Context, frame: &BarFrame<'_>, buffer: &mut String) -> BarOutput {
    let bar_layer = layer(frame.editor_id);
    let state_id = frame.editor_id.with("rich_text_bar_state");
    let mut state: BarState = ctx.data(|data| data.get_temp(state_id)).unwrap_or_default();
    let mut output = BarOutput {
        layer: bar_layer,
        is_changed: false,
        is_typing_in_bar: false,
        commands: Vec::new(),
        wants_page: false,
        comment_quote: None,
    };
    let caret = caret_byte(ctx, frame.editor_id, buffer);
    let link_anchor = link_anchor(&state, buffer, caret);
    let rows = bar_rows(frame.note_words, link_anchor.is_some());
    let height = rows * BUTTON_SIDE + (rows - 1.0) * BUTTON_GAP + 2.0 * BAR_PADDING;
    let at = Pos2::new(frame.card.left(), frame.card.top() - BAR_GAP - height);
    egui::Area::new(bar_layer.id).order(bar_layer.order).fixed_pos(at).constrain(true).show(ctx, |ui| {
        ui.spacing_mut().item_spacing = vec2(BUTTON_GAP, DROPDOWN_GAP);
        let bar = widgets::menu_frame().show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(BUTTON_GAP, BUTTON_GAP);
            let row = ui.horizontal(|ui| button_row(ui, frame, &mut state, buffer, &mut output));
            if let Some(anchor) = link_anchor {
                ui.horizontal(|ui| link_row(ui, frame, &mut state, buffer, &mut output, anchor));
            }
            if let Some(words) = frame.note_words.filter(|words| *words > LONG_NOTE_WORDS) {
                ui.horizontal(|ui| output.wants_page = long_note_hint(ui, words));
            }
            row.inner
        });
        // The list hangs under the button that opened it.
        let indent = bar.inner.map_or(0.0, |button_left| button_left - bar.response.rect.left());
        ui.horizontal(|ui| {
            ui.add_space(indent);
            dropdown(ui, frame, &mut state, buffer, &mut output);
        });
    });
    ctx.data_mut(|data| data.insert_temp(state_id, state));
    output
}

fn bar_rows(note_words: Option<usize>, has_link_row: bool) -> f32 {
    let has_hint = note_words.is_some_and(|words| words > LONG_NOTE_WORDS);
    1.0 + f32::from(u8::from(has_hint)) + f32::from(u8::from(has_link_row))
}

/// Where the link whose address the popover edits starts (its words' first byte): the link under the caret, or while
/// the address field has the keyboard (the caret is not in the editor then) the link it was opened on, as long as
/// it still is one.
fn link_anchor(state: &BarState, text: &str, caret: usize) -> Option<usize> {
    if let Some(anchor) = state.link_anchor
        && span_edit::link_at(text, anchor).is_some()
    {
        return Some(anchor);
    }
    span_edit::link_at(text, caret).map(|link| link.label.start)
}

/// The link popover (E9.3): the address of the link under the caret, edited in place, and a button that removes the
/// link and keeps its words. Typing writes to the text on every keystroke, like the rest of the bar.
fn link_row(
    ui: &mut egui::Ui,
    frame: &BarFrame<'_>,
    state: &mut BarState,
    buffer: &mut String,
    output: &mut BarOutput,
    anchor: usize,
) {
    ui.set_min_height(BUTTON_SIDE);
    ui.label(egui::RichText::new("Link").font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    let was_typing = state.link_anchor.is_some();
    if !was_typing {
        state.link_url = span_edit::link_url_at(buffer, anchor).unwrap_or_default();
    }
    let field = widgets::Input::new(&mut state.link_url)
        .hint("Paste or type an address")
        .width(LINK_FIELD_WIDTH)
        .id_salt(frame.editor_id.with("link_address"))
        .show(ui);
    if field.changed() {
        let url = state.link_url.clone();
        output.is_changed |= edit_source(ui.ctx(), frame.editor_id, buffer, |text, selection| {
            edit_link(text, selection, |text| span_edit::set_link_url(text, anchor, &url))
        });
    }
    state.link_anchor = field.has_focus().then_some(anchor);
    output.is_typing_in_bar = field.has_focus();
    let remove = button(Icon::LinkBreak, "Remove link", BarAction::Link);
    if icon_button(ui, &remove, false, false).clicked() {
        output.is_changed |= edit_source(ui.ctx(), frame.editor_id, buffer, |text, selection| {
            edit_link(text, selection, |text| span_edit::remove_link(text, anchor))
        });
        state.link_anchor = None;
    }
}

/// `change` applied to `text` with the selection kept inside it; the text as it was when `change` finds no link.
fn edit_link(text: &str, selection: Selection, change: impl FnOnce(&str) -> Option<edit::Edited>) -> edit::Edited {
    let Some(edited) = change(text) else { return edit::Edited { text: text.to_owned(), selection } };
    let clamp = |offset: usize| edited.text.floor_char_boundary(offset.min(edited.text.len()));
    let selection = Selection::new(clamp(selection.anchor), clamp(selection.head));
    edit::Edited { selection, ..edited }
}

/// The bar's buttons. Returns the left edge (screen x) of the colour button whose list is open.
fn button_row(
    ui: &mut egui::Ui,
    frame: &BarFrame<'_>,
    state: &mut BarState,
    buffer: &mut String,
    output: &mut BarOutput,
) -> Option<f32> {
    let caret = caret_byte(ui.ctx(), frame.editor_id, buffer);
    let label = block_label(buffer, caret);
    if block_button(ui, label, state.dropdown == Dropdown::Blocks).clicked() {
        state.dropdown = toggled(state.dropdown, Dropdown::Blocks);
    }
    let mut open_button_left = None;
    let (size, weight) = span_edit::font_at(buffer, caret);
    let font_buttons = [
        (FontAttribute::Size, size.map_or_else(|| "Size".to_owned(), |size| size.to_string()), SIZE_BUTTON_WIDTH),
        (FontAttribute::Weight, weight_label(weight), WEIGHT_BUTTON_WIDTH),
    ];
    for (attribute, label, width) in font_buttons {
        let is_open = state.dropdown == Dropdown::Font(attribute);
        let tooltip = if attribute == FontAttribute::Size { "Text size" } else { "Text weight" };
        let response = dropdown_button(ui, &label, width, is_open, tooltip);
        if is_open {
            open_button_left = Some(response.rect.left());
        }
        if response.clicked() {
            state.dropdown = toggled(state.dropdown, Dropdown::Font(attribute));
        }
    }
    let (family, spacing) = span_edit::family_and_spacing_at(buffer, caret);
    let family_label = family.map_or_else(|| "Font".to_owned(), |family| shortened(&family));
    let spacing_label = spacing.map_or_else(|| "Spacing".to_owned(), |percent| format!("{percent}%"));
    let look_buttons = [
        (Dropdown::Family, family_label, FAMILY_BUTTON_WIDTH, "Text font"),
        (Dropdown::Spacing, spacing_label, SPACING_BUTTON_WIDTH, "Letter spacing"),
    ];
    for (list, label, width, tooltip) in look_buttons {
        let is_open = state.dropdown == list;
        let response = dropdown_button(ui, &label, width, is_open, tooltip);
        if is_open {
            open_button_left = Some(response.rect.left());
        }
        if response.clicked() {
            state.dropdown = toggled(state.dropdown, list);
        }
    }
    for group in GROUPS.iter() {
        divider(ui);
        for bar_button in group.iter() {
            let is_pending = matches!(bar_button.action, BarAction::Mark(mark)
                if crate::richtext::editor::is_mark_pending(ui.ctx(), frame.editor_id, mark));
            let is_on = is_pending || is_on(bar_button.action, frame, state, buffer, caret);
            let has_dropdown = matches!(bar_button.action, BarAction::Colors(_));
            let response = icon_button(ui, bar_button, is_on, has_dropdown);
            if has_dropdown && is_on {
                open_button_left = Some(response.rect.left());
            }
            if !response.clicked() {
                continue;
            }
            run(bar_button.action, frame, state, buffer, output, ui.ctx());
        }
    }
    divider(ui);
    comment_button(ui, frame, buffer, output);
    open_button_left
}

/// The Comment button (DR10.5.1): starts a thread about the selected words. Greyed out, with the reason as its
/// tooltip, while no words are selected or the card's text can't be quoted.
fn comment_button(ui: &mut egui::Ui, frame: &BarFrame<'_>, buffer: &str, output: &mut BarOutput) {
    let quote = selected_quote(ui.ctx(), frame, buffer);
    if let Some(quote) = quote {
        if icon_button(ui, &COMMENT_BUTTON, false, false).clicked() {
            output.comment_quote = Some(quote);
        }
        return;
    }
    let reason = if frame.can_comment {
        "Select some words to comment on them"
    } else {
        "Comments on words work in notes and headings. To comment on a page, use its card's menu."
    };
    let disabled = ui.add_enabled_ui(false, |ui| {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(BUTTON_SIDE), Sense::click());
        paint_icon(ui, rect, COMMENT_BUTTON.icon, theme::icon_disabled());
        response
    });
    disabled.inner.tooltip_when_disabled(reason);
}

/// The words the editor has selected, as a quote, when the card's text can be quoted.
fn selected_quote(ctx: &egui::Context, frame: &BarFrame<'_>, buffer: &str) -> Option<TextQuote> {
    if !frame.can_comment {
        return None;
    }
    quote_of_selection(buffer, editor_selection(ctx, frame.editor_id, buffer))
}

/// The words `selection` covers in `text`, as a quote: none for a caret or blank words, and the first
/// `MAX_QUOTE_CHARS` characters of a longer selection.
fn quote_of_selection(text: &str, selection: Selection) -> Option<TextQuote> {
    let words = text.get(selection.start()..selection.end())?;
    if words.trim().is_empty() {
        return None;
    }
    let start = text[..selection.start()].chars().count();
    Some(TextQuote { text: words.chars().take(MAX_QUOTE_CHARS).collect(), start })
}

/// `open` when `current` is something else, closed when it is already `open`.
fn toggled(current: Dropdown, open: Dropdown) -> Dropdown {
    if current == open { Dropdown::Closed } else { open }
}

/// Is the button's state on: its colour list open, hashtags shown, the caret's line in that block style.
fn is_on(action: BarAction, frame: &BarFrame<'_>, state: &BarState, buffer: &str, caret: usize) -> bool {
    match action {
        BarAction::Colors(attribute) => state.dropdown == Dropdown::Colors(attribute),
        BarAction::Hashtags => frame.project.uses_hashtags,
        BarAction::Block(style) => caret_line_has(buffer, caret, style),
        BarAction::Mark(_) | BarAction::Center | BarAction::Link | BarAction::Emoji | BarAction::Comment => false,
    }
}

fn run(
    action: BarAction,
    frame: &BarFrame<'_>,
    state: &mut BarState,
    buffer: &mut String,
    output: &mut BarOutput,
    ctx: &egui::Context,
) {
    let id = frame.editor_id;
    match action {
        BarAction::Mark(mark) => output.is_changed |= crate::richtext::editor::toggle_mark(ctx, id, buffer, mark),
        BarAction::Block(style) => {
            output.is_changed |= edit_source(ctx, id, buffer, |text, selection| toggle_block(text, selection, style));
        }
        BarAction::Center => output.is_changed |= edit_source(ctx, id, buffer, edit::toggle_center),
        BarAction::Link => output.is_changed |= edit_source(ctx, id, buffer, edit::insert_link),
        BarAction::Colors(attribute) => state.dropdown = toggled(state.dropdown, Dropdown::Colors(attribute)),
        BarAction::Emoji => open_emoji_picker(ctx, id, buffer),
        // The Comment button is drawn by `comment_button`, which hands the words to the editor.
        BarAction::Comment => {}
        BarAction::Hashtags => {
            let update = ProjectUpdate {
                project: frame.board,
                uses_hashtags: Some(!frame.project.uses_hashtags),
                ..Default::default()
            };
            output.commands.push(Command::Project(ProjectCommand::Update(update)));
        }
    }
}

/// The open list under the bar: block styles or a colour palette. A pick closes it.
fn dropdown(
    ui: &mut egui::Ui,
    frame: &BarFrame<'_>,
    state: &mut BarState,
    buffer: &mut String,
    output: &mut BarOutput,
) {
    match state.dropdown {
        Dropdown::Closed => {}
        Dropdown::Blocks => {
            widgets::menu_frame().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(DROPDOWN_WIDTH);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if block_rows(ui, frame, buffer, output) {
                        state.dropdown = Dropdown::Closed;
                    }
                });
            });
        }
        Dropdown::Font(attribute) => {
            widgets::menu_frame().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(FONT_LIST_WIDTH);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if font_rows(ui, frame, attribute, buffer, output) {
                        state.dropdown = Dropdown::Closed;
                    }
                });
            });
        }
        Dropdown::Family | Dropdown::Spacing => {
            widgets::menu_frame().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(FONT_LIST_WIDTH);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let is_picked = if state.dropdown == Dropdown::Family {
                        family_rows(ui, frame, buffer, output)
                    } else {
                        spacing_rows(ui, frame, buffer, output)
                    };
                    if is_picked {
                        state.dropdown = Dropdown::Closed;
                    }
                });
            });
        }
        Dropdown::Colors(attribute) => {
            widgets::menu_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(BUTTON_GAP, BUTTON_GAP);
                ui.horizontal(|ui| {
                    if color_row(ui, frame, attribute, buffer, output) {
                        state.dropdown = Dropdown::Closed;
                    }
                });
            });
        }
    }
}

/// The weight list's button text: the weight's name, or its number when it has none.
fn weight_label(weight: Option<u16>) -> String {
    let Some(weight) = weight else { return "Weight".to_owned() };
    let named = WEIGHTS.iter().find(|(_, value)| *value == weight);
    named.map_or_else(|| weight.to_string(), |(name, _)| (*name).to_owned())
}

/// The size or weight rows: "Default" first (it clears the span's own setting), then one row per choice, the
/// caret's current one checked. Returns true when one was picked.
fn font_rows(
    ui: &mut egui::Ui,
    frame: &BarFrame<'_>,
    attribute: FontAttribute,
    buffer: &mut String,
    output: &mut BarOutput,
) -> bool {
    let caret = caret_byte(ui.ctx(), frame.editor_id, buffer);
    let (size, weight) = span_edit::font_at(buffer, caret);
    let current = if attribute == FontAttribute::Size { size } else { weight };
    let choices: Vec<(String, Option<u16>)> = match attribute {
        FontAttribute::Size => SIZES.iter().map(|size| (size.to_string(), Some(*size))).collect(),
        FontAttribute::Weight => WEIGHTS.iter().map(|(name, value)| ((*name).to_owned(), Some(*value))).collect(),
    };
    let mut rows = vec![("Default".to_owned(), None)];
    rows.extend(choices);
    let mut picked = None;
    for (label, value) in &rows {
        let kind = if *value == current { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, None, label, "").clicked() {
            picked = Some(*value);
        }
    }
    let Some(value) = picked else { return false };
    let edit = |text: &str, selection| span_edit::set_font(text, selection, attribute, value);
    output.is_changed |= edit_source(ui.ctx(), frame.editor_id, buffer, edit);
    true
}

/// A family name cut to what a bar button shows.
fn shortened(family: &str) -> String {
    if family.chars().count() <= FAMILY_LABEL_CHARS {
        return family.to_owned();
    }
    let kept: String = family.chars().take(FAMILY_LABEL_CHARS - 1).collect();
    format!("{kept}…")
}

/// The families the list offers: the bundled ones, then the project's fonts, each once.
fn family_choices(project: &ProjectInfo) -> Vec<String> {
    let bundled = fc_core::text_metrics::BUNDLED_FACES.iter().map(|(family, _, _)| *family);
    let project_fonts = project.fonts.iter().map(|font| font.family.as_str());
    let mut families: Vec<String> = Vec::new();
    for family in bundled.chain(project_fonts) {
        if !families.iter().any(|known| known.eq_ignore_ascii_case(family)) {
            families.push(family.to_owned());
        }
    }
    families
}

/// The family rows: "Default" first (it clears the span's own family), then one row per family, the caret's
/// current one checked. Returns true when one was picked.
fn family_rows(ui: &mut egui::Ui, frame: &BarFrame<'_>, buffer: &mut String, output: &mut BarOutput) -> bool {
    let caret = caret_byte(ui.ctx(), frame.editor_id, buffer);
    let (current, _) = span_edit::family_and_spacing_at(buffer, caret);
    let mut rows: Vec<Option<String>> = vec![None];
    rows.extend(family_choices(frame.project).into_iter().map(Some));
    let mut picked = None;
    for row in &rows {
        let is_current = match (&current, row) {
            (Some(current), Some(family)) => current.eq_ignore_ascii_case(family),
            (None, None) => true,
            _ => false,
        };
        let kind = if is_current { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, None, row.as_deref().unwrap_or("Default"), "").clicked() {
            picked = Some(row.clone());
        }
    }
    let Some(family) = picked else { return false };
    let edit = |text: &str, selection| span_edit::set_font_family(text, selection, family.as_deref());
    output.is_changed |= edit_source(ui.ctx(), frame.editor_id, buffer, edit);
    true
}

/// The letter-spacing rows, like [`family_rows`]. Returns true when one was picked.
fn spacing_rows(ui: &mut egui::Ui, frame: &BarFrame<'_>, buffer: &mut String, output: &mut BarOutput) -> bool {
    let caret = caret_byte(ui.ctx(), frame.editor_id, buffer);
    let (_, current) = span_edit::family_and_spacing_at(buffer, caret);
    let mut rows: Vec<(String, Option<i16>)> = vec![("Default".to_owned(), None)];
    rows.extend(SPACINGS.iter().map(|percent| (format!("{percent}%"), Some(*percent))));
    let mut picked = None;
    for (label, value) in &rows {
        let kind = if *value == current { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, None, label, "").clicked() {
            picked = Some(*value);
        }
    }
    let Some(value) = picked else { return false };
    let edit = |text: &str, selection| span_edit::set_letter_spacing(text, selection, value);
    output.is_changed |= edit_source(ui.ctx(), frame.editor_id, buffer, edit);
    true
}

/// One row per block style, the caret line's style checked. Returns true when one was picked.
fn block_rows(ui: &mut egui::Ui, frame: &BarFrame<'_>, buffer: &mut String, output: &mut BarOutput) -> bool {
    let caret = caret_byte(ui.ctx(), frame.editor_id, buffer);
    let current = block_label(buffer, caret);
    let mut picked = None;
    for row in &BLOCK_ROWS {
        let kind = if row.label == current { MenuRowKind::Checked } else { MenuRowKind::Default };
        let icon = if kind == MenuRowKind::Checked { None } else { Some(row.icon) };
        if widgets::menu_row(ui, kind, icon, row.label, row.shortcut).clicked() {
            picked = Some(row.choice);
        }
    }
    let Some(choice) = picked else { return false };
    let id = frame.editor_id;
    output.is_changed |= match choice {
        BlockChoice::Style(style) => edit_source(ui.ctx(), id, buffer, |text, selection| {
            edit::set_block_style(text, selection, style)
        }),
        BlockChoice::CodeBlock => edit_source(ui.ctx(), id, buffer, insert_code_block),
    };
    true
}

/// The block-style name of the caret's line, as the dropdown button shows it.
fn block_label(text: &str, caret: usize) -> &'static str {
    let infos = lines(text);
    let Some(line) = infos.get(line_at(&infos, caret.min(text.len()))) else { return "Paragraph" };
    match line.kind {
        LineKind::Heading(HeadingLevel::One) => "Heading 1",
        LineKind::Heading(HeadingLevel::Two) => "Heading 2",
        LineKind::Heading(HeadingLevel::Three) => "Heading 3",
        LineKind::Paragraph(TextSize::Small) => "Small text",
        LineKind::Quote => "Quote",
        LineKind::Callout(_) => "Callout",
        LineKind::CodeFence { .. } | LineKind::CodeLine => "Code block",
        LineKind::Bullet(_) => "Bulleted list",
        LineKind::Numbered(_) => "Numbered list",
        LineKind::Check { .. } => "Checklist",
        LineKind::Video => "Video",
        LineKind::Paragraph(_)
        | LineKind::Divider
        | LineKind::ToggleStart { .. }
        | LineKind::ToggleEnd
        | LineKind::TableHeader
        | LineKind::TableDelimiter
        | LineKind::TableRow => "Paragraph",
    }
}

/// Replaces the selection with a fenced code block on lines of its own and puts the caret inside it.
fn insert_code_block(text: &str, selection: Selection) -> edit::Edited {
    let start = selection.start();
    let end = selection.end();
    let is_line_start = start == 0 || text[..start].ends_with('\n');
    let is_line_end = end == text.len() || text[end..].starts_with('\n');
    let before = if is_line_start { "" } else { "\n" };
    let after = if is_line_end { "" } else { "\n" };
    let inserted = format!("{before}{CODE_BLOCK}{after}");
    let mut edited = String::with_capacity(text.len() + inserted.len());
    edited.push_str(&text[..start]);
    edited.push_str(&inserted);
    edited.push_str(&text[end..]);
    let caret = start + before.len() + CODE_BLOCK_CARET;
    edit::Edited { text: edited, selection: Selection::caret(caret) }
}

/// Sets `style` on the selected lines, or puts them back to body text when the caret's line already has it, so a
/// second click undoes the first.
fn toggle_block(text: &str, selection: Selection, style: BlockStyle) -> edit::Edited {
    let style = if caret_line_has(text, selection.head, style) { BlockStyle::Body } else { style };
    edit::set_block_style(text, selection, style)
}

fn caret_line_has(text: &str, caret: usize, style: BlockStyle) -> bool {
    let infos = lines(text);
    let Some(line) = infos.get(line_at(&infos, caret.min(text.len()))) else { return false };
    match (style, line.kind) {
        (BlockStyle::Heading(level), LineKind::Heading(line_level)) => level == line_level,
        (BlockStyle::Bullet, LineKind::Bullet(_))
        | (BlockStyle::Check, LineKind::Check { .. })
        | (BlockStyle::Quote, LineKind::Quote)
        | (BlockStyle::Numbered, LineKind::Numbered(_)) => true,
        _ => false,
    }
}

/// The palette for text colour or highlight. Returns true when a colour was picked.
fn color_row(
    ui: &mut egui::Ui,
    frame: &BarFrame<'_>,
    attribute: ColorAttribute,
    buffer: &mut String,
    output: &mut BarOutput,
) -> bool {
    let colors: &[PaletteColor; 6] = match attribute {
        ColorAttribute::Text => &TEXT_COLORS,
        ColorAttribute::Highlight => &HIGHLIGHT_COLORS,
    };
    let mut is_picked = false;
    for name in colors {
        let color = ColorRef::Palette { name: *name };
        if !swatch(ui, color, frame.project).clicked() {
            continue;
        }
        let edit = |text: &str, selection| edit::set_color(text, selection, attribute, color);
        output.is_changed |= edit_source(ui.ctx(), frame.editor_id, buffer, edit);
        is_picked = true;
    }
    is_picked
}

fn swatch(ui: &mut egui::Ui, color: ColorRef, project: &ProjectInfo) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIDE), Sense::click());
    let fill = color32(color.fill(Theme::Light, &project.colors));
    let chip = rect.shrink(2.0);
    ui.painter().rect_filled(chip, theme::RADIUS_SM, fill);
    ui.painter().rect_stroke(chip, theme::RADIUS_SM, Stroke::new(1.0, theme::border()), egui::StrokeKind::Inside);
    if response.hovered() {
        let ring = Stroke::new(2.0, theme::accent());
        ui.painter().rect_stroke(rect, theme::RADIUS_MD, ring, egui::StrokeKind::Inside);
    }
    response.tooltip(&color.to_string())
}

/// DR5.1.3: a long note suggests becoming a page. Returns whether its button was clicked.
fn long_note_hint(ui: &mut egui::Ui, words: usize) -> bool {
    let text = format!("{words} words. A page holds long text better.");
    ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    let size = widgets::ButtonSize::Small;
    widgets::button(ui, widgets::ButtonKind::Secondary, size, None, "Convert to page").clicked()
}

/// "Paragraph ▾": the caret line's block style; a click opens the dropdown.
fn block_button(ui: &mut egui::Ui, label: &str, is_open: bool) -> egui::Response {
    dropdown_button(ui, label, BLOCK_BUTTON_WIDTH, is_open, "Block style")
}

/// A bar button with a label and a caret ("24 ▾"); a click opens a list under it.
fn dropdown_button(ui: &mut egui::Ui, label: &str, width: f32, is_open: bool, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, BUTTON_SIDE), Sense::click());
    let fill = if is_open || response.is_pointer_button_down_on() {
        theme::bg_pressed()
    } else if response.hovered() {
        theme::bg_hover()
    } else {
        theme::bg_input()
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    let text_pos = pos2(rect.left() + BLOCK_BUTTON_PADDING, rect.center().y);
    painter.text(text_pos, Align2::LEFT_CENTER, label, theme::regular(theme::UI_MD), theme::text_primary());
    let caret_center = pos2(rect.right() - BLOCK_BUTTON_PADDING - CARET_SIDE / 2.0, rect.center().y);
    let caret = Rect::from_center_size(caret_center, Vec2::splat(CARET_SIDE));
    icons::paint(painter, caret, Icon::CaretDown, theme::icon_secondary());
    response.tooltip(tooltip)
}

/// A 32 px bar button; `is_on` is the pressed fill, `has_dropdown` the kit's small corner marker.
fn icon_button(ui: &mut egui::Ui, bar_button: &BarButton, is_on: bool, has_dropdown: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(BUTTON_SIDE), Sense::click());
    let fill = if is_on || response.is_pointer_button_down_on() {
        theme::bg_pressed()
    } else if response.hovered() {
        theme::bg_hover()
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
    paint_icon(ui, rect, bar_button.icon, theme::icon_default());
    if has_dropdown {
        // A 4 px triangle in the bottom-right corner, like the kit's dropdown marker.
        let corner = rect.right_bottom() + vec2(-4.0, -4.0);
        let points = vec![corner, corner + vec2(-4.0, 0.0), corner + vec2(0.0, -4.0)];
        ui.painter().add(egui::Shape::convex_polygon(points, theme::icon_secondary(), Stroke::NONE));
    }
    response.tooltip(bar_button.label)
}

fn paint_icon(ui: &egui::Ui, rect: Rect, icon: Icon, color: egui::Color32) {
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE)), icon, color);
}

fn divider(ui: &mut egui::Ui) {
    widgets::vertical_separator(ui, theme::ICON_SIZE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_block_lands_on_its_own_lines_with_the_caret_inside() {
        let edited = insert_code_block("abc", Selection::caret(3));
        assert_eq!(edited.text, "abc\n```\n\n```");
        assert_eq!(edited.selection, Selection::caret(8));
        let edited = insert_code_block("", Selection::caret(0));
        assert_eq!(edited.text, "```\n\n```");
        assert_eq!(edited.selection, Selection::caret(4));
    }

    #[test]
    fn a_code_block_in_the_middle_of_a_line_splits_it() {
        let edited = insert_code_block("ab", Selection::caret(1));
        assert_eq!(edited.text, "a\n```\n\n```\nb");
    }

    #[test]
    fn the_link_popover_follows_the_caret_and_keeps_its_link_while_the_field_has_the_keyboard() {
        let text = "a [one](https://x.y) b [two](https://z.w)";
        let idle = BarState::default();
        assert_eq!(link_anchor(&idle, text, 0), None);
        assert_eq!(link_anchor(&idle, text, 5), Some(3));
        assert_eq!(link_anchor(&idle, text, 25), Some(24));
        // Typing in the field leaves the caret wherever it was; the stored link wins.
        let typing = BarState { link_anchor: Some(3), ..Default::default() };
        assert_eq!(link_anchor(&typing, text, 25), Some(3));
        // A stored link that is gone (removed, or the text changed) falls back to the caret.
        assert_eq!(link_anchor(&typing, "no links", 2), None);
    }

    #[test]
    fn editing_a_links_address_keeps_the_selection_inside_the_text() {
        let text = "see [docs](https://old.example) now";
        let selection = Selection::new(6, 8);
        let edited = edit_link(text, selection, |text| span_edit::set_link_url(text, 5, "https://new.example"));
        assert_eq!(edited.text, "see [docs](https://new.example) now");
        assert_eq!(edited.selection, selection);
        let removed = edit_link(text, Selection::caret(text.len()), |text| span_edit::remove_link(text, 5));
        assert_eq!(removed.text, "see docs now");
        assert_eq!(removed.selection, Selection::caret(removed.text.len()));
        let untouched = edit_link("plain", Selection::caret(2), |text| span_edit::remove_link(text, 2));
        assert_eq!((untouched.text.as_str(), untouched.selection), ("plain", Selection::caret(2)));
    }

    #[test]
    fn the_weight_button_names_the_weight_or_shows_its_number() {
        assert_eq!(weight_label(None), "Weight");
        assert_eq!(weight_label(Some(600)), "Semibold");
        assert_eq!(weight_label(Some(650)), "650");
    }

    #[test]
    fn the_selected_words_are_quoted_from_where_they_begin_in_characters() {
        let text = "Año oscuro, too dark";
        let start = text.find("too").unwrap();
        let quote = quote_of_selection(text, Selection::new(start, text.len())).unwrap();
        assert_eq!((quote.text.as_str(), quote.start), ("too dark", 12), "characters, not bytes");
        let backwards = quote_of_selection(text, Selection::new(text.len(), start)).unwrap();
        assert_eq!(backwards, quote, "a selection made right to left is the same words");
    }

    #[test]
    fn a_caret_blank_words_or_a_bad_offset_quote_nothing_and_a_long_selection_is_cut() {
        assert_eq!(quote_of_selection("too dark", Selection::caret(3)), None);
        assert_eq!(quote_of_selection("too   dark", Selection::new(3, 6)), None, "only spaces");
        assert_eq!(quote_of_selection("año", Selection::new(1, 2)), None, "inside a character");
        assert_eq!(quote_of_selection("año", Selection::new(0, 99)), None, "past the end");
        let long = "x".repeat(MAX_QUOTE_CHARS + 50);
        let quote = quote_of_selection(&long, Selection::new(0, long.len())).unwrap();
        assert_eq!(quote.text.chars().count(), MAX_QUOTE_CHARS);
    }

    const EDITOR: &str = "test-editor";

    /// Runs one frame of the bar over a card, with `selected` (a range of characters) selected in the editor, and
    /// returns what the bar did.
    fn bar_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        can_comment: bool,
        selected: std::ops::Range<usize>,
    ) -> BarOutput {
        use eframe::egui::text::{CCursor, CCursorRange};
        let editor_id = egui::Id::unique(EDITOR);
        let mut state = egui::text_edit::TextEditState::default();
        let range = CCursorRange::two(CCursor::new(selected.start), CCursor::new(selected.end));
        state.cursor.set_char_range(Some(range));
        state.store(ctx, editor_id);
        let project = ProjectInfo::default();
        let card = Rect::from_min_size(pos2(100.0, 200.0), vec2(300.0, 80.0));
        let frame = BarFrame { editor_id, card, project: &project, board: 1, note_words: None, can_comment };
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0)));
        let input = egui::RawInput { screen_rect, events, ..Default::default() };
        let mut buffer = "too dark for the cover".to_owned();
        let mut output = None;
        let mut full = ctx.run_ui(input, |_| output = Some(show(ctx, &frame, &mut buffer)));
        full.textures_delta.clear(); // no renderer in tests
        output.expect("the frame ran")
    }

    /// Clicks the bar's last button (Comment): the pointer moves there, then presses, then lets go.
    fn click_the_comment_button(ctx: &egui::Context, can_comment: bool, selected: std::ops::Range<usize>) -> BarOutput {
        bar_frame(ctx, vec![], can_comment, selected.clone());
        let area = ctx.memory(|memory| memory.area_rect(layer(egui::Id::unique(EDITOR)).id)).expect("the bar was shown");
        // The last button ends a few points inside the bar's right edge.
        let at = pos2(area.right() - 22.0, area.center().y);
        let button = egui::PointerButton::Primary;
        let event = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
        bar_frame(ctx, vec![egui::Event::PointerMoved(at)], can_comment, selected.clone());
        bar_frame(ctx, vec![event(true)], can_comment, selected.clone());
        bar_frame(ctx, vec![event(false)], can_comment, selected)
    }

    #[test]
    fn a_click_on_the_comment_button_hands_over_the_selected_words() {
        let ctx = egui::Context::default();
        let output = click_the_comment_button(&ctx, true, 4..8);
        assert_eq!(output.comment_quote, Some(TextQuote { text: "dark".into(), start: 4 }));
        assert!(output.commands.is_empty() && !output.is_changed, "the text itself is not touched");
    }

    #[test]
    fn with_no_words_selected_or_a_text_that_cannot_be_quoted_the_comment_button_does_nothing() {
        let no_words = click_the_comment_button(&egui::Context::default(), true, 4..4);
        assert_eq!(no_words.comment_quote, None, "a caret quotes nothing");
        let page = click_the_comment_button(&egui::Context::default(), false, 4..8);
        assert_eq!(page.comment_quote, None, "the button is greyed out where the text can't be quoted");
    }

    #[test]
    fn the_family_list_has_the_bundled_families_once_and_a_long_name_is_cut_for_the_button() {
        let families = family_choices(&ProjectInfo::default());
        assert_eq!(families, vec!["Inter".to_owned(), "Geist Mono".to_owned(), "Geist".to_owned()]);
        assert_eq!(shortened("Inter"), "Inter");
        assert_eq!(shortened("Playfair Display"), "Playfair Di…");
    }

    #[test]
    fn the_block_button_names_the_caret_lines_style() {
        let text = "# Title\nbody\n- item\n> quote";
        assert_eq!(block_label(text, 2), "Heading 1");
        assert_eq!(block_label(text, 10), "Paragraph");
        assert_eq!(block_label(text, 16), "Bulleted list");
        assert_eq!(block_label(text, text.len()), "Quote");
    }
}
