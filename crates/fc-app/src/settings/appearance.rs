//! Settings › Appearance (pen `GC1vh`): theme cards (Light, Dark, System), interface scale, reduce motion, the undo
//! and redo buttons.
//!
//! MCP parity: Light and Dark are `view_set` `theme` (live), which runs the same [`crate::prefs::set_theme`];
//! System, the scale, reduce motion and the buttons are `prefs_set` (`theme_follows_system`, `interface_scale`,
//! `reduce_motion`, `shows_undo_redo`).

use super::rows;
use crate::app::FrankApp;
use crate::prefs::ReduceMotion;
use crate::theme::{self, Palette, ThemeMode};
use crate::widgets::{self, Segment, SegmentContent, SegmentedKind, SelectOption};
use eframe::egui::{self, CornerRadius, Painter, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use fc_core::remote::PrefsSet;

/// `Settings/ThemeCard`: a 168 × 104 preview, 8 px, the radio and its label (16 px).
const CARD_WIDTH: f32 = 168.0;
const PREVIEW_HEIGHT: f32 = 104.0;
const CARD_GAP_Y: f32 = 8.0;
const CHOICE_HEIGHT: f32 = 16.0;
const CARD_HEIGHT: f32 = PREVIEW_HEIGHT + CARD_GAP_Y + CHOICE_HEIGHT;
/// Space between the cards, and around the row of cards (pen: 16 between, 8 above, 16 below).
const CARDS_GAP: f32 = 16.0;
const CARDS_PADDING_TOP: f32 = 8.0;
const CARDS_PADDING_BOTTOM: f32 = 16.0;
/// The miniature interface inside a preview: a 14 px top bar over the canvas.
const MINI_TOP_HEIGHT: f32 = 14.0;
const MINI_RADIUS: u8 = 3;
/// The miniature's three blocks (two cards and an accent button), from the body's top-left corner (pen).
const MINI_BLOCKS: [(f32, f32, f32, f32); 3] = [(6.0, 6.0, 36.0, 26.0), (48.0, 6.0, 28.0, 40.0), (82.0, 6.0, 24.0, 16.0)];
/// Width of the Reduce motion select (pen: 176 px).
const SELECT_WIDTH: f32 = 176.0;

/// What the theme cards offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThemeChoice {
    Light,
    Dark,
    System,
}

const THEME_CARDS: [(ThemeChoice, &str); 3] =
    [(ThemeChoice::Light, "Light"), (ThemeChoice::Dark, "Dark"), (ThemeChoice::System, "System")];

const SCALES: [Segment<'static, f32>; 4] = [
    Segment::new(0.9, SegmentContent::Text("90 %")),
    Segment::new(1.0, SegmentContent::Text("100 %")),
    Segment::new(1.1, SegmentContent::Text("110 %")),
    Segment::new(1.25, SegmentContent::Text("125 %")),
];

const MOTION_CHOICES: [SelectOption<'static, ReduceMotion>; 3] = [
    SelectOption { value: ReduceMotion::FollowSystem, label: "Follow the system" },
    SelectOption { value: ReduceMotion::On, label: "On" },
    SelectOption { value: ReduceMotion::Off, label: "Off" },
];

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();

    rows::section_title(ui, "Theme");
    theme_picker(app, ui);
    rows::divider(ui);

    rows::section_title(ui, "Interface");
    let mut scale = prefs.interface_scale;
    // ponytail: the pen says "The board keeps its own zoom", but egui scales the whole window, the board too;
    // keeping the board's size needs the canvas to divide its zoom by the scale (owner's call, see the review).
    let description = "Size of panels, menus, text and the board.";
    rows::row(ui, "Interface scale", description, |ui| {
        if widgets::segmented_as(ui, SegmentedKind::Settings, &mut scale, &SCALES).changed() {
            set.interface_scale = Some(scale);
        }
    });
    let mut reduce_motion = prefs.reduce_motion;
    let description = "Turn off animations. Follows the system unless you change it.";
    rows::row(ui, "Reduce motion", description, |ui| {
        let id = "fc-settings-reduce-motion";
        if widgets::select(ui, id, &mut reduce_motion, &MOTION_CHOICES, SELECT_WIDTH).changed() {
            set.reduce_motion = Some(reduce_motion);
        }
    });
    let mut shows_undo_redo = prefs.shows_undo_redo;
    rows::row(ui, "Show undo and redo buttons", "Two buttons in the corner of the board.", |ui| {
        if rows::switch(ui, &mut shows_undo_redo).changed() {
            set.shows_undo_redo = Some(shows_undo_redo);
        }
    });
    super::apply(app, &set);
}

/// The three theme cards (`Settings/ThemeCard`), applying the one picked at once: Settings › Appearance and the
/// onboarding's Make it yours. 536 wide.
pub(crate) fn theme_picker(app: &mut FrankApp, ui: &mut Ui) {
    let follows_system = crate::prefs::with(|prefs| prefs.theme_follows_system);
    let current = if follows_system {
        ThemeChoice::System
    } else {
        match theme::mode() {
            ThemeMode::Light => ThemeChoice::Light,
            ThemeMode::Dark => ThemeChoice::Dark,
        }
    };
    match theme_cards(ui, current) {
        Some(ThemeChoice::Light) => crate::prefs::set_theme(ui.ctx(), ThemeMode::Light),
        Some(ThemeChoice::Dark) => crate::prefs::set_theme(ui.ctx(), ThemeMode::Dark),
        Some(ThemeChoice::System) => {
            let set = PrefsSet { theme_follows_system: Some(true), ..Default::default() };
            super::apply(app, &set);
        }
        None => {}
    }
}

/// The three theme cards in a row. Returns the one picked this frame, if it isn't `current`.
fn theme_cards(ui: &mut Ui, current: ThemeChoice) -> Option<ThemeChoice> {
    let mut picked = None;
    ui.add_space(CARDS_PADDING_TOP);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = CARDS_GAP;
        for (choice, label) in THEME_CARDS {
            if theme_card(ui, choice, label, choice == current) && choice != current {
                picked = Some(choice);
            }
        }
    });
    ui.add_space(CARDS_PADDING_BOTTOM);
    picked
}

/// `Settings/ThemeCard`. Returns whether it was clicked (the preview or the radio).
fn theme_card(ui: &mut Ui, choice: ThemeChoice, label: &str, is_selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(CARD_WIDTH, CARD_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let preview = Rect::from_min_size(rect.min, vec2(CARD_WIDTH, PREVIEW_HEIGHT));
    if ui.is_rect_visible(rect) {
        paint_preview(ui.painter(), preview, choice);
        let outline = if is_selected { theme::accent() } else { theme::border() };
        let radius = CornerRadius::same(theme::RADIUS_LG);
        ui.painter().rect_stroke(preview, radius, Stroke::new(1.0, outline), StrokeKind::Inside);
    }
    let choice_rect =
        Rect::from_min_size(pos2(rect.left(), preview.bottom() + CARD_GAP_Y), vec2(CARD_WIDTH, CHOICE_HEIGHT));
    let mut choice_ui = ui.new_child(egui::UiBuilder::new().max_rect(choice_rect));
    let radio = widgets::radio(&mut choice_ui, is_selected, label);
    response.clicked() || radio.clicked()
}

/// The miniature interface in each theme's colours; System shows light on the left and dark on the right.
fn paint_preview(painter: &Painter, preview: Rect, choice: ThemeChoice) {
    let radius = theme::RADIUS_LG;
    match choice {
        ThemeChoice::Light => paint_mini_ui(painter, preview, CornerRadius::same(radius), &theme::LIGHT),
        ThemeChoice::Dark => paint_mini_ui(painter, preview, CornerRadius::same(radius), &theme::DARK),
        ThemeChoice::System => {
            // One miniature, light on the left and dark on the right of the seam, as the pen draws it.
            let corners = CornerRadius::same(radius);
            paint_mini_ui(painter, preview, corners, &theme::LIGHT);
            let (_, right) = preview.split_left_right_at_fraction(0.5);
            let right_painter = painter.with_clip_rect(right.intersect(painter.clip_rect()));
            paint_mini_ui(&right_painter, preview, corners, &theme::DARK);
        }
    }
}

/// One miniature: the canvas, a top bar and three blocks, clipped to `rect`.
fn paint_mini_ui(painter: &Painter, rect: Rect, corners: CornerRadius, palette: &Palette) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    painter.rect_filled(rect, corners, palette.bg_canvas);
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), MINI_TOP_HEIGHT));
    let top_corners = CornerRadius { nw: corners.nw, ne: corners.ne, ..CornerRadius::ZERO };
    painter.rect_filled(top, top_corners, palette.bg_panel);
    let body = rect.min + vec2(0.0, MINI_TOP_HEIGHT);
    for (index, (x, y, width, height)) in MINI_BLOCKS.into_iter().enumerate() {
        let block = Rect::from_min_size(body + vec2(x, y), vec2(width, height));
        let fill = if index == MINI_BLOCKS.len() - 1 { palette.accent } else { palette.bg_panel };
        painter.rect_filled(block, MINI_RADIUS, fill);
    }
}
