//! The inspector's Content section for image, GIF and video cards (DR5.5): caption, credit, colour adjustments
//! and the file actions (view large, crop, replace, download the original, copy the file path).
//!
//! Like every inspector section it only pushes commands. The file actions need the app (a file dialog, the media
//! cache, the clipboard), so they go to the image viewer as requests (`image_viewer::request`), which runs them
//! on the next frame.

use super::media::caption_commands;
use crate::icons::{self, Icon};
use crate::image_viewer::{self, ViewerRequest};
use eframe::egui;
use fc_core::kinds::image::{ADJUST_LIMIT, ImageAdjust, ImageOriginSet};
use fc_core::kinds::{Adjust, ImageCommand, ImageOrigin};
use fc_core::{BoardId, Command, Id, Item, ItemKind, MediaKind};

/// Width of the credit fields (points).
const FIELD_WIDTH: f32 = 200.0;
/// Icons of the file action buttons (points).
const ICON_SIZE: f32 = 16.0;

pub fn show(ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
    let ItemKind::Media { media, .. } = &item.kind else { return };
    let mut caption = item.caption.clone();
    let caption_field = egui::TextEdit::singleline(&mut caption).hint_text("Caption").desired_width(f32::INFINITY);
    if ui.add(caption_field).changed() {
        edits.extend(caption_commands(board, item, caption));
    }
    file_actions(ui, item, board, *media);
    let origin = item.image.as_ref().and_then(|image| image.origin.clone());
    ui.add_space(4.0);
    credit(ui, board, item.id, origin, edits);
    if *media != MediaKind::Video {
        ui.add_space(4.0);
        let adjust = item.image.as_ref().map(|image| image.adjust).unwrap_or_default();
        adjustments(ui, board, item.id, adjust, edits);
    }
}

/// View large, Crop…, Replace…, Download original…, Copy file path, as icon buttons with tooltips.
fn file_actions(ui: &mut egui::Ui, item: &Item, board: BoardId, media: MediaKind) {
    let target = image_viewer::Target { board, item: item.id, index: 0 };
    ui.horizontal(|ui| {
        let actions = [
            (Icon::MagnifyingGlassPlus, "View large", ViewerRequest::Open(target)),
            (Icon::Crop, "Crop…", ViewerRequest::Crop(target)),
            (Icon::ArrowsClockwise, "Replace…", ViewerRequest::Replace(target)),
            (Icon::DownloadSimple, "Download original…", ViewerRequest::Download(target)),
            (Icon::Copy, "Copy file path", ViewerRequest::CopyPath(target)),
        ];
        for (icon, label, request) in actions {
            let is_crop_of_video = media == MediaKind::Video && matches!(request, ViewerRequest::Crop(_));
            if is_crop_of_video {
                continue;
            }
            if icons::icon_button(ui, icon, ICON_SIZE, false).on_hover_text(label).clicked() {
                image_viewer::request(ui.ctx(), request);
            }
        }
    });
}

/// Where the picture came from, editable: uploaded, a web address or an image bank with its credit.
/// A source picked in the list but not filled in yet waits in egui's memory until a field is committed.
fn credit(ui: &mut egui::Ui, board: BoardId, item: Id, origin: Option<ImageOrigin>, edits: &mut Vec<Command>) {
    let set = |origin: Option<ImageOrigin>| Command::Image(ImageCommand::OriginSet(ImageOriginSet { board, item, origin }));
    if let Some(origin) = &origin {
        let line = origin.attribution();
        match origin.link() {
            Some(link) => {
                ui.hyperlink_to(line, link);
            }
            None => {
                ui.label(line);
            }
        }
    }
    let pending_id = draft_id(item, "source");
    let pending = ui.data(|data| data.get_temp::<Source>(pending_id));
    let source = pending.unwrap_or(Source::of(origin.as_ref()));
    let mut picked = source;
    egui::ComboBox::from_id_salt(("image_source", item)).selected_text(picked.label()).show_ui(ui, |ui| {
        for choice in [Source::Upload, Source::Url, Source::ImageBank] {
            ui.selectable_value(&mut picked, choice, choice.label());
        }
    });
    if picked != source {
        if picked == Source::Upload {
            ui.data_mut(|data| data.remove::<Source>(pending_id));
            edits.push(set(None));
        } else {
            ui.data_mut(|data| data.insert_temp(pending_id, picked));
        }
    }
    let committed = match picked {
        Source::Url => {
            let url = match &origin {
                Some(ImageOrigin::Url { url }) => url.clone(),
                _ => String::new(),
            };
            committed_text(ui, draft_id(item, "url"), &url, "https://…").map(|url| ImageOrigin::Url { url })
        }
        Source::ImageBank => bank_fields(ui, item, origin.as_ref()),
        Source::Upload | Source::VideoFrame => None,
    };
    if let Some(origin) = committed {
        ui.data_mut(|data| data.remove::<Source>(pending_id));
        edits.push(set(Some(origin)));
    }
}

/// The image bank's name, the author and the picture's page. Returns the whole origin when one field changed.
fn bank_fields(ui: &mut egui::Ui, item: Id, origin: Option<&ImageOrigin>) -> Option<ImageOrigin> {
    let (mut provider, mut author, mut page) = match origin {
        Some(ImageOrigin::ImageBank { provider, author, page_url, .. }) => {
            (provider.clone(), author.clone(), page_url.clone().unwrap_or_default())
        }
        _ => (String::new(), String::new(), String::new()),
    };
    let author_url = match origin {
        Some(ImageOrigin::ImageBank { author_url, .. }) => author_url.clone(),
        _ => None,
    };
    let mut is_changed = false;
    for (key, value, hint) in [("provider", &mut provider, "Bank, such as Pexels"), ("author", &mut author, "Author")] {
        if let Some(text) = committed_text(ui, draft_id(item, key), value, hint) {
            *value = text;
            is_changed = true;
        }
    }
    if let Some(text) = committed_text(ui, draft_id(item, "page"), &page, "Picture page (https://…)") {
        page = text;
        is_changed = true;
    }
    if !is_changed {
        return None;
    }
    let page_url = Some(page).filter(|url| !url.trim().is_empty());
    Some(ImageOrigin::ImageBank { provider, author, author_url, page_url })
}

/// The source choices of the credit section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Upload,
    Url,
    ImageBank,
    VideoFrame,
}

impl Source {
    fn of(origin: Option<&ImageOrigin>) -> Source {
        match origin {
            None => Source::Upload,
            Some(ImageOrigin::Url { .. }) => Source::Url,
            Some(ImageOrigin::ImageBank { .. }) => Source::ImageBank,
            Some(ImageOrigin::VideoFrame { .. }) => Source::VideoFrame,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Source::Upload => "Uploaded",
            Source::Url => "Web address",
            Source::ImageBank => "Image bank",
            Source::VideoFrame => "Video frame",
        }
    }
}

fn draft_id(item: Id, field: &'static str) -> egui::Id {
    egui::Id::unique(("image_credit_draft", item, field))
}

/// A text field whose value is committed when it loses focus (or on Enter), so a half-typed address isn't sent
/// on every key. Returns the new text when it changed. The draft lives in egui's memory under `id`.
fn committed_text(ui: &mut egui::Ui, id: egui::Id, current: &str, hint: &str) -> Option<String> {
    let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_else(|| current.to_owned());
    let response = ui.add(egui::TextEdit::singleline(&mut draft).hint_text(hint).desired_width(FIELD_WIDTH));
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, draft));
        return None;
    }
    ui.data_mut(|data| data.remove::<String>(id));
    if response.lost_focus() && draft != current {
        return Some(draft);
    }
    None
}

/// Brightness, contrast and saturation sliders. A drag sends one command when it ends, because each new value
/// decodes the picture again on a worker.
fn adjustments(ui: &mut egui::Ui, board: BoardId, item: Id, adjust: Adjust, edits: &mut Vec<Command>) {
    let rows = [("Brightness", adjust.brightness), ("Contrast", adjust.contrast), ("Saturation", adjust.saturation)];
    for (label, value) in rows {
        let id = egui::Id::unique(("image_adjust", item, label));
        let mut shown = ui.data(|data| data.get_temp::<i8>(id)).unwrap_or(value);
        let slider = egui::Slider::new(&mut shown, -ADJUST_LIMIT..=ADJUST_LIMIT).text(label);
        let response = ui.add(slider);
        let is_dragging = response.dragged();
        if is_dragging {
            ui.data_mut(|data| data.insert_temp(id, shown));
            continue;
        }
        ui.data_mut(|data| data.remove::<i8>(id));
        if shown == value {
            continue;
        }
        let mut change = ImageAdjust { board, item, ..Default::default() };
        match label {
            "Brightness" => change.brightness = Some(shown),
            "Contrast" => change.contrast = Some(shown),
            _ => change.saturation = Some(shown),
        }
        edits.push(Command::Image(ImageCommand::Adjust(change)));
    }
    if !adjust.is_neutral() && ui.small_button("Reset adjustments").clicked() {
        let reset = ImageAdjust { board, item, brightness: Some(0), contrast: Some(0), saturation: Some(0) };
        edits.push(Command::Image(ImageCommand::Adjust(reset)));
    }
}
