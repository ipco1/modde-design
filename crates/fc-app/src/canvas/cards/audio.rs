//! The audio card (DR5.9): a cover, the title, the time and a progress bar with the loop region marked. A
//! double-click plays or pauses it; the controls under the selected card seek and set the loop region
//! (`canvas/media_controls.rs`). The sound is the card's file in `assets/` or its streaming link, played by
//! `media::audio`.
// The look follows `Card/Audio` in `04 · Componentes Draft` (cover, title, an accent play button and the progress).
// ponytail: the pen draws a waveform; the card has no waveform data yet, so it shows a progress bar in its place.

use super::web::{self, Picture, PictureState};
use super::{Card, CardPaint, CardView, DoubleClick};
use crate::app::FrankApp;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{card_surface, Anchor, CARD_RADIUS, Geo, Line, card, radius, skeleton};
use crate::icons::Icon;
use crate::media::audio::AudioSource;
use crate::theme;
use eframe::egui::{self, Vec2, vec2};
use fc_core::kinds::audio::{Audio, AudioUpdate, LoopRegion};
use fc_core::kinds::AudioCommand;
use fc_core::{BoardId, Command, Id, Item, ItemKind, V2};
use std::path::Path;
use crate::i18n::tr;

/// Context menu and toolbar entry: picks sound files, which land at the point as audio cards.
pub const ADD: &[AddEntry] = &[AddEntry {
    label: "Add sound…",
    icon: Icon::MusicNotes,
    add: crate::import::open_sound_dialog,
}];

const PAD: f32 = 12.0;
/// The cover's side and corner radius (world units).
const COVER_RADIUS: f32 = theme::RADIUS_MD as f32;
const COVER_ICON: f32 = 28.0;
/// Play disc on the cover (world units).
const PLAY_DISC: f32 = 24.0;
const PLAY_ICON: f32 = 12.0;
/// Space between the play button and the progress bar (world units).
const PLAY_GAP: f32 = 8.0;
/// Space between the cover and the text (world units).
const TEXT_GAP: f32 = 12.0;
const TITLE_FONT: f32 = 13.0;
const TIME_FONT: f32 = 11.0;
/// Distance from the top of the text column to the centre of the title and of the time (world units).
const TITLE_Y: f32 = 10.0;
const TIME_Y: f32 = 30.0;
/// The progress bar along the bottom of the text column (world units).
const BAR_HEIGHT: f32 = 4.0;

pub struct AudioCard;

impl Card for AudioCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Audio(audio) = &view.item.kind else { return None };
        let geo = view.geo;
        card(paint.painter, geo, card_surface());
        let key = (paint.board, view.item.id);
        let source = source_of(&paint.media.assets_dir, audio);
        let duration_ms = source.as_ref().and_then(|source| paint.media.audio.duration_ms(source));
        let state = PlayState {
            is_playing: paint.media.audio.is_playing(key),
            position_ms: paint.media.audio.position_ms(key),
            duration_ms,
            has_sound: source.is_some(),
        };
        let is_hovered = paint.hovered == Some(view.item.id);
        let cover_side = (geo.size.y - PAD * 2.0).max(1.0);
        paint_cover(paint, geo, audio, cover_side, is_hovered);
        let column = Column { left: PAD + cover_side + TEXT_GAP, top: PAD, height: cover_side };
        if geo.shows_text(TIME_FONT) {
            paint_text(paint, geo, view.item, audio, &state, &column);
        }
        let bar_left = paint_play_button(paint, geo, &state, &column);
        paint_progress(paint, geo, audio.loop_region, &state, &Column { left: bar_left, ..column });
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Act
    }

    /// Plays or pauses the sound; an empty card asks for a sound file.
    fn act(&self, app: &mut FrankApp, item: Id) {
        let Some(ItemKind::Audio(audio)) = app.doc.item(item).map(|found| &found.kind) else { return };
        let Some(source) = source_of(&app.media.assets_dir, audio) else {
            crate::import::choose_file_for(app, item);
            return;
        };
        let region = audio.loop_region;
        app.media.audio.toggle((app.current, item), &source, region);
        if let Some(error) = &app.media.audio.last_error {
            app.status = error.clone();
        }
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Audio(audio) = &item.kind else { return };
        let update = || AudioUpdate { board, item: item.id, ..Default::default() };
        let mut push = |update: AudioUpdate| edits.push(Command::Audio(AudioCommand::Update(update)));
        let mut title = audio.title.clone();
        let title_field = egui::TextEdit::singleline(&mut title).hint_text(tr("Title")).desired_width(f32::INFINITY);
        if ui.add(title_field).changed() {
            push(AudioUpdate { title: Some(title), ..update() });
        }
        if audio.asset.is_none() {
            ui.label(tr("Streaming link"));
            if let Some(url) = web::url_field(ui, item.id, audio.url.as_deref().unwrap_or_default()) {
                push(AudioUpdate { url: Some(Some(url)), ..update() });
            }
        }
        if let Some(region) = loop_region_fields(ui, audio.loop_region) {
            push(AudioUpdate { loop_region: Some(region), ..update() });
        }
        if audio.cover.is_some() && ui.button(tr("Remove cover")).clicked() {
            push(AudioUpdate { cover: Some(None), ..update() });
        }
    }
}

/// What the card plays: its file, else its streaming link. `None` for an empty card.
pub fn source_of(assets_dir: &Path, audio: &Audio) -> Option<AudioSource> {
    if let Some(asset) = &audio.asset {
        return Some(AudioSource::File(fc_core::assets::asset_path(assets_dir, asset)));
    }
    audio.url.clone().map(AudioSource::Url)
}

/// `m:ss` for a time in a sound: `0:07`, `12:45`.
pub fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The loop's start and end in seconds, with Loop and Clear. Returns the new region (`Some(None)` clears it) when
/// the user changed it into a valid one.
fn loop_region_fields(ui: &mut egui::Ui, region: Option<LoopRegion>) -> Option<Option<LoopRegion>> {
    let mut is_looping = region.is_some();
    let mut changed = None;
    if ui.checkbox(&mut is_looping, tr("Loop a region")).changed() {
        let default_region = LoopRegion { start_ms: 0, end_ms: 10_000 };
        changed = Some(if is_looping { Some(default_region) } else { None });
    }
    let Some(region) = region else { return changed };
    let mut start_s = region.start_ms as f64 / 1000.0;
    let mut end_s = region.end_ms as f64 / 1000.0;
    ui.horizontal(|ui| {
        ui.label(tr("From"));
        let start_field = egui::DragValue::new(&mut start_s).range(0.0..=f64::MAX).speed(0.1).suffix(" s");
        let start = crate::widgets::drag_value(ui, start_field, 72.0);
        ui.label(tr("to"));
        let end_field = egui::DragValue::new(&mut end_s).range(0.0..=f64::MAX).speed(0.1).suffix(" s");
        let end = crate::widgets::drag_value(ui, end_field, 72.0);
        let start_ms = (start_s * 1000.0).round() as u64;
        let end_ms = (end_s * 1000.0).round() as u64;
        // A region must end after it starts (the command refuses it otherwise).
        if (start.changed() || end.changed()) && end_ms > start_ms {
            changed = Some(Some(LoopRegion { start_ms, end_ms }));
        }
    });
    changed
}

/// What the player says about this card this frame.
struct PlayState {
    is_playing: bool,
    position_ms: u64,
    duration_ms: Option<u64>,
    has_sound: bool,
}

/// The text column right of the cover (world units from the card's top-left corner).
struct Column {
    left: f32,
    top: f32,
    height: f32,
}

fn paint_cover(paint: &mut CardPaint<'_>, geo: &Geo, audio: &Audio, side: f32, is_hovered: bool) {
    let min = Vec2::splat(PAD);
    let size = Vec2::splat(side);
    let corners = radius(COVER_RADIUS * geo.scale);
    let state = match &audio.cover {
        Some(asset) => web::paint_picture(paint, geo, &Picture { asset, min, size, corners }, is_hovered),
        None => PictureState::Failed,
    };
    if matches!(state, PictureState::Shown) {
        return;
    }
    geo.fill(paint.painter, min, size, corners, skeleton());
    if !matches!(state, PictureState::Loading) {
        geo.icon(paint.painter, Icon::MusicNotes, min + size * 0.5, COVER_ICON, theme::text_secondary());
    }
}

/// A dark disc with play or pause in the middle of the cover, while there is something to play.
/// The accent play / pause button at the start of the progress row. Returns where the progress bar starts.
fn paint_play_button(paint: &CardPaint<'_>, geo: &Geo, state: &PlayState, column: &Column) -> f32 {
    if !state.has_sound {
        return column.left;
    }
    let center = vec2(column.left + PLAY_DISC * 0.5, column.top + column.height - PLAY_DISC * 0.5);
    let disc = Vec2::splat(PLAY_DISC);
    geo.fill(paint.painter, center - disc * 0.5, disc, radius(PLAY_DISC * 0.5 * geo.scale), theme::accent());
    let icon = if state.is_playing { Icon::Pause } else { Icon::Play };
    geo.icon(paint.painter, icon, center, PLAY_ICON, theme::icon_on_accent());
    column.left + PLAY_DISC + PLAY_GAP
}

fn paint_text(paint: &CardPaint<'_>, geo: &Geo, item: &Item, audio: &Audio, state: &PlayState, column: &Column) {
    let painter = paint.painter;
    let width = geo.size.x - column.left - PAD;
    let title = shown_title(item, audio);
    let title_line = Line { text: title, font: paint.fonts.strong(TITLE_FONT), color: theme::text_primary() };
    geo.line_mid(painter, title_line, vec2(column.left, column.top + TITLE_Y), width, Anchor::Start);
    let time = time_line(audio, state);
    let time_line = Line { text: &time, font: paint.fonts.regular(TIME_FONT), color: theme::text_secondary() };
    geo.line_mid(painter, time_line, vec2(column.left, column.top + TIME_Y), width, Anchor::Start);
}

fn shown_title<'a>(item: &'a Item, audio: &'a Audio) -> &'a str {
    if !audio.title.trim().is_empty() {
        return &audio.title;
    }
    if !item.name.trim().is_empty() {
        return &item.name;
    }
    "Untitled sound"
}

/// "0:12 / 3:40", with the loop region after it; "No sound yet" on an empty card.
fn time_line(audio: &Audio, state: &PlayState) -> String {
    if !state.has_sound {
        return "No sound yet: double-click to choose one".to_owned();
    }
    let mut line = match state.duration_ms {
        Some(duration_ms) => format!("{} / {}", clock(state.position_ms), clock(duration_ms)),
        None => clock(state.position_ms),
    };
    if let Some(region) = audio.loop_region {
        line.push_str(&format!(" · Loop {}–{}", clock(region.start_ms), clock(region.end_ms)));
    }
    line
}

/// The bar along the bottom of the text column: the loop region tinted, the played part in the accent.
fn paint_progress(paint: &CardPaint<'_>, geo: &Geo, region: Option<LoopRegion>, state: &PlayState, column: &Column) {
    let painter = paint.painter;
    let width = (geo.size.x - column.left - PAD).max(1.0);
    // The bar sits on the play button's middle line.
    let top = column.top + column.height - (PLAY_DISC + BAR_HEIGHT) * 0.5;
    let corners = radius(BAR_HEIGHT * 0.5 * geo.scale);
    geo.fill(painter, vec2(column.left, top), vec2(width, BAR_HEIGHT), corners, skeleton());
    let Some(duration_ms) = state.duration_ms.filter(|duration_ms| *duration_ms > 0) else { return };
    let fraction = |ms: u64| (ms as f32 / duration_ms as f32).clamp(0.0, 1.0);
    if let Some(region) = region {
        let start = fraction(region.start_ms) * width;
        let end = fraction(region.end_ms) * width;
        let span = vec2((end - start).max(1.0 / geo.scale), BAR_HEIGHT);
        geo.fill(painter, vec2(column.left + start, top), span, corners, theme::accent().gamma_multiply(0.3));
    }
    let played = fraction(state.position_ms) * width;
    if played > 0.0 {
        geo.fill(painter, vec2(column.left, top), vec2(played, BAR_HEIGHT), corners, theme::accent());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_shows_minutes_and_seconds() {
        assert_eq!(clock(7_900), "0:07");
        assert_eq!(clock(765_000), "12:45");
    }

    #[test]
    fn the_time_line_shows_the_position_the_length_and_the_loop() {
        let audio = Audio { loop_region: Some(LoopRegion { start_ms: 2_000, end_ms: 5_000 }), ..Default::default() };
        let state = PlayState { is_playing: true, position_ms: 3_000, duration_ms: Some(220_000), has_sound: true };
        assert_eq!(time_line(&audio, &state), "0:03 / 3:40 · Loop 0:02–0:05");
        let empty = PlayState { has_sound: false, ..state };
        assert!(time_line(&Audio::default(), &empty).starts_with("No sound yet"));
    }
}
