//! The video and audio bar (pen `Bar/Video`): Play/pause | Speed | Volume | Replace | More.
//!
//! Playing, the speed and the sound are playback, not the board (UI-only, like `media_controls.rs`); the sound
//! switch is the saved preference Settings › Media › Video sound (`prefs_set video_sound` over MCP). Replace and
//! the More menu's actions reuse the image viewer's and the import's (`image_replace`, `audio_update`,
//! `video_frame_grab`, `items_lock`, `items_delete`).

use super::BarTarget;
use super::locked::{self, choice_row, lock_and_delete_rows, row};
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::canvas::cards;
use crate::icons::Icon;
use crate::import;
use crate::media::video::RATES;
use eframe::egui::Ui;
use fc_core::remote::{PrefsSet, VideoSound};
use fc_core::{AssetId, Id, ItemKind, MediaKind};

/// Width of the speed list (pen `Pop/Speed`: 96 px) and of the Speed button ("1×" and a caret).
const SPEED_LIST_WIDTH: f32 = 96.0;
const SPEED_BUTTON_WIDTH: f32 = 48.0;

/// What the bar plays: a video card (by its asset, the media cache's key) or a sound card.
enum Target {
    Video { asset: AssetId },
    Audio { asset: Option<AssetId> },
}

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let Some(&id) = target.items.first() else { return };
    let playing = match app.doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Media { asset, media: MediaKind::Video }) => Target::Video { asset: asset.clone() },
        Some(ItemKind::Audio(audio)) => Target::Audio { asset: audio.asset.clone() },
        _ => return,
    };
    play_button(app, ui, id, &playing);
    parts::divider(ui);
    speed_menu(app, ui, target, &playing);
    parts::divider(ui);
    volume_button(app, ui, &playing);
    parts::divider(ui);
    if parts::button(ui, Icon::ArrowSquareIn, "Replace", ButtonState::Rest).clicked() {
        match playing {
            Target::Video { .. } => crate::image_viewer::replace(app, id),
            Target::Audio { .. } => import::choose_file_for(app, id),
        }
    }
    parts::divider(ui);
    locked::more(ui, target, "media_more", |ui| {
        match &playing {
            Target::Video { asset } => {
                if row(ui, "Grab frame", "") {
                    let at_ms = app.media.video_position_ms(asset).unwrap_or(0);
                    import::grab_video_frame(app, id, at_ms);
                }
                if row(ui, "Save a copy…", "") {
                    save_copy(app, id, asset);
                }
            }
            Target::Audio { asset } => {
                if row(ui, "Choose cover…", "") {
                    import::choose_cover_for(app, id);
                }
                if let Some(asset) = asset
                    && row(ui, "Save a copy…", "")
                {
                    save_copy(app, id, asset);
                }
            }
        }
        lock_and_delete_rows(app, ui);
    });
}

/// A sound plays and pauses; a video plays while it is selected (the canvas plays the selection), so its button
/// shows Pause, disabled, and says so.
// ponytail: pausing one selected video needs a "paused" flag the video card reads (`cards/media.rs`, not this
// track's); until then the button only reports the state.
fn play_button(app: &mut FrankApp, ui: &mut Ui, id: Id, playing: &Target) {
    match playing {
        Target::Audio { .. } => {
            let is_playing = app.media.audio.is_playing((app.current, id));
            let (icon, tooltip) = if is_playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Play") };
            if parts::button(ui, icon, tooltip, ButtonState::Rest).clicked() {
                cards::card_act(app, id);
            }
        }
        Target::Video { .. } => {
            parts::button(ui, Icon::Pause, "A selected video plays; click the board to stop it", ButtonState::Disabled);
        }
    }
}

/// Speed: the video player's rates (pen `Pop/Speed`). A sound has no speed, so its button is disabled.
fn speed_menu(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, playing: &Target) {
    let Target::Video { asset } = playing else {
        parts::text_menu(ui, "1×", SPEED_BUTTON_WIDTH, false, "Sounds play at their own speed", ButtonState::Disabled);
        return;
    };
    let name = "media_speed";
    let ctx = ui.ctx().clone();
    let current = app.media.video_rate(asset);
    let state = parts::state_for(&ctx, name, ButtonState::Rest);
    let response = parts::text_menu(ui, &rate_label(current), SPEED_BUTTON_WIDTH, false, "Speed", state);
    locked::open_on_click(&ctx, name, &response);
    parts::popover(ui, name, &response, target.is_below, |ui| {
        locked::rows(ui, SPEED_LIST_WIDTH, |ui| {
            for rate in RATES {
                if choice_row(ui, current == rate, &rate_label(rate)) {
                    app.media.set_video_rate(asset, rate);
                }
            }
        });
    });
}

/// Volume: a video's sound on or off (Settings › Media › Video sound). A sound card plays its sound.
fn volume_button(app: &mut FrankApp, ui: &mut Ui, playing: &Target) {
    if matches!(playing, Target::Audio { .. }) {
        // ponytail: the audio player has no volume of its own; the system's applies.
        parts::button(ui, Icon::SpeakerSimpleHigh, "Sounds play at the system's volume", ButtonState::Disabled);
        return;
    }
    let is_muted = crate::prefs::get().video_sound == VideoSound::AlwaysMuted;
    let (icon, tooltip) = if is_muted {
        (Icon::SpeakerSimpleSlash, "Turn video sound on")
    } else {
        (Icon::SpeakerSimpleHigh, "Mute videos")
    };
    if parts::button(ui, icon, tooltip, ButtonState::Rest).clicked() {
        let sound = if is_muted { VideoSound::MutedUntilClicked } else { VideoSound::AlwaysMuted };
        crate::settings::apply(app, &PrefsSet { video_sound: Some(sound), ..Default::default() });
    }
}

/// "1×", "0.5×".
fn rate_label(rate: f32) -> String {
    format!("{rate}×")
}

/// "Save a copy…" offering the card's name.
fn save_copy(app: &mut FrankApp, item: Id, asset: &AssetId) {
    let file_name = app.doc.item(item).map(|found| found.name.clone()).filter(|name| !name.is_empty());
    import::save_copy(app, asset, &file_name.unwrap_or_else(|| asset.clone()));
}
