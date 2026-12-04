//! Controls for the one selected video, audio or file card: a small bar under the card on the canvas, and the
//! same actions as a context-menu section.
//!
//! - Video (DR5.8.2, DR5.8.3): the time, the speed, "Grab frame" and "Save a copy".
//! - Audio (DR5.9): play or pause, seek, loop a region, cover, "Save a copy".
//! - File (DR5.7): the PDF page shown, open in the system's app, "Save a copy"; an empty card asks for a file. A
//!   document card's menu also imports it (DR14.3.1): its text as a page, a PDF's pages as images.
//!
//! Model changes go through commands (`FileUpdate`, `AudioUpdate`, the frame grab's `ItemCreate` and
//! `LinkCreate`). Playing, pausing, seeking and the speed are playback only: they change what the app plays, not
//! the board (UI-only, like hover-to-play).
// ponytail: the bar's look (an island under the card, Phosphor icon buttons) is invented; v3 shows no player.

use crate::widgets::TooltipExt;
use crate::app::FrankApp;
use crate::canvas::cards;
use crate::icons::{self, Icon};
use crate::import;
use crate::media::video::RATES;
use crate::theme;
use eframe::egui::{self, Rect, pos2};
use fc_core::items::paste_text::document::DocumentFormat;
use fc_core::kinds::audio::{AudioUpdate, LoopRegion};
use fc_core::kinds::file::{FileType, FileUpdate};
use fc_core::kinds::{AudioCommand, FileCommand};
use fc_core::{AssetId, Command, Id, ItemKind, MediaKind};
use std::ops::ControlFlow;
use crate::i18n::tr;

/// Space between the card's bottom edge and the bar (screen points).
const BAR_GAP: f32 = 4.0;
/// Size of the icons in the bar (points).
const ICON: f32 = 16.0;
/// Width of the audio seek slider (points).
const SEEK_WIDTH: f32 = 160.0;
/// Length of a loop region started at the playhead, when the sound is long enough (ms).
const DEFAULT_LOOP_MS: u64 = 10_000;

/// What the bar or the menu works on: the one selected card, when it is a video, a sound or a file.
#[derive(Clone)]
enum Target {
    Video { item: Id, asset: AssetId },
    Audio { item: Id },
    File { item: Id, asset: Option<AssetId>, is_pdf: bool, page: u32 },
}

/// The bar under the selected card. Hidden while something is dragged or edited, and when the card is off screen.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, canvas: Rect) {
    if !matches!(app.canvas.drag, super::drag::Drag::None) || app.canvas.editing.is_some() {
        return;
    }
    let Some(target) = target(app) else { return };
    let Some(card) = card_on_screen(app, target_item(&target), canvas) else { return };
    let ctx = ui.ctx().clone();
    egui::Area::new(egui::Id::unique("fc-media-controls"))
        .order(egui::Order::Middle)
        .fixed_pos(pos2(card.min.x, card.max.y + BAR_GAP))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            theme::island_frame().outer_margin(0).inner_margin(4).show(ui, |ui| {
                ui.horizontal(|ui| match &target {
                    Target::Video { item, asset } => video_bar(app, ui, *item, asset),
                    Target::Audio { item } => audio_bar(app, ui, *item),
                    Target::File { item, asset, is_pdf, page } => {
                        file_bar(app, ui, *item, asset.as_ref(), *is_pdf, *page)
                    }
                });
            });
        });
}

/// The context-menu entries for the selected video, sound or file (listed in `menu.rs`).
pub fn menu_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(target) = target(app) else { return ControlFlow::Continue(()) };
    match target {
        Target::Video { item, asset } => {
            if ui.button(tr("Grab frame")).clicked() {
                ui.close();
                grab_frame(app, item, &asset);
            }
            ui.menu_button("Speed", |ui| {
                for rate in RATES {
                    let is_current = app.media.video_rate(&asset) == rate;
                    if ui.selectable_label(is_current, rate_label(rate)).clicked() {
                        app.media.set_video_rate(&asset, rate);
                        ui.close();
                    }
                }
            });
            save_copy_entry(app, ui, item, Some(&asset));
        }
        Target::Audio { item } => {
            let label = if app.media.audio.is_playing((app.current, item)) { "Pause" } else { "Play" };
            if ui.button(label).clicked() {
                ui.close();
                cards::card_act(app, item);
            }
            if ui.button(tr("Choose sound…")).clicked() {
                ui.close();
                import::choose_file_for(app, item);
            }
            if ui.button(tr("Choose cover…")).clicked() {
                ui.close();
                import::choose_cover_for(app, item);
            }
            let asset = audio_asset(app, item);
            save_copy_entry(app, ui, item, asset.as_ref());
        }
        Target::File { item, asset, .. } => {
            let choose = if asset.is_some() { "Replace file…" } else { "Choose file…" };
            if ui.button(choose).clicked() {
                ui.close();
                import::choose_file_for(app, item);
            }
            if let Some(asset) = &asset
                && ui.button(tr("Open")).clicked()
            {
                ui.close();
                import::open_in_system(app, asset);
            }
            if asset.is_some() {
                document_entries(app, ui, item);
            }
            save_copy_entry(app, ui, item, asset.as_ref());
        }
    }
    ControlFlow::Continue(())
}

fn target(app: &FrankApp) -> Option<Target> {
    let item = app.doc.item(app.sel.single()?)?;
    match &item.kind {
        ItemKind::Media { asset, media: MediaKind::Video } => {
            Some(Target::Video { item: item.id, asset: asset.clone() })
        }
        ItemKind::Audio(_) => Some(Target::Audio { item: item.id }),
        ItemKind::File(attachment) => Some(Target::File {
            item: item.id,
            asset: attachment.asset.clone(),
            is_pdf: attachment.file_type() == FileType::Pdf,
            page: attachment.preview_page,
        }),
        _ => None,
    }
}

fn target_item(target: &Target) -> Id {
    match target {
        Target::Video { item, .. } | Target::Audio { item } | Target::File { item, .. } => *item,
    }
}

/// The card's box on screen (unrotated bounds), if any of it is inside the canvas.
fn card_on_screen(app: &FrankApp, item: Id, canvas: Rect) -> Option<Rect> {
    let found = app.doc.item(item)?;
    let bounds = app.doc.transform_at(found, app.time).aabb();
    let cam = &app.canvas.cam;
    let card = Rect::from_min_max(cam.to_screen(canvas, bounds.min), cam.to_screen(canvas, bounds.max));
    if card.intersects(canvas) { Some(card) } else { None }
}

// ---------------------------------------------------------------------------------------------
// Video

fn video_bar(app: &mut FrankApp, ui: &mut egui::Ui, item: Id, asset: &AssetId) {
    let position_ms = app.media.video_position_ms(asset);
    let duration_ms = app.media.video_duration_ms(asset);
    let time = match (position_ms, duration_ms) {
        (Some(position_ms), Some(duration_ms)) => {
            format!("{} / {}", fc_core::video::timecode(position_ms), fc_core::video::timecode(duration_ms))
        }
        _ => "–:––".to_owned(),
    };
    ui.label(egui::RichText::new(time).font(theme::mono(12.0)).color(theme::text_secondary()));
    let current = app.media.video_rate(asset);
    egui::ComboBox::from_id_salt(("fc-video-speed", item)).width(56.0).selected_text(rate_label(current)).show_ui(
        ui,
        |ui| {
            for rate in RATES {
                if ui.selectable_label(current == rate, rate_label(rate)).clicked() {
                    app.media.set_video_rate(asset, rate);
                }
            }
        },
    );
    if icons::icon_button(ui, Icon::Camera, ICON, false).tooltip("Grab frame").clicked() {
        grab_frame(app, item, asset);
    }
    if icons::icon_button(ui, Icon::DownloadSimple, ICON, false).tooltip("Save a copy…").clicked() {
        save_copy(app, item, asset);
    }
}

/// "1×", "0.25×", "1.5×".
fn rate_label(rate: f32) -> String {
    format!("{rate}×")
}

/// Grabs the frame the card shows (the first one while the video hasn't played yet).
fn grab_frame(app: &mut FrankApp, item: Id, asset: &AssetId) {
    let at_ms = app.media.video_position_ms(asset).unwrap_or(0);
    import::grab_video_frame(app, item, at_ms);
}

// ---------------------------------------------------------------------------------------------
// Audio

fn audio_bar(app: &mut FrankApp, ui: &mut egui::Ui, item: Id) {
    let Some(ItemKind::Audio(audio)) = app.doc.item(item).map(|found| &found.kind) else { return };
    let region = audio.loop_region;
    let Some(source) = cards::audio_source(&app.media.assets_dir, audio) else {
        if ui.button(tr("Choose sound…")).clicked() {
            import::choose_file_for(app, item);
        }
        return;
    };
    let key = (app.current, item);
    let is_playing = app.media.audio.is_playing(key);
    let play_icon = if is_playing { Icon::Pause } else { Icon::Play };
    let play_hint = if is_playing { "Pause" } else { "Play" };
    if icons::icon_button(ui, play_icon, ICON, false).tooltip(play_hint).clicked() {
        cards::card_act(app, item);
    }
    let position_ms = app.media.audio.position_ms(key);
    let duration_ms = app.media.audio.duration_ms(&source);
    if let Some(duration_ms) = duration_ms {
        let mut at_s = position_ms as f64 / 1000.0;
        let slider = egui::Slider::new(&mut at_s, 0.0..=duration_ms as f64 / 1000.0).show_value(false);
        let response = ui.add_sized([SEEK_WIDTH, ui.spacing().interact_size.y], slider);
        // Seek when the drag ends or on a click: each seek restarts the player.
        if response.drag_stopped() || (response.changed() && !response.dragged()) {
            let at_ms = (at_s * 1000.0).round() as u64;
            app.media.audio.seek(key, &source, at_ms, region);
        }
    }
    let time = match duration_ms {
        Some(duration_ms) => format!("{} / {}", cards::clock(position_ms), cards::clock(duration_ms)),
        None => cards::clock(position_ms),
    };
    ui.label(egui::RichText::new(time).font(theme::mono(12.0)).color(theme::text_secondary()));
    let loop_hint = if region.is_some() { "Stop looping" } else { "Loop from here" };
    if icons::icon_button(ui, Icon::Repeat, ICON, region.is_some()).tooltip(loop_hint).clicked() {
        let new_region = match region {
            Some(_) => None,
            None => Some(loop_from(position_ms, duration_ms)),
        };
        set_loop(app, item, new_region, &source);
    }
    if let Some(current) = region
        && ui.button(tr("End loop here")).tooltip("The loop ends at the playhead").clicked()
        && position_ms > current.start_ms
    {
        set_loop(app, item, Some(LoopRegion { start_ms: current.start_ms, end_ms: position_ms }), &source);
    }
    if icons::icon_button(ui, Icon::Image, ICON, false).tooltip("Choose cover…").clicked() {
        import::choose_cover_for(app, item);
    }
    if let Some(asset) = audio_asset(app, item)
        && icons::icon_button(ui, Icon::DownloadSimple, ICON, false).tooltip("Save a copy…").clicked()
    {
        save_copy(app, item, &asset);
    }
    if let Some(error) = &app.media.audio.last_error {
        ui.label(egui::RichText::new(error).color(theme::danger()));
    }
}

/// A region from the playhead, `DEFAULT_LOOP_MS` long or to the end.
fn loop_from(position_ms: u64, duration_ms: Option<u64>) -> LoopRegion {
    let wanted_end = position_ms + DEFAULT_LOOP_MS;
    let end_ms = match duration_ms {
        Some(duration_ms) if duration_ms > position_ms => wanted_end.min(duration_ms),
        _ => wanted_end,
    };
    LoopRegion { start_ms: position_ms, end_ms }
}

/// Sets or clears the loop region (`audio_update`), and moves a playing sound onto it.
fn set_loop(app: &mut FrankApp, item: Id, region: Option<LoopRegion>, source: &crate::media::audio::AudioSource) {
    let update = AudioUpdate { board: app.current, item, loop_region: Some(region), ..Default::default() };
    if app.dispatch(Command::Audio(AudioCommand::Update(update))).is_err() {
        return;
    }
    let key = (app.current, item);
    if app.media.audio.is_playing(key) {
        let position_ms = app.media.audio.position_ms(key);
        app.media.audio.play(key, source, position_ms, region);
    }
}

fn audio_asset(app: &FrankApp, item: Id) -> Option<AssetId> {
    match app.doc.item(item).map(|found| &found.kind) {
        Some(ItemKind::Audio(audio)) => audio.asset.clone(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// File

fn file_bar(app: &mut FrankApp, ui: &mut egui::Ui, item: Id, asset: Option<&AssetId>, is_pdf: bool, page: u32) {
    let Some(asset) = asset else {
        if ui.button(tr("Choose file…")).clicked() {
            import::choose_file_for(app, item);
        }
        return;
    };
    if is_pdf && let Some(count) = app.media.pdf.page_count(asset) {
        let shown = page.min(count.saturating_sub(1));
        let has_previous = shown > 0;
        let has_next = shown + 1 < count;
        let previous = ui.add_enabled_ui(has_previous, |ui| icons::icon_button(ui, Icon::CaretLeft, ICON, false));
        if previous.inner.tooltip("Previous page").clicked() {
            set_page(app, item, shown - 1);
        }
        ui.label(egui::RichText::new(format!("{} / {count}", shown + 1)).color(theme::text_secondary()));
        let next = ui.add_enabled_ui(has_next, |ui| icons::icon_button(ui, Icon::CaretRight, ICON, false));
        if next.inner.tooltip("Next page").clicked() {
            set_page(app, item, shown + 1);
        }
    }
    if is_pdf && icons::icon_button(ui, Icon::ArrowsOut, ICON, false).tooltip("Open viewer").clicked() {
        crate::image_viewer::open_pdf(app, item);
    }
    if icons::icon_button(ui, Icon::Export, ICON, false).tooltip("Open in the system's app").clicked() {
        import::open_in_system(app, asset);
    }
    if icons::icon_button(ui, Icon::DownloadSimple, ICON, false).tooltip("Save a copy…").clicked() {
        save_copy(app, item, asset);
    }
}

/// Shows page `page` (from 0) of a PDF card (`file_update`).
fn set_page(app: &mut FrankApp, item: Id, page: u32) {
    let update = FileUpdate { board: app.current, item, preview_page: Some(page), ..Default::default() };
    // A refused page (the card is gone) leaves the card as it was.
    if let Err(error) = app.dispatch(Command::File(FileCommand::Update(update))) {
        app.status = error.to_string();
    }
}

// ---------------------------------------------------------------------------------------------
// Copies out

/// A document card's import choices (DR14.3.1, MCP `document_import`): a PDF's text as a page or its pages as
/// images; a Word or Markdown file (one dropped on a placeholder) as a page.
fn document_entries(app: &mut FrankApp, ui: &mut egui::Ui, item: Id) {
    let Some(ItemKind::File(attachment)) = app.doc.item(item).map(|found| &found.kind) else { return };
    // A zip may be a Notion export (DR14.3.4, MCP `notion_import`).
    if import::notion::is_export_name(&attachment.file_name) && ui.button("Import as Notion export").clicked() {
        ui.close();
        import::notion::start_from_card(app, item);
        return;
    }
    let Some(format) = DocumentFormat::of_file_name(&attachment.file_name) else { return };
    let page_label = match format {
        DocumentFormat::Pdf => "Import text as a page",
        DocumentFormat::Word | DocumentFormat::Markdown => "Import as a page",
    };
    if ui.button(page_label).clicked() {
        ui.close();
        import::documents::import_text(app, item);
    }
    if format == DocumentFormat::Pdf && ui.button(tr("Add pages as images")).clicked() {
        ui.close();
        import::documents::add_pdf_pages(app, item);
    }
}

// ---------------------------------------------------------------------------------------------
// Copies out

fn save_copy_entry(app: &mut FrankApp, ui: &mut egui::Ui, item: Id, asset: Option<&AssetId>) {
    let Some(asset) = asset else { return };
    if ui.button(tr("Save a copy…")).clicked() {
        ui.close();
        save_copy(app, item, asset);
    }
}

/// "Save a copy…" offering the card's own file name.
fn save_copy(app: &mut FrankApp, item: Id, asset: &AssetId) {
    let file_name = match app.doc.item(item) {
        Some(found) => match &found.kind {
            ItemKind::File(attachment) if !attachment.file_name.is_empty() => attachment.file_name.clone(),
            _ if !found.name.is_empty() => found.name.clone(),
            _ => asset.clone(),
        },
        None => asset.clone(),
    };
    import::save_copy(app, asset, &file_name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_from_the_playhead_lasts_ten_seconds_or_to_the_end() {
        assert_eq!(loop_from(2_000, Some(60_000)), LoopRegion { start_ms: 2_000, end_ms: 12_000 });
        assert_eq!(loop_from(55_000, Some(60_000)), LoopRegion { start_ms: 55_000, end_ms: 60_000 });
        assert_eq!(loop_from(0, None), LoopRegion { start_ms: 0, end_ms: 10_000 });
    }

    #[test]
    fn speeds_read_as_multipliers() {
        assert_eq!(rate_label(1.0), "1×");
        assert_eq!(rate_label(0.25), "0.25×");
    }
}
