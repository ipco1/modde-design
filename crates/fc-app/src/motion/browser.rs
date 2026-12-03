//! The browser of pages and frames on the left (MO3, like DaVinci Resolve's Media Pool; pen M-01, M-08): a column
//! of pages (the project's design spaces, with how many frames each has) and a column of the open page's top-level
//! frames with a thumbnail, the name and the size, or the composition's length as a badge. A frame without a
//! composition offers "Animate" (MO3.4, `composition_create`). Right-click a frame: Send to Draft, Open in Design,
//! Delete animation, New composition. A frame with several compositions (MO1.3) lists them under its thumbnail
//! (`browser/compositions.rs`). Below the frames, the board's main components (`component.rs`): opening one edits
//! the animation every instance plays.
//!
//! Thumbnails are the frame previews of `media::frame_preview` (same renderer, same budget); a composition plays
//! in its thumbnail while hovered (MO3.2.2), never under reduced motion.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::media::frame_preview::{PreviewFrame, PreviewKey, PreviewRequest};
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::motion::apply::CompositionDelete;
use fc_core::motion::MotionOp;
use fc_core::{BoardId, BoardKind, Id};

mod compositions;

pub use compositions::Renaming;

const PAGES_WIDTH: f32 = 128.0;
const HEADER_HEIGHT: f32 = 40.0;
const SECTION_LABEL_HEIGHT: f32 = 28.0;
const PAGE_ROW_HEIGHT: f32 = 28.0;
const THUMB_WIDTH: f32 = 136.0;
const THUMB_GAP: f32 = 12.0;
const CAPTION_HEIGHT: f32 = 22.0;
const BADGE_HEIGHT: f32 = 18.0;
const MENU_WIDTH: f32 = 200.0;
const INSET: f32 = 8.0;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.text(pos2(rect.left() + 16.0, rect.top() + HEADER_HEIGHT * 0.5), Align2::LEFT_CENTER, "Browser", theme::semibold(theme::UI_MD), theme::text_primary());
    let body = Rect::from_min_max(pos2(rect.left(), rect.top() + HEADER_HEIGHT), rect.max);
    painter.hline(rect.x_range(), body.top(), egui::Stroke::new(1.0, theme::border()));
    let pages_rect = Rect::from_min_max(body.min, pos2(body.left() + PAGES_WIDTH, body.bottom()));
    let frames_rect = Rect::from_min_max(pos2(pages_rect.right(), body.top()), body.max);
    painter.vline(pages_rect.right(), body.y_range(), egui::Stroke::new(1.0, theme::border()));
    let mut pages_ui = ui.new_child(egui::UiBuilder::new().max_rect(pages_rect.shrink(INSET)));
    pages(app, &mut pages_ui);
    let mut frames_ui = ui.new_child(egui::UiBuilder::new().max_rect(frames_rect.shrink(INSET)));
    frames(app, &mut frames_ui);
}

fn section_label(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SECTION_LABEL_HEIGHT), Sense::hover());
    ui.painter().text(pos2(rect.left() + 4.0, rect.center().y), Align2::LEFT_CENTER, text.to_uppercase(), theme::medium(theme::UI_XS), theme::text_secondary());
}

/// The project's design spaces, with their frame counts; clicking one opens it in Motion.
fn pages(app: &mut FrankApp, ui: &mut Ui) {
    section_label(ui, "Pages");
    let project = app.ws.path(app.current).first().copied();
    let mut spaces: Vec<(BoardId, String, usize)> = app
        .ws
        .boards
        .values()
        .filter(|board| board.kind == BoardKind::Design && app.ws.path(board.id).first().copied() == project)
        .map(|board| {
            let doc = if board.id == app.current { &app.doc } else { &board.doc };
            (board.id, board.name.clone(), super::top_frames(doc).len())
        })
        .collect();
    spaces.sort_by_key(|(id, _, _)| *id);
    let mut picked = None;
    for (id, name, count) in spaces {
        let is_open = id == app.current;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), PAGE_ROW_HEIGHT), Sense::click());
        let painter = ui.painter();
        if is_open {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
        } else if response.hovered() {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_hover);
        }
        let icon = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon, Icon::FolderSimple, theme::icon_default());
        let text_color = if is_open { theme::accent_text() } else { theme::text_primary() };
        painter.text(pos2(rect.left() + 28.0, rect.center().y), Align2::LEFT_CENTER, &name, theme::regular(theme::UI_SM), text_color);
        painter.text(pos2(rect.right() - 6.0, rect.center().y), Align2::RIGHT_CENTER, count.to_string(), theme::regular(theme::UI_XS), theme::text_secondary());
        if response.clicked() && !is_open {
            picked = Some(id);
        }
    }
    if let Some(board) = picked {
        app.open_board(board);
        super::enter(app);
    }
}

/// A composition's thumbnail being dragged from the browser, to nest it where it is dropped on the timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NestDrag(pub Id);

/// What a click in the frames column asks for.
enum FrameAction {
    Open(Id),
    SendToDraft(Id),
    OpenInDesign(Id),
    /// Nest the frame's composition into the open one, at the playhead.
    Nest(Id),
    DeleteAnimation(Id),
    /// Another composition of the frame ("New composition", MO1.3).
    AddComposition(Id),
    /// A composition's row (`Composition::id`): open, rename, duplicate, make it the default, queue or delete it.
    OpenComposition(Id),
    BeginRename(Id, String),
    RenameComposition(Id, String),
    DuplicateComposition(Id),
    MakeDefault(Id),
    QueueComposition(Id),
    DeleteComposition(Id),
    // ponytail: picking several compositions with Ctrl or Shift+click, their accent outline and the "Add N to the
    // render queue" menu row are not in the pen (the browser has no multi-select); after Finder and DaVinci's pool.
    /// Ctrl or Shift+click: picks or unpicks the frame's composition for "Add to the render queue" (MO23.1.1).
    TogglePick(Id),
    /// Queues the compositions picked in the browser, or this frame's when it isn't one of them.
    QueueFrames(Id),
}

/// The open page's top-level frames as thumbnails.
fn frames(app: &mut FrankApp, ui: &mut Ui) {
    let page = app.ws.board(app.current).map(|board| board.name.clone()).unwrap_or_default();
    section_label(ui, &format!("Frames · {page}"));
    let frames = super::top_frames(&app.doc);
    let mut action = None;
    let mut component_action = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for frame in frames {
            if let Some(picked) = frame_tile(app, ui, frame) {
                action = Some(picked);
            }
            if let Some(picked) = compositions::rows(app, ui, frame) {
                action = Some(picked);
            }
            ui.add_space(THUMB_GAP);
        }
        component_action = super::component::browser_section(app, ui);
    });
    match component_action {
        Some(super::component::ComponentAction::Open(main)) => super::open_composition(app, main),
        Some(super::component::ComponentAction::Transition { main, target }) => {
            // The transition makes the main's composition (named after its stages) when it has none.
            if super::transition::write_one_step(app, main, target) {
                super::open_composition(app, main);
            }
        }
        None => {}
    }
    let ctx = ui.ctx().clone();
    match action {
        Some(FrameAction::Open(frame)) => super::open_composition(app, frame),
        Some(FrameAction::SendToDraft(frame)) => super::edit::send_to_draft(app, &ctx, frame),
        Some(FrameAction::OpenInDesign(frame)) => {
            super::leave(app);
            app.sel.set(frame);
            app.canvas.view.fit_selection_requested = true;
        }
        Some(FrameAction::Nest(frame)) => {
            let start_ms = app.motion_ui.playhead_ms;
            super::edit::nest_composition(app, frame, start_ms);
        }
        Some(FrameAction::DeleteAnimation(frame)) => {
            // Every composition of the frame goes, as one undo step.
            let ids: Vec<Id> = app.doc.timeline.compositions_of(frame).map(|composition| composition.id()).collect();
            let ops = ids
                .into_iter()
                .map(|id| MotionOp::CompositionDelete(CompositionDelete { composition: fc_core::design_tree::NodeRef::Id(id) }))
                .collect();
            super::edit::run(app, ops);
        }
        Some(FrameAction::AddComposition(frame)) => {
            super::edit::add_composition(app, frame);
        }
        Some(FrameAction::OpenComposition(composition)) => super::open_tab(app, composition),
        Some(FrameAction::BeginRename(composition, name)) => {
            app.motion_ui.renaming = Some(Renaming { composition, name });
        }
        Some(FrameAction::RenameComposition(composition, name)) => {
            super::edit::rename_composition(app, composition, &name);
        }
        Some(FrameAction::DuplicateComposition(composition)) => super::edit::duplicate_composition(app, composition),
        Some(FrameAction::MakeDefault(composition)) => super::edit::make_default(app, composition),
        Some(FrameAction::QueueComposition(composition)) => {
            let add = fc_core::motion::apply::RenderQueueAdd {
                composition: Some(fc_core::design_tree::NodeRef::Id(composition)),
                ..Default::default()
            };
            super::edit::run(app, vec![MotionOp::RenderQueueAdd(add)]);
        }
        Some(FrameAction::DeleteComposition(composition)) => super::edit::delete_composition(app, composition),
        Some(FrameAction::TogglePick(frame)) => {
            let picks = &mut app.motion_ui.queue.picks;
            match picks.iter().position(|picked| *picked == frame) {
                Some(at) => {
                    picks.remove(at);
                }
                None => picks.push(frame),
            }
        }
        Some(FrameAction::QueueFrames(frame)) => {
            if !app.motion_ui.queue.picks.contains(&frame) {
                app.motion_ui.queue.picks = vec![frame];
            }
            super::render::add_to_queue(app);
        }
        None => {}
    }
}

fn frame_tile(app: &mut FrankApp, ui: &mut Ui, frame: Id) -> Option<FrameAction> {
    let item = app.doc.item(frame)?;
    let size = item.transform.size;
    let name = item.name.clone();
    let aspect = if size.x > 0.0 { size.y / size.x } else { 0.75 };
    let thumb_height = (THUMB_WIDTH * aspect).clamp(40.0, 2.0 * THUMB_WIDTH);
    let tile_size = vec2(THUMB_WIDTH, thumb_height + CAPTION_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(tile_size, Sense::click_and_drag());
    let thumb = Rect::from_min_size(rect.min, vec2(THUMB_WIDTH, thumb_height));
    let composition = app.doc.timeline.composition(frame).cloned();
    let is_open = super::active_frame(app) == Some(frame);
    // Another composition can go into the open one (MO3.6): by dragging it onto the timeline or from the menu.
    let open_composition = super::composition(app);
    let open_name = open_composition.map(|open| open.name.clone());
    let can_nest = composition.is_some() && !is_open && open_name.is_some();
    if can_nest {
        response.dnd_set_drag_payload(NestDrag(frame));
    } else if composition.is_some() {
        // Not nestable here (it is the open one): it can still go to the render queue (MO23.1).
        response.dnd_set_drag_payload(super::render::QueueDrag(frame));
    }
    let is_picked = app.motion_ui.queue.picks.contains(&frame);
    let ctx = ui.ctx().clone();
    let request = PreviewRequest {
        key: PreviewKey { board: app.current, frame },
        source: &app.doc,
        display_px: THUMB_WIDTH * ctx.pixels_per_point(),
        wants_play: response.hovered() && !theme::prefers_reduced_motion(&ctx),
        is_hovered: response.hovered(),
    };
    let picture = app.media.frame_previews.frame(&ctx, &request);
    let painter = ui.painter();
    match picture {
        PreviewFrame::Ready { texture, .. } => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture, thumb, uv, egui::Color32::WHITE);
        }
        PreviewFrame::Loading | PreviewFrame::Missing(_) => {
            painter.rect_filled(thumb, theme::RADIUS_MD, widgets::skeleton_color());
        }
    }
    let outline = if is_open || is_picked { theme::accent() } else { theme::border() };
    let width = if is_open || is_picked { 2.0 } else { 1.0 };
    painter.rect_stroke(thumb, theme::RADIUS_MD, egui::Stroke::new(width, outline), egui::StrokeKind::Inside);
    if let Some(composition) = &composition {
        duration_badge(painter, thumb, composition.duration_ms);
    }
    let caption_y = thumb.bottom() + CAPTION_HEIGHT * 0.5;
    let name_color = if is_open { theme::accent_text() } else { theme::text_primary() };
    painter.text(pos2(rect.left() + 2.0, caption_y), Align2::LEFT_CENTER, &name, theme::regular(theme::UI_SM), name_color);
    let mut action = None;
    if composition.is_some() {
        let size_text = format!("{} × {}", size.x.round(), size.y.round());
        painter.text(pos2(rect.right() - 2.0, caption_y), Align2::RIGHT_CENTER, size_text, theme::regular(theme::UI_XS), theme::text_secondary());
        let is_picking = ui.input(|input| input.modifiers.command || input.modifiers.shift);
        if response.clicked() {
            action = Some(if is_picking { FrameAction::TogglePick(frame) } else { FrameAction::Open(frame) });
        }
    } else {
        let animate = Rect::from_min_max(pos2(rect.right() - 60.0, thumb.bottom()), rect.max);
        let animate_response = ui.interact(animate, ui.scope_id().with(("animate", frame)), Sense::click());
        let color = if animate_response.hovered() { theme::accent_text() } else { theme::text_primary() };
        ui.painter().text(pos2(rect.right() - 2.0, caption_y), Align2::RIGHT_CENTER, "Animate", theme::semibold(theme::UI_SM), color);
        if animate_response.on_hover_text("Turn this frame into a composition and open it").clicked() || response.double_clicked() {
            action = Some(FrameAction::Open(frame));
        }
    }
    let app_picks = app.motion_ui.queue.picks.clone();
    response.context_menu(|ui| {
        ui.set_min_width(MENU_WIDTH);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        // An animated frame's menu starts with another composition of it (pen `Motion · MOA8`, section 3).
        if composition.is_some()
            && widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Plus), "New composition", "Ctrl+N").clicked()
        {
            action = Some(FrameAction::AddComposition(frame));
            ui.close();
        }
        if composition.is_some() {
            let picked = app_picks.contains(&frame).then_some(app_picks.len()).filter(|count| *count > 1);
            let label = match picked {
                Some(count) => format!("Add {count} to the render queue"),
                None => "Add to the render queue".to_owned(),
            };
            if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ListPlus), &label, "").clicked() {
                action = Some(FrameAction::QueueFrames(frame));
                ui.close();
            }
            widgets::menu_separator(ui);
        }
        if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::PaperPlaneTilt), "Send to Draft", "").clicked() {
            action = Some(FrameAction::SendToDraft(frame));
            ui.close();
        }
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Open in Design", "").clicked() {
            action = Some(FrameAction::OpenInDesign(frame));
            ui.close();
        }
        if let Some(open_name) = open_name.as_deref().filter(|_| can_nest) {
            let label = format!("Nest in {open_name}");
            if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::FilmSlate), &label, "").clicked() {
                action = Some(FrameAction::Nest(frame));
                ui.close();
            }
        }
        widgets::menu_separator(ui);
        if composition.is_some() {
            if widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete animation", "").clicked() {
                action = Some(FrameAction::DeleteAnimation(frame));
                ui.close();
            }
        } else if widgets::menu_row(ui, MenuRowKind::Default, None, "Animate", "Ctrl+N").clicked() {
            action = Some(FrameAction::Open(frame));
            ui.close();
        }
    });
    action
}

/// The composition's length in the thumbnail's corner ("▣ 2.0 s").
fn duration_badge(painter: &egui::Painter, thumb: Rect, duration_ms: f32) {
    let text = format!("{:.1} s", duration_ms / 1_000.0);
    let font = theme::medium(theme::UI_XS);
    let galley = painter.layout_no_wrap(text, font, egui::Color32::WHITE);
    let width = galley.size().x + 12.0 + theme::ICON_SIZE * 0.75 + 4.0;
    let badge = Rect::from_min_size(pos2(thumb.right() - width - 6.0, thumb.bottom() - BADGE_HEIGHT - 6.0), vec2(width, BADGE_HEIGHT));
    painter.rect_filled(badge, theme::RADIUS_SM, crate::canvas::paint::scrim());
    let icon = Rect::from_center_size(pos2(badge.left() + 6.0 + theme::ICON_SIZE * 0.375, badge.center().y), Vec2::splat(theme::ICON_SIZE * 0.75));
    icons::paint(painter, icon, Icon::FilmStrip, egui::Color32::WHITE);
    painter.galley(pos2(icon.right() + 4.0, badge.center().y - galley.size().y * 0.5), galley, egui::Color32::WHITE);
}
