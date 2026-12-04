//! The tips on the board after the onboarding (pen O-06, `Onboarding/CoachMark`): three dark cards, one at a time,
//! each pointing at a part of the board's chrome with an accent ring around it. Always dark, like the menus and
//! tooltips of `docs/design/menus-and-bars.md`.
//!
//! The parts note where they were drawn this frame ([`note_target`]); a tip whose part isn't on screen (Home is
//! open, the interface is hidden, Motion's own bars) waits until it is.

use crate::app::FrankApp;
use crate::i18n::{tr, trf};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align, Color32, Id, Key, Layout, Order, Pos2, Rect, RichText, Stroke, Ui, pos2, vec2};

/// The card: 300 wide, 16 px inside, radius 12, 12 px between its lines, 12 px from the part it points at.
const CARD_WIDTH: f32 = 300.0;
const CARD_PADDING: i8 = 16;
const CARD_RADIUS: u8 = 12;
const CARD_GAP: f32 = 12.0;
const DISTANCE: f32 = 12.0;
/// The pointer between the card and the part: 16 × 8.
const POINTER_WIDTH: f32 = 16.0;
const POINTER_HEIGHT: f32 = 8.0;
/// The ring around the part: 2 px of the accent, 6 px out from it.
const RING_WIDTH: f32 = 2.0;
const RING_OUTSET: f32 = 6.0;
/// Space kept between a card and the window's edges.
const EDGE: f32 = 12.0;

/// A part of the board's chrome a tip points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Target {
    Toolbar,
    ModeSwitcher,
    Share,
}

/// The tips, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tip {
    Toolbar,
    Modes,
    Share,
}

impl Tip {
    const ALL: [Tip; 3] = [Tip::Toolbar, Tip::Modes, Tip::Share];

    pub(crate) fn first() -> Tip {
        Tip::Toolbar
    }

    fn index(self) -> usize {
        Tip::ALL.iter().position(|tip| *tip == self).unwrap_or(0)
    }

    fn next(self) -> Option<Tip> {
        Tip::ALL.get(self.index() + 1).copied()
    }

    fn target(self) -> Target {
        match self {
            Tip::Toolbar => Target::Toolbar,
            Tip::Modes => Target::ModeSwitcher,
            Tip::Share => Target::Share,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Tip::Toolbar => "Add anything to the board",
            Tip::Modes => "Switch modes",
            Tip::Share => "Share and connect agents",
        }
    }

    fn body(self) -> &'static str {
        match self {
            Tip::Toolbar => {
                "Pick a tool here, or drop images, videos, GIFs and PDFs from your computer. Paste a link to make \
                 a card."
            }
            Tip::Modes => "Draft for boards and story, Design for web pages, Motion to animate a frame.",
            Tip::Share => "Share a board live, or copy the MCP config so your agent works here with you.",
        }
    }

    /// Whether the card sits above its part (the toolbar at the bottom) or below it (the top bar).
    fn is_above(self) -> bool {
        self == Tip::Toolbar
    }
}

/// Records where `target` was drawn this frame, for the tip that points at it.
pub(crate) fn note_target(ctx: &egui::Context, target: Target, rect: Rect) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| data.insert_temp(target_id(target), (frame, rect)));
}

fn target_id(target: Target) -> Id {
    Id::unique(("fc-onboarding-target", target))
}

/// Where `target` was drawn this frame, if it was.
fn target_rect(ctx: &egui::Context, target: Target) -> Option<Rect> {
    let frame = ctx.cumulative_frame_nr();
    let noted: Option<(u64, Rect)> = ctx.data(|data| data.get_temp(target_id(target)));
    noted.filter(|(noted_frame, _)| *noted_frame == frame).map(|(_, rect)| rect)
}

/// Draws the tip that runs, over the board, and moves on when Next or Skip tips is clicked (Escape skips).
pub(crate) fn show_tips(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(tip) = app.onboarding_ui.tip else { return };
    if super::covers_window(app) {
        return;
    }
    let Some(target) = target_rect(ctx, tip.target()) else { return };
    if ctx.input(|input| input.key_pressed(Key::Escape)) {
        app.onboarding_ui.tip = None;
        return;
    }
    let ring = target.expand(RING_OUTSET);
    let ring_layer = egui::LayerId::new(Order::Tooltip, Id::unique("fc-onboarding-ring"));
    let ring_painter = ctx.layer_painter(ring_layer);
    let ring_radius = (ring.height() / 2.0).min(14.0);
    let ring_stroke = Stroke::new(RING_WIDTH, theme::accent());
    ring_painter.rect_stroke(ring, ring_radius, ring_stroke, egui::StrokeKind::Outside);
    let height = card_height(ctx, tip);
    let card = place_card(ctx.content_rect(), ring, tip.is_above(), height);
    let mut choice = None;
    egui::Area::new(Id::unique("fc-onboarding-tip"))
        .order(Order::Tooltip)
        .fixed_pos(card.min)
        .constrain(false)
        .show(ctx, |ui| choice = card_ui(ui, tip));
    paint_pointer(&ctx.layer_painter(ring_layer), card, ring, tip.is_above());
    match choice {
        Some(Choice::Next) => app.onboarding_ui.tip = tip.next(),
        Some(Choice::Skip) => app.onboarding_ui.tip = None,
        None => {}
    }
}

/// What a tip's buttons ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Next,
    Skip,
}

/// The card's height, from its last frame (the first frame guesses).
fn card_height(ctx: &egui::Context, tip: Tip) -> f32 {
    let id = Id::unique(("fc-onboarding-tip-height", tip.index()));
    ctx.data(|data| data.get_temp(id)).unwrap_or(160.0)
}

/// The card's rect: centred on the part, above or below it, kept inside the window.
fn place_card(window: Rect, ring: Rect, is_above: bool, height: f32) -> Rect {
    let left = (ring.center().x - CARD_WIDTH / 2.0).clamp(window.left() + EDGE, window.right() - EDGE - CARD_WIDTH);
    let top = if is_above {
        ring.top() - DISTANCE - POINTER_HEIGHT - height
    } else {
        ring.bottom() + DISTANCE + POINTER_HEIGHT
    };
    Rect::from_min_size(pos2(left, top), vec2(CARD_WIDTH, height))
}

/// The card's content: "1 of 3", the title, the body, Skip tips and Next (Done on the last).
fn card_ui(ui: &mut Ui, tip: Tip) -> Option<Choice> {
    let palette = theme::palette();
    let frame = egui::Frame::new()
        .fill(palette.bg_tooltip)
        .corner_radius(CARD_RADIUS)
        .shadow(theme::shadow_lg())
        .inner_margin(egui::Margin::same(CARD_PADDING));
    let mut choice = None;
    let response = frame.show(ui, |ui| {
        let inner = CARD_WIDTH - 2.0 * f32::from(CARD_PADDING);
        ui.set_width(inner);
        ui.spacing_mut().item_spacing = vec2(0.0, CARD_GAP);
        let count = trf("{} of {}", &[&(tip.index() + 1), &Tip::ALL.len()]);
        ui.label(text(&count, theme::medium(theme::UI_XS), palette.text_on_tooltip_secondary));
        ui.label(text(tr(tip.title()), theme::semibold(theme::UI_LG), palette.text_on_tooltip));
        let body = text(tr(tip.body()), theme::regular(theme::UI_MD), palette.text_on_tooltip_secondary);
        ui.add(egui::Label::new(body).wrap());
        ui.horizontal(|ui| {
            ui.set_width(inner);
            let skip_label = text(tr("Skip tips"), theme::regular(theme::UI_SM), palette.text_on_tooltip_secondary);
            let skip = egui::Button::new(skip_label).frame(false);
            if ui.add(skip).clicked() {
                choice = Some(Choice::Skip);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if tip.next().is_some() { "Next" } else { "Done" };
                if widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, label).clicked() {
                    choice = Some(Choice::Next);
                }
            });
        });
    });
    let height = response.response.rect.height();
    ui.ctx().data_mut(|data| data.insert_temp(Id::unique(("fc-onboarding-tip-height", tip.index())), height));
    choice
}

fn text(words: &str, font: egui::FontId, color: Color32) -> RichText {
    RichText::new(words).font(font).color(color)
}

/// The small triangle from the card's edge towards the part.
fn paint_pointer(painter: &egui::Painter, card: Rect, ring: Rect, is_above: bool) {
    let x = ring.center().x.clamp(card.left() + CARD_WIDTH * 0.1, card.right() - CARD_WIDTH * 0.1);
    let half = POINTER_WIDTH / 2.0;
    let points: [Pos2; 3] = if is_above {
        [pos2(x - half, card.bottom()), pos2(x + half, card.bottom()), pos2(x, card.bottom() + POINTER_HEIGHT)]
    } else {
        [pos2(x - half, card.top()), pos2(x + half, card.top()), pos2(x, card.top() - POINTER_HEIGHT)]
    };
    let fill = theme::palette().bg_tooltip;
    painter.add(egui::Shape::convex_polygon(points.to_vec(), fill, Stroke::NONE));
}
