//! Settings › Media (pen `dEbRK`): playback (videos playing at once, GIFs, video sound), the tools on this computer
//! (ffmpeg, pdftoppm) and what happens to big images on import.
//!
//! MCP parity: the playback and import rows are preferences (`prefs_set`: `max_playing_videos`, `gif_playback`,
//! `video_sound`, `image_import`). The tools rows are UI-only: they read this computer's folders (on a worker,
//! `media/tools.rs`), and "Locate…" and "How to install" open this computer's file manager or browser.

use super::rows::{self, PillStatus};
use crate::app::FrankApp;
use crate::media::tools::{FoundTools, Tool};
use crate::prefs::{GifPlayback, ImageImport, MAX_PLAYING_VIDEOS, MIN_PLAYING_VIDEOS, VideoSound};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, Rect, Sense, Ui, pos2, vec2};
use fc_core::remote::PrefsSet;

/// Width of a select (pen: 160 px).
const SELECT_WIDTH: f32 = 160.0;
/// `Slider/yes`: a 136 px rail with a 4 px line and a 12 px knob, 8 px gap, a 64 px number field.
const SLIDER_RAIL_WIDTH: f32 = 136.0;
const SLIDER_TRACK_HEIGHT: f32 = 16.0;
const SLIDER_LINE_HEIGHT: f32 = 4.0;
const SLIDER_KNOB_SIZE: f32 = 12.0;
const SLIDER_FIELD_WIDTH: f32 = 64.0;
const CONTROL_GAP: f32 = 8.0;
/// Where to get the tools.
// ponytail: the download pages are my pick; the pen only names the button.
const FFMPEG_INSTALL_PAGE: &str = "https://ffmpeg.org/download.html";
const PDFTOPPM_INSTALL_PAGE: &str = "https://poppler.freedesktop.org/";

const GIF_CHOICES: [SelectOption<'static, GifPlayback>; 3] = [
    SelectOption { value: GifPlayback::Always, label: "Always" },
    // ponytail: the pen shows only "Always"; "On hover" and "Never" are my choices.
    SelectOption { value: GifPlayback::WhenHovered, label: "On hover" },
    SelectOption { value: GifPlayback::Never, label: "Never" },
];

const SOUND_CHOICES: [SelectOption<'static, VideoSound>; 2] = [
    SelectOption { value: VideoSound::MutedUntilClicked, label: "Muted until clicked" },
    // ponytail: the pen shows only "Muted until clicked".
    SelectOption { value: VideoSound::AlwaysMuted, label: "Always muted" },
];

const IMPORT_CHOICES: [SelectOption<'static, ImageImport>; 2] = [
    SelectOption { value: ImageImport::KeepOriginal, label: "Keep the original" },
    // ponytail: the pen shows only "Keep the original"; the 4096 px limit is `import::SHRINK_MAX_SIDE`.
    SelectOption { value: ImageImport::ShrinkLarge, label: "Shrink large images" },
];

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();

    rows::section_title(ui, "Playback");
    let description = "More videos at once use more memory. The rest show a still.";
    rows::row(ui, "Videos playing at once", description, |ui| {
        let mut count = prefs.max_playing_videos;
        if playing_videos_slider(ui, &mut count).changed() {
            set.max_playing_videos = Some(count);
        }
    });
    let mut gif_playback = prefs.gif_playback;
    rows::row(ui, "Play GIFs", "", |ui| {
        if widgets::select(ui, "fc-settings-gifs", &mut gif_playback, &GIF_CHOICES, SELECT_WIDTH).changed() {
            set.gif_playback = Some(gif_playback);
        }
    });
    let mut video_sound = prefs.video_sound;
    rows::row(ui, "Video sound", "Videos start muted; click one to hear it.", |ui| {
        if widgets::select(ui, "fc-settings-video-sound", &mut video_sound, &SOUND_CHOICES, SELECT_WIDTH).changed() {
            set.video_sound = Some(video_sound);
        }
    });

    rows::section_title(ui, "Tools on this computer");
    let found = app.media.tools.poll().cloned();
    if app.media.tools.is_checking() {
        // The look takes a few milliseconds; wake up for its answer.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
    tool_row(ui, Tool::Ffmpeg, found.as_ref());
    tool_row(ui, Tool::Pdftoppm, found.as_ref());

    rows::section_title(ui, "Import");
    let mut image_import = prefs.image_import;
    rows::row(ui, "Images on import", "", |ui| {
        if widgets::select(ui, "fc-settings-image-import", &mut image_import, &IMPORT_CHOICES, SELECT_WIDTH).changed() {
            set.image_import = Some(image_import);
        }
    });
    super::apply(app, &set);
}

/// `Slider/yes`: drag or click the rail, or type in the field. `changed()` when the count changed.
fn playing_videos_slider(ui: &mut Ui, count: &mut u32) -> egui::Response {
    ui.spacing_mut().item_spacing.x = CONTROL_GAP;
    // Right to left: the field first, so it sits on the right of the rail.
    let range = MIN_PLAYING_VIDEOS..=MAX_PLAYING_VIDEOS;
    let field = egui::DragValue::new(count).range(range).speed(0.05);
    let mut response = widgets::drag_value(ui, field, SLIDER_FIELD_WIDTH);
    let rail = rail(ui, count);
    if rail.changed() {
        response.mark_changed();
    }
    response | rail
}

/// The slider's rail: the accent line up to the count, the knob on it.
fn rail(ui: &mut Ui, count: &mut u32) -> egui::Response {
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(SLIDER_RAIL_WIDTH, SLIDER_TRACK_HEIGHT), Sense::click_and_drag());
    let span = (MAX_PLAYING_VIDEOS - MIN_PLAYING_VIDEOS) as f32;
    if let Some(pointer) = response.interact_pointer_pos()
        && (response.dragged() || response.clicked())
    {
        let fraction = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let picked = MIN_PLAYING_VIDEOS + (fraction * span).round() as u32;
        if picked != *count {
            *count = picked;
            response.mark_changed();
        }
    }
    if ui.is_rect_visible(rect) {
        let fraction = count.saturating_sub(MIN_PLAYING_VIDEOS) as f32 / span;
        paint_rail(ui, rect, fraction.clamp(0.0, 1.0), &response);
    }
    response
}

fn paint_rail(ui: &Ui, rect: Rect, fraction: f32, response: &egui::Response) {
    let painter = ui.painter();
    let line = Rect::from_center_size(rect.center(), vec2(rect.width(), SLIDER_LINE_HEIGHT));
    let radius = SLIDER_LINE_HEIGHT / 2.0;
    painter.rect_filled(line, radius, theme::bg_pressed());
    // The knob's centre travels inside the rail so it never hangs past either end.
    let travel = rect.width() - SLIDER_KNOB_SIZE;
    let knob_center = pos2(rect.left() + SLIDER_KNOB_SIZE / 2.0 + travel * fraction, rect.center().y);
    let filled = line.with_max_x(knob_center.x);
    painter.rect_filled(filled, radius, theme::accent());
    let knob_stroke = if response.hovered() || response.dragged() { theme::accent() } else { theme::border_strong() };
    painter.circle(knob_center, SLIDER_KNOB_SIZE / 2.0, theme::bg_panel(), egui::Stroke::new(1.0, knob_stroke));
}

/// One tool: where it is (or why it is needed), Found or Not found, and Locate… or How to install.
fn tool_row(ui: &mut Ui, tool: Tool, found: Option<&FoundTools>) {
    let (name, needed_for, install_page) = match tool {
        Tool::Ffmpeg => ("ffmpeg", "needed for video and audio", FFMPEG_INSTALL_PAGE),
        Tool::Pdftoppm => ("pdftoppm", "needed to show PDF pages", PDFTOPPM_INSTALL_PAGE),
    };
    let folder = found.and_then(|found| found.folder(tool)).map(std::path::Path::to_path_buf);
    let description = match &folder {
        Some(folder) => format!("{} · {needed_for}", folder.display()),
        None => format!("{}.", capitalized(needed_for)),
    };
    rows::row(ui, name, &description, |ui| {
        ui.spacing_mut().item_spacing.x = CONTROL_GAP;
        // Right to left: the button first, so it sits on the right of the pill.
        match (&folder, found) {
            (Some(folder), _) => {
                if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Locate…").clicked() {
                    super::show_in_file_manager(folder);
                }
                rows::status_pill(ui, PillStatus::Ok, "Found");
            }
            (None, Some(_)) => {
                if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "How to install").clicked() {
                    super::open_link(ui, install_page);
                }
                rows::status_pill(ui, PillStatus::Warning, "Not found");
            }
            // ponytail: the pen has no "checking" state; the Off pill shows while the first look runs.
            (None, None) => {
                rows::status_pill(ui, PillStatus::Off, "Checking…");
            }
        }
    });
}

/// `text` with its first letter in upper case (ASCII; the descriptions are ours).
fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + letters.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
