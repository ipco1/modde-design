//! The quick animation menu (MO2.4, pen X-series menus), its "More…" options window (MO15.1, MO15.2) and the stagger
//! dialog (MO8.5.2). The menu keeps its direction (in, out, both) and where the style is placed between uses; every
//! pick is `edit::styles::apply`, so the menu, the window and an agent's `animation_style_apply` are one command.

use super::edit::styles::{self, Direction, MAX_DURATION_MS, Place, QuickStyle, StaggerDraft, StyleKind};
use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, MenuRowKind, Segment, SegmentContent, SelectOption};
use eframe::egui::{self, Ui};
use fc_core::motion::apply::StaggerOrder;
use fc_core::motion::easing::EasingPreset;
use fc_core::motion::styles::Side;

/// Width of the options window and the stagger dialog (points).
const DIALOG_WIDTH: f32 = 360.0;
const FIELD_WIDTH: f32 = 160.0;

/// The menu's choices and the open dialogs. View state.
#[derive(Default)]
pub struct StyleUi {
    /// What the menu applies: its direction and placement stay from one pick to the next.
    pub quick: QuickStyle,
    /// The options window's draft, while it is open.
    pub options: Option<QuickStyle>,
    /// The stagger dialog's draft, while it is open.
    pub stagger: Option<StaggerDraft>,
}

// ponytail: the pen has no frame for this menu's In/Out/Both and placement controls, its options window or the
// stagger dialog; they are built from the kit's segmented control, select, property row and modal. Design them in
// the pen when the owner reviews.
/// The menu's rows: in, out or both and where it starts, one row per style (slide has a row for each side), then
/// "Stagger…" and "More…".
pub fn rows(app: &mut FrankApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let mut quick = app.motion_ui.style_ui.quick;
    let directions = [
        Segment::new(Direction::In, SegmentContent::Text("In")),
        Segment::new(Direction::Out, SegmentContent::Text("Out")),
        Segment::new(Direction::Both, SegmentContent::Text("Both")),
    ];
    widgets::segmented(ui, &mut quick.direction, &directions);
    let places = [
        Segment::new(Place::Playhead, SegmentContent::Text("Playhead")),
        Segment::new(Place::LayerEnds, SegmentContent::Text("Layer in/out")),
    ];
    if quick.direction == Direction::Both {
        widgets::menu_header(ui, "Both start at the layer's in and out points");
    } else {
        widgets::segmented(ui, &mut quick.place, &places);
    }
    widgets::menu_separator(ui);
    app.motion_ui.style_ui.quick = quick;
    let mut picked = None;
    for kind in StyleKind::ALL {
        if kind == StyleKind::Slide {
            for side in Side::ALL {
                let label = format!("Slide from {}", side.label());
                let style = QuickStyle { kind, side, ..quick };
                if widgets::menu_row(ui, MenuRowKind::Default, None, &label, &style_keys(&style)).clicked() {
                    picked = Some(style);
                }
            }
        } else {
            let style = QuickStyle { kind, ..quick };
            if widgets::menu_row(ui, MenuRowKind::Default, None, kind.label(), &style_keys(&style)).clicked() {
                picked = Some(style);
            }
        }
    }
    super::saved_style_ui::rows(app, ui);
    widgets::menu_separator(ui);
    let stagger_keys = crate::shortcuts::hint("motion.stagger");
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Stagger selected layers…", &stagger_keys).clicked() {
        open_stagger(app);
        ui.close();
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "More…", "").clicked() {
        app.motion_ui.style_ui.options = Some(quick);
        ui.close();
    }
    if let Some(style) = picked {
        styles::apply(app, &style);
        ui.close();
    }
}

/// The keys of the shortcut that runs `style` as the menu applies it (a style with a shortcut of its own), in the
/// set in use; empty for the rest.
fn style_keys(style: &QuickStyle) -> String {
    super::bars::QuickAnimation::of(style).map(|animation| crate::shortcuts::hint(animation.shortcut_id())).unwrap_or_default()
}

/// Opens the stagger dialog (the menu, a layer's menu).
pub fn open_stagger(app: &mut FrankApp) {
    app.motion_ui.style_ui.stagger = Some(StaggerDraft::default());
}

/// The two windows, while they are open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    show_options(app, ctx);
    show_stagger(app, ctx);
    super::saved_style_ui::show(app, ctx);
}

/// What a dialog's buttons asked for.
enum Choice {
    Apply,
    Cancel,
}

const EASINGS: [SelectOption<'static, Option<EasingPreset>>; 8] = [
    SelectOption { value: None, label: "The style's own" },
    SelectOption { value: Some(EasingPreset::Linear), label: "Linear" },
    SelectOption { value: Some(EasingPreset::EaseIn), label: "Ease in" },
    SelectOption { value: Some(EasingPreset::EaseOut), label: "Ease out" },
    SelectOption { value: Some(EasingPreset::EaseInOut), label: "Ease in and out" },
    SelectOption { value: Some(EasingPreset::EaseOutBack), label: "Overshoot" },
    SelectOption { value: Some(EasingPreset::Spring), label: "Spring" },
    SelectOption { value: Some(EasingPreset::SpringBouncy), label: "Bouncy spring" },
];

fn show_options(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut style) = app.motion_ui.style_ui.options else { return };
    let mut choice = None;
    let modal = egui::Modal::new(egui::Id::unique("fc-motion-style-options"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        if widgets::modal_title_bar(ui, "Animation style").clicked() {
            choice = Some(Choice::Cancel);
        }
        options_fields(ui, &mut style);
        widgets::modal_footer(ui, |ui| {
            if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Apply").clicked() {
                choice = Some(Choice::Apply);
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                choice = Some(Choice::Cancel);
            }
        });
    });
    if shown.should_close() && choice.is_none() {
        choice = Some(Choice::Cancel);
    }
    app.motion_ui.style_ui.options = Some(style);
    match choice {
        Some(Choice::Apply) => {
            app.motion_ui.style_ui.options = None;
            // The menu keeps these choices, so the next pick uses them too.
            app.motion_ui.style_ui.quick = style;
            styles::apply(app, &style);
        }
        Some(Choice::Cancel) => app.motion_ui.style_ui.options = None,
        None => {}
    }
}

fn options_fields(ui: &mut Ui, style: &mut QuickStyle) {
    let kinds: Vec<SelectOption<'_, StyleKind>> =
        StyleKind::ALL.into_iter().map(|kind| SelectOption { value: kind, label: kind.label() }).collect();
    widgets::property_row(ui, "Style", |ui| widgets::select(ui, "style-kind", &mut style.kind, &kinds, FIELD_WIDTH));
    let directions = [
        Segment::new(Direction::In, SegmentContent::Text("In")),
        Segment::new(Direction::Out, SegmentContent::Text("Out")),
        Segment::new(Direction::Both, SegmentContent::Text("Both")),
    ];
    widgets::property_row(ui, "Direction", |ui| widgets::segmented(ui, &mut style.direction, &directions));
    let places = [
        Segment::new(Place::Playhead, SegmentContent::Text("Playhead")),
        Segment::new(Place::LayerEnds, SegmentContent::Text("Layer in/out")),
    ];
    widgets::property_row(ui, "Starts at", |ui| {
        if style.direction == Direction::Both {
            ui.label("The layer's in and out points");
        } else {
            widgets::segmented(ui, &mut style.place, &places);
        }
    });
    if style.kind == StyleKind::Slide {
        let sides: Vec<SelectOption<'_, Side>> =
            Side::ALL.into_iter().map(|side| SelectOption { value: side, label: side.label() }).collect();
        widgets::property_row(ui, "Comes from", |ui| widgets::select(ui, "style-side", &mut style.side, &sides, FIELD_WIDTH));
    }
    if style.kind == StyleKind::Rotate {
        let angle = egui::DragValue::new(&mut style.angle).range(-720.0..=720.0).speed(1.0).suffix("°");
        widgets::property_row(ui, "Angle", |ui| widgets::drag_value(ui, angle, FIELD_WIDTH));
    }
    if style.kind == StyleKind::Blur {
        let blur = egui::DragValue::new(&mut style.blur).range(0.0..=fc_core::paint::MAX_BLUR).speed(0.5).suffix(" px");
        widgets::property_row(ui, "Blur", |ui| widgets::drag_value(ui, blur, FIELD_WIDTH));
    }
    let duration = egui::DragValue::new(&mut style.duration_ms).range(1.0..=MAX_DURATION_MS).speed(10.0).suffix(" ms");
    widgets::property_row(ui, "Duration", |ui| widgets::drag_value(ui, duration, FIELD_WIDTH));
    widgets::property_row(ui, "Easing", |ui| widgets::select(ui, "style-easing", &mut style.easing, &EASINGS, FIELD_WIDTH));
    if style.kind != StyleKind::Fade {
        widgets::checkbox(ui, &mut style.with_fade, "Fade along with it");
    }
    widgets::checkbox(ui, &mut style.chain, "After the layer's existing keys");
}

fn show_stagger(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut draft) = app.motion_ui.style_ui.stagger else { return };
    let count = super::edit::selected_nodes(app).len();
    let mut choice = None;
    let modal = egui::Modal::new(egui::Id::unique("fc-motion-stagger"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        if widgets::modal_title_bar(ui, "Stagger layers").clicked() {
            choice = Some(Choice::Cancel);
        }
        let amount = egui::DragValue::new(&mut draft.interval_ms).range(-MAX_DURATION_MS..=MAX_DURATION_MS).speed(5.0).suffix(" ms");
        widgets::property_row(ui, "Amount", |ui| widgets::drag_value(ui, amount, FIELD_WIDTH));
        widgets::property_row(ui, "Order", |ui| widgets::select(ui, "stagger-order", &mut draft.order, &ORDERS, FIELD_WIDTH));
        widgets::property_row(ui, "Spread", |ui| widgets::select(ui, "stagger-easing", &mut draft.easing, &SPREADS, FIELD_WIDTH));
        let hint = if count < 2 { "Select two layers or more first." } else { "Each layer starts that much after the one before." };
        ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        widgets::modal_footer(ui, |ui| {
            let apply = ui.add_enabled_ui(count >= 2, |ui| {
                widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Stagger")
            });
            if apply.inner.clicked() {
                choice = Some(Choice::Apply);
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                choice = Some(Choice::Cancel);
            }
        });
    });
    if shown.should_close() && choice.is_none() {
        choice = Some(Choice::Cancel);
    }
    app.motion_ui.style_ui.stagger = Some(draft);
    match choice {
        Some(Choice::Apply) => {
            app.motion_ui.style_ui.stagger = None;
            styles::stagger_with(app, &draft);
        }
        Some(Choice::Cancel) => app.motion_ui.style_ui.stagger = None,
        None => {}
    }
}

const ORDERS: [SelectOption<'static, StaggerOrder>; 7] = [
    SelectOption { value: StaggerOrder::Selection, label: "Selection order" },
    SelectOption { value: StaggerOrder::TopDown, label: "Top layer first" },
    SelectOption { value: StaggerOrder::BottomUp, label: "Bottom layer first" },
    SelectOption { value: StaggerOrder::LeftToRight, label: "Left to right" },
    SelectOption { value: StaggerOrder::RightToLeft, label: "Right to left" },
    SelectOption { value: StaggerOrder::TopToBottom, label: "Top to bottom" },
    SelectOption { value: StaggerOrder::BottomToTop, label: "Bottom to top" },
];

const SPREADS: [SelectOption<'static, Option<EasingPreset>>; 4] = [
    SelectOption { value: None, label: "Even" },
    SelectOption { value: Some(EasingPreset::EaseIn), label: "Ease in: bunched at the start" },
    SelectOption { value: Some(EasingPreset::EaseOut), label: "Ease out: bunched at the end" },
    SelectOption { value: Some(EasingPreset::EaseInOut), label: "Ease in and out" },
];
