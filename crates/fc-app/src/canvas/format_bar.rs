//! The text toolbar above a card while its rich text is edited: inline marks (DR6.3), block styles (DR6.2),
//! centring (DR6.4), text colour and highlight (DR6.3, from the shared palette DR6.1), a link (DR6.8), emoji
//! (DR6.9), the project's hashtag setting (DR6.10), and the suggestion to turn a long note into a page (DR5.1.3).
//!
//! The bar edits the editor's buffer only (`richtext::editor::edit_source`), with the same pure functions as the
//! keyboard shortcuts; the canvas editor stores the change with the card's update command like any keystroke. The
//! hashtag switch is a project setting and comes back as a `Command::Project`.
//!
//! The editor keeps keyboard focus while the pointer is over the bar's layer ([`layer`]).

use crate::icons::{self, Icon};
use crate::richtext::editor::{caret_byte, edit_source, open_emoji_picker};
use crate::richtext::look::color32;
use crate::theme;
use eframe::egui::{self, LayerId, Margin, Order, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::{HIGHLIGHT_COLORS, PaletteColor, TEXT_COLORS, Theme};
use fc_core::project_info::{ProjectCommand, ProjectInfo, ProjectUpdate};
use fc_core::richtext::edit::{self, BlockStyle, ColorAttribute, InlineMark, Selection, line_at};
use fc_core::richtext::lines::{LineKind, lines};
use fc_core::richtext::HeadingLevel;
use fc_core::{BoardId, Command};

/// Side of a button (screen points, 4 px grid).
const BUTTON_SIDE: f32 = 28.0;
const ICON_SIDE: f32 = 16.0;
/// Space between the bar and the card's top edge.
pub const BAR_GAP: f32 = 8.0;
/// Inner padding of the bar.
const BAR_PADDING: i8 = 4;
/// Side of a colour swatch in the colour row.
const SWATCH_SIDE: f32 = 20.0;
const DIVIDER_HEIGHT: f32 = 16.0;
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
    /// Shows or hides the row of text and highlight colours.
    Colors,
    Emoji,
    Hashtags,
}

struct BarButton {
    icon: Icon,
    label: &'static str,
    action: BarAction,
}

const fn button(icon: Icon, label: &'static str, action: BarAction) -> BarButton {
    BarButton { icon, label, action }
}

/// The buttons, in groups separated by a divider.
const GROUPS: [&[BarButton]; 4] = [
    &[
        button(Icon::TextB, "Bold (Ctrl+B)", BarAction::Mark(InlineMark::Bold)),
        button(Icon::TextItalic, "Italic (Ctrl+I)", BarAction::Mark(InlineMark::Italic)),
        button(Icon::TextUnderline, "Underline (Ctrl+U)", BarAction::Mark(InlineMark::Underline)),
        button(Icon::TextStrikethrough, "Strikethrough (Ctrl+Shift+X)", BarAction::Mark(InlineMark::Strike)),
        button(Icon::Code, "Inline code", BarAction::Mark(InlineMark::Code)),
    ],
    &[
        button(Icon::TextHOne, "Large heading (Ctrl+Shift+1)", BarAction::Block(BlockStyle::Heading(HeadingLevel::One))),
        button(Icon::TextHTwo, "Heading (Ctrl+Shift+2)", BarAction::Block(BlockStyle::Heading(HeadingLevel::Two))),
        button(Icon::ListBullets, "Bulleted list", BarAction::Block(BlockStyle::Bullet)),
        button(Icon::ListChecks, "Checklist", BarAction::Block(BlockStyle::Check)),
        button(Icon::Quotes, "Quote", BarAction::Block(BlockStyle::Quote)),
        button(Icon::TextAlignCenter, "Centre (Ctrl+\\)", BarAction::Center),
    ],
    &[
        button(Icon::Palette, "Text colour and highlight", BarAction::Colors),
        button(Icon::Link, "Link (Ctrl+K)", BarAction::Link),
        button(Icon::Smiley, "Emoji", BarAction::Emoji),
    ],
    &[button(Icon::Hash, "Show #words as tags in this project", BarAction::Hashtags)],
];

/// The editor the bar acts on, and where.
pub struct BarFrame<'a> {
    pub editor_id: egui::Id,
    /// The card's box on screen; the bar sits above it.
    pub card: Rect,
    pub project: &'a ProjectInfo,
    pub board: BoardId,
    /// Words in a note's text, for the long-note suggestion. `None` for other cards.
    pub note_words: Option<usize>,
}

/// What the bar did this frame.
pub struct BarOutput {
    /// The bar's layer, for `RichEditor::keeps_focus_over`.
    pub layer: LayerId,
    pub is_changed: bool,
    /// Commands outside the text (the hashtag setting).
    pub commands: Vec<Command>,
    /// The long-note suggestion's button was clicked: the editor stores the text, then converts the note into a
    /// page (DR5.1.3, `arrange_menu::convert_note_to_page`).
    pub wants_page: bool,
}

/// Remembered between frames: is the colour row open.
#[derive(Clone, Copy, Default)]
struct BarState {
    is_color_row_open: bool,
}

/// The bar's layer for the editor `editor_id`.
pub fn layer(editor_id: egui::Id) -> LayerId {
    LayerId::new(Order::Foreground, editor_id.with("rich_text_bar"))
}

/// Shows the bar above `frame.card` and applies its clicks to `buffer`.
pub fn show(ctx: &egui::Context, frame: &BarFrame<'_>, buffer: &mut String) -> BarOutput {
    let bar_layer = layer(frame.editor_id);
    let state_id = frame.editor_id.with("rich_text_bar_state");
    let mut state: BarState = ctx.data(|data| data.get_temp(state_id)).unwrap_or_default();
    let mut output = BarOutput { layer: bar_layer, is_changed: false, commands: Vec::new(), wants_page: false };
    let rows = bar_rows(state.is_color_row_open, frame.note_words);
    let height = rows * BUTTON_SIDE + (rows - 1.0) * 4.0 + 2.0 * f32::from(BAR_PADDING);
    let at = Pos2::new(frame.card.left(), frame.card.top() - BAR_GAP - height);
    egui::Area::new(bar_layer.id).order(bar_layer.order).fixed_pos(at).constrain(true).show(ctx, |ui| {
        theme::island_frame().inner_margin(Margin::same(BAR_PADDING)).outer_margin(Margin::ZERO).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            ui.horizontal(|ui| button_row(ui, frame, &mut state, buffer, &mut output));
            if state.is_color_row_open {
                ui.horizontal(|ui| color_row(ui, frame, buffer, &mut output));
            }
            if let Some(words) = frame.note_words.filter(|words| *words > LONG_NOTE_WORDS) {
                ui.horizontal(|ui| output.wants_page = long_note_hint(ui, words));
            }
        });
    });
    ctx.data_mut(|data| data.insert_temp(state_id, state));
    output
}

fn bar_rows(is_color_row_open: bool, note_words: Option<usize>) -> f32 {
    let has_hint = note_words.is_some_and(|words| words > LONG_NOTE_WORDS);
    1.0 + f32::from(u8::from(is_color_row_open)) + f32::from(u8::from(has_hint))
}

fn button_row(
    ui: &mut egui::Ui,
    frame: &BarFrame<'_>,
    state: &mut BarState,
    buffer: &mut String,
    output: &mut BarOutput,
) {
    let caret = caret_byte(ui.ctx(), frame.editor_id, buffer);
    for (index, group) in GROUPS.iter().enumerate() {
        if index > 0 {
            divider(ui);
        }
        for bar_button in group.iter() {
            let is_on = is_on(bar_button.action, frame, state, buffer, caret);
            if !icon_button(ui, bar_button, is_on).clicked() {
                continue;
            }
            run(bar_button.action, frame, state, buffer, output, ui.ctx());
        }
    }
}

/// Is the button's state on: the colour row open, hashtags shown, the caret's line in that block style.
fn is_on(action: BarAction, frame: &BarFrame<'_>, state: &BarState, buffer: &str, caret: usize) -> bool {
    match action {
        BarAction::Colors => state.is_color_row_open,
        BarAction::Hashtags => frame.project.uses_hashtags,
        BarAction::Block(style) => caret_line_has(buffer, caret, style),
        BarAction::Mark(_) | BarAction::Center | BarAction::Link | BarAction::Emoji => false,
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
        BarAction::Mark(mark) => {
            output.is_changed |= edit_source(ctx, id, buffer, |text, selection| edit::toggle_mark(text, selection, mark));
        }
        BarAction::Block(style) => {
            output.is_changed |= edit_source(ctx, id, buffer, |text, selection| toggle_block(text, selection, style));
        }
        BarAction::Center => output.is_changed |= edit_source(ctx, id, buffer, edit::toggle_center),
        BarAction::Link => output.is_changed |= edit_source(ctx, id, buffer, edit::insert_link),
        BarAction::Colors => state.is_color_row_open = !state.is_color_row_open,
        BarAction::Emoji => open_emoji_picker(ctx, id, buffer),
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

fn color_row(ui: &mut egui::Ui, frame: &BarFrame<'_>, buffer: &mut String, output: &mut BarOutput) {
    let rows: [(ColorAttribute, &[PaletteColor; 6], &str); 2] =
        [(ColorAttribute::Text, &TEXT_COLORS, "Text"), (ColorAttribute::Highlight, &HIGHLIGHT_COLORS, "Highlight")];
    for (index, (attribute, colors, label)) in rows.into_iter().enumerate() {
        if index > 0 {
            divider(ui);
        }
        ui.label(egui::RichText::new(label).color(theme::text_secondary()));
        for name in colors {
            let color = ColorRef::Palette { name: *name };
            if !swatch(ui, color, frame.project).clicked() {
                continue;
            }
            let edit = |text: &str, selection| edit::set_color(text, selection, attribute, color);
            output.is_changed |= edit_source(ui.ctx(), frame.editor_id, buffer, edit);
        }
    }
}

fn swatch(ui: &mut egui::Ui, color: ColorRef, project: &ProjectInfo) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIDE), Sense::click());
    let fill = color32(color.fill(Theme::Light, &project.colors));
    ui.painter().circle_filled(rect.center(), SWATCH_SIDE * 0.5 - 2.0, fill);
    if response.hovered() {
        ui.painter().circle_stroke(rect.center(), SWATCH_SIDE * 0.5, Stroke::new(1.0, theme::border_strong()));
    }
    response.on_hover_text(color.to_string())
}

/// DR5.1.3: a long note suggests becoming a page. Returns whether its button was clicked.
fn long_note_hint(ui: &mut egui::Ui, words: usize) -> bool {
    let text = format!("{words} words. A page holds long text better.");
    ui.label(egui::RichText::new(text).color(theme::text_secondary()));
    ui.button("Convert to page").clicked()
}

fn icon_button(ui: &mut egui::Ui, bar_button: &BarButton, is_on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(BUTTON_SIDE), Sense::click());
    let fill = if is_on || response.is_pointer_button_down_on() {
        theme::bg_pressed()
    } else if response.hovered() {
        theme::bg_hover()
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    let color = if is_on || response.hovered() { theme::text_primary() } else { theme::text_secondary() };
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIDE)), bar_button.icon, color);
    response.on_hover_text(bar_button.label)
}

fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, BUTTON_SIDE), Sense::hover());
    let y = rect.center().y;
    ui.painter().vline(rect.center().x, (y - DIVIDER_HEIGHT * 0.5)..=(y + DIVIDER_HEIGHT * 0.5), (1.0, theme::border()));
}
