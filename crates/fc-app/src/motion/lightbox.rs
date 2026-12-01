//! The lightbox of a frame preview card on Draft (MO28, pen D-15/D-16): double-click the card and the frame opens
//! centred over the darkened board, playing when it is a composition. The bottom bar has the name, "1 of N" with
//! previous and next (the board's other preview cards), "Edit in Motion" (or "Edit in Design" for a still frame),
//! fullscreen and close. Esc closes it. Nothing here changes the board.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::media::frame_preview::{PreviewFrame, PreviewKey, PreviewRequest};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize};
use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};
use fc_core::{BoardId, Id, ItemKind};

/// Where the "Open in Draft" action of the Send to Draft toast is read back.
pub const OPEN_DRAFT: &str = "motion-open-draft";
/// The share of the window the picture may take.
const PICTURE_SHARE: f32 = 0.8;
const BAR_HEIGHT: f32 = 48.0;
/// Longest side the lightbox's picture renders at (px).
// ponytail: 640 px keeps a 48-frame loop near 60 MB; a big window shows it a little soft.
pub const LIGHTBOX_SIDE: u32 = 640;

#[derive(Default)]
pub struct LightboxState {
    /// The preview card shown, on the open board.
    pub item: Option<Id>,
    pub is_fullscreen: bool,
    /// The Draft board the last Send to Draft put its card on ("Open in Draft").
    pub sent_to: Option<BoardId>,
}

/// Opens the lightbox on a preview card of the open board.
pub fn open(app: &mut FrankApp, item: Id) {
    app.motion_ui.lightbox.item = Some(item);
}

/// What the bar asks for.
enum Action {
    Close,
    Step(isize),
    Edit { board: BoardId, frame: Id },
    ToggleFullscreen,
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if crate::toast::take_clicked(ctx, OPEN_DRAFT)
        && let Some(board) = app.motion_ui.lightbox.sent_to.take()
    {
        super::leave(app);
        app.open_board(board);
    }
    let Some(item) = app.motion_ui.lightbox.item else { return };
    let Some(ItemKind::FramePreview(preview)) = app.doc.item(item).map(|found| found.kind.clone()) else {
        app.motion_ui.lightbox.item = None;
        return;
    };
    let cards = preview_cards(app);
    let position = cards.iter().position(|card| *card == item).unwrap_or(0);
    let screen = ctx.content_rect();
    let mut action = None;
    egui::Area::new(egui::Id::unique("motion-lightbox"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, scrim) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(rect, 0.0, theme::overlay_scrim());
            if scrim.clicked() {
                action = Some(Action::Close);
            }
            let Some(space) = app.ws.board(preview.board) else { return };
            let source = &space.doc;
            let room = vec2(rect.width() * PICTURE_SHARE, (rect.height() - BAR_HEIGHT) * PICTURE_SHARE);
            let frame_size = source.item(preview.frame).map_or(Vec2::splat(1.0), |frame| theme::vec(frame.transform.size));
            let fit = (room.x / frame_size.x.max(1.0)).min(room.y / frame_size.y.max(1.0));
            let picture = Rect::from_center_size(pos2(rect.center().x, rect.center().y - BAR_HEIGHT * 0.5), frame_size * fit);
            let request = PreviewRequest {
                key: PreviewKey { board: preview.board, frame: preview.frame },
                source,
                display_px: (LIGHTBOX_SIDE as f32).min(picture.width().max(picture.height()) * ctx.pixels_per_point()),
                wants_play: !theme::prefers_reduced_motion(ctx),
                is_hovered: true,
            };
            match app.media.frame_previews.frame(ctx, &request) {
                PreviewFrame::Ready { texture, .. } => {
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(texture, picture, uv, egui::Color32::WHITE);
                }
                PreviewFrame::Loading => {
                    ui.painter().rect_filled(picture, theme::RADIUS_LG, widgets::skeleton_color());
                }
                PreviewFrame::Missing(reason) => {
                    let font = theme::regular(theme::UI_MD);
                    ui.painter().text(picture.center(), Align2::CENTER_CENTER, reason, font, egui::Color32::WHITE);
                }
            }
            let is_animated = source.timeline.composition(preview.frame).is_some();
            let name = app.doc.item(item).map(|card| card.name.clone()).unwrap_or_default();
            let bar = Rect::from_center_size(pos2(rect.center().x, picture.bottom() + BAR_HEIGHT * 0.5 + 12.0), vec2(picture.width().max(480.0), BAR_HEIGHT));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
            bar_ui.label(egui::RichText::new(name).font(theme::semibold(theme::UI_MD)).color(egui::Color32::WHITE));
            bar_ui.label(egui::RichText::new(format!("{} of {}", position + 1, cards.len())).color(egui::Color32::WHITE));
            if widgets::icon_button(&mut bar_ui, Icon::CaretLeft, IconButtonSize::Small, false, "Previous").clicked() {
                action = Some(Action::Step(-1));
            }
            if widgets::icon_button(&mut bar_ui, Icon::CaretRight, IconButtonSize::Small, false, "Next").clicked() {
                action = Some(Action::Step(1));
            }
            let mut right = bar_ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::right_to_left(egui::Align::Center)));
            if widgets::icon_button(&mut right, Icon::X, IconButtonSize::Small, false, "Close (Esc)").clicked() {
                action = Some(Action::Close);
            }
            let fullscreen_icon = if app.motion_ui.lightbox.is_fullscreen { Icon::ArrowsIn } else { Icon::ArrowsOut };
            if widgets::icon_button(&mut right, fullscreen_icon, IconButtonSize::Small, false, "Fullscreen").clicked() {
                action = Some(Action::ToggleFullscreen);
            }
            let edit_label = if is_animated { "Edit in Motion" } else { "Edit in Design" };
            if widgets::button(&mut right, ButtonKind::Primary, ButtonSize::Medium, None, edit_label).clicked() {
                action = Some(Action::Edit { board: preview.board, frame: preview.frame });
            }
        });
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        action = Some(Action::Close);
    }
    match action {
        Some(Action::Close) => close(app, ctx),
        Some(Action::Step(step)) if !cards.is_empty() => {
            let next = (position as isize + step).rem_euclid(cards.len() as isize) as usize;
            app.motion_ui.lightbox.item = Some(cards[next]);
        }
        Some(Action::Step(_)) | None => {}
        Some(Action::ToggleFullscreen) => {
            let lightbox = &mut app.motion_ui.lightbox;
            lightbox.is_fullscreen = !lightbox.is_fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(lightbox.is_fullscreen));
        }
        Some(Action::Edit { board, frame }) => {
            let is_animated = app.ws.board(board).is_some_and(|space| space.doc.timeline.composition(frame).is_some());
            close(app, ctx);
            app.open_board(board);
            app.sel.set(frame);
            if is_animated {
                super::enter(app);
            } else {
                app.canvas.view.fit_selection_requested = true;
            }
        }
    }
}

fn close(app: &mut FrankApp, ctx: &egui::Context) {
    let lightbox = &mut app.motion_ui.lightbox;
    lightbox.item = None;
    if lightbox.is_fullscreen {
        lightbox.is_fullscreen = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }
}

/// The open board's preview cards, in board order (the lightbox's "1 of N").
fn preview_cards(app: &FrankApp) -> Vec<Id> {
    app.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::FramePreview(_))).map(|item| item.id).collect()
}

/// Whether the lightbox covers the board (its keys win).
pub fn is_open(app: &FrankApp) -> bool {
    app.motion_ui.lightbox.item.is_some()
}
