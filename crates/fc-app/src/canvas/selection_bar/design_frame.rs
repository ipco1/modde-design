//! The Design frame bar (pen `Bar/Design frame`, X-06's "Add motion"): Fill ▾ | Auto layout, Create component | Send
//! to Draft, Add motion ▾. Each button runs what its key or menu row runs: the fill is `item_style`, Auto layout is
//! Shift+A (`layout_set`) or Alt+Shift+A on a frame that has it, Create component is Ctrl+Alt+K (`design_apply`),
//! Send to Draft is the context menu's (`item_create` of a frame preview, MO28), and Add motion opens Motion on the
//! frame's composition (made with `composition_create` when it has none) and sets a key on the property
//! (`keys_set`), or opens the animation style window.

use super::BarTarget;
use super::design_text::{color_popover, dark_menu, to_color32};
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::canvas;
use crate::design;
use crate::icons::Icon;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Ui};
use fc_core::command::ItemStyle;
use fc_core::motion::composition::Property;
use fc_core::{Command, Id, ItemKind};

const FILL: &str = "design_frame.fill";
const ADD_MOTION: &str = "design_frame.add_motion";

/// The rows of "Add motion" (pen `Design frame · Add motion open`) and of its "More" part.
const MOTION_ROWS: [(&str, &[Property]); 4] = [
    ("Position", &[Property::X, Property::Y]),
    ("Scale", &[Property::ScaleX, Property::ScaleY]),
    ("Rotation", &[Property::Rotation]),
    ("Opacity", &[Property::Opacity]),
];
// ponytail: the pen leaves "More ›" empty; these are the rest of Motion's property keys (Alt+Shift+E is size).
const MORE_MOTION_ROWS: [(&str, &[Property]); 4] = [
    ("Size", &[Property::Width, Property::Height]),
    ("Corner radius", &[Property::Radius]),
    ("Fill", &[Property::Fill]),
    ("Blur", &[Property::Blur]),
];

/// What a click in the bar asks for, run after the bar is drawn.
enum Action {
    AutoLayout { has_layout: bool },
    CreateComponent,
    SendToDraft,
    AddKeys(&'static [Property]),
    AnimationStyle,
}

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let &[id] = target.items.as_slice() else { return };
    let Some(item) = app.doc.item(id).cloned() else { return };
    let ItemKind::Frame(frame) = &item.kind else { return };
    let board = target.board;
    let ctx = ui.ctx().clone();
    let mut action = None;

    let fill_button = parts::color(ui, Some(to_color32(item.style.fill)), "Fill", state(&ctx, FILL));
    if fill_button.clicked() {
        parts::toggle_popover(&ctx, FILL);
    }
    let mut fill = None;
    parts::popover(ui, FILL, &fill_button, target.is_below, |ui| {
        fill = color_popover(app, ui, board, id, item.style.fill, false);
    });
    parts::divider(ui);

    let has_layout = frame.layout.is_some();
    let (layout_state, layout_tip) = match (frame.role.is_artboard(), has_layout) {
        (false, _) => (ButtonState::Disabled, "Auto layout works on frames"),
        (true, true) => (ButtonState::On, "Remove auto layout (Alt+Shift+A)"),
        (true, false) => (ButtonState::Rest, "Add auto layout (Shift+A)"),
    };
    if parts::button(ui, Icon::Rows, layout_tip, layout_state).clicked() {
        action = Some(Action::AutoLayout { has_layout });
    }
    let (component_state, component_tip) = if item.component.is_some() {
        (ButtonState::Disabled, "Already a component or an instance")
    } else {
        (ButtonState::Rest, "Create component (Ctrl+Alt+K)")
    };
    if parts::button(ui, Icon::DiamondsFour, component_tip, component_state).clicked() {
        action = Some(Action::CreateComponent);
    }
    parts::divider(ui);

    let is_top = crate::motion::top_frame_of(app, id) == Some(id);
    let (send_state, send_tip) = if is_top {
        (ButtonState::Rest, "Send to Draft")
    } else {
        (ButtonState::Disabled, "Only a top-level frame can go to Draft")
    };
    if parts::button(ui, Icon::PaperPlaneTilt, send_tip, send_state).clicked() {
        action = Some(Action::SendToDraft);
    }
    let motion_state = if is_top { state(&ctx, ADD_MOTION) } else { ButtonState::Disabled };
    let motion_tip = if is_top { "Add motion" } else { "Only a top-level frame can be animated" };
    let motion_button = parts::menu_button(ui, Icon::MagicWand, motion_tip, motion_state);
    if motion_button.clicked() {
        parts::toggle_popover(&ctx, ADD_MOTION);
    }
    parts::popover(ui, ADD_MOTION, &motion_button, target.is_below, |ui| {
        dark_menu(ui);
        if let Some(picked) = motion_menu(ui) {
            action = Some(picked);
            parts::close_popover(ui.ctx());
        }
    });

    if let Some(fill) = fill {
        canvas::emit(app, Command::ItemStyle(ItemStyle { board, item: id, fill: Some(fill), ..Default::default() }));
    }
    if let Some(action) = action {
        run(app, &ctx, id, action);
    }
}

fn state(ctx: &egui::Context, name: &'static str) -> ButtonState {
    parts::state_for(ctx, name, ButtonState::Rest)
}

/// The "Add motion" rows; "More" opens the rest of the properties under it.
fn motion_menu(ui: &mut Ui) -> Option<Action> {
    let more_id = egui::Id::unique("fc-bar-add-motion-more");
    let mut picked = None;
    for (label, properties) in MOTION_ROWS {
        if widgets::menu_row(ui, MenuRowKind::Default, None, label, "").clicked() {
            picked = Some(Action::AddKeys(properties));
        }
    }
    let is_more_open = ui.data(|data| data.get_temp::<bool>(more_id)).unwrap_or(false);
    if widgets::menu_row(ui, MenuRowKind::Submenu, None, "More", "").clicked() {
        ui.data_mut(|data| data.insert_temp(more_id, !is_more_open));
    }
    if is_more_open {
        for (label, properties) in MORE_MOTION_ROWS {
            if widgets::menu_row(ui, MenuRowKind::Default, None, label, "").clicked() {
                picked = Some(Action::AddKeys(properties));
            }
        }
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Apply animation style…", "").clicked() {
        picked = Some(Action::AnimationStyle);
    }
    if picked.is_some() {
        ui.data_mut(|data| data.remove::<bool>(more_id));
    }
    picked
}

fn run(app: &mut FrankApp, ctx: &egui::Context, frame: Id, action: Action) {
    match action {
        Action::AutoLayout { has_layout: false } => design::add_auto_layout(app),
        Action::AutoLayout { has_layout: true } => design::figma_keys::remove_auto_layout(app),
        Action::CreateComponent => design::components::create_component(app),
        Action::SendToDraft => crate::motion::edit::send_to_draft(app, ctx, frame),
        Action::AddKeys(properties) => {
            // Opens the selected frame's composition, making it when the frame has none.
            crate::motion::enter(app);
            let Some(composition) = crate::motion::composition(app) else { return };
            let missing: Vec<Property> = properties
                .iter()
                .copied()
                .filter(|property| !crate::motion::edit::is_animated(composition, frame, *property))
                .collect();
            for property in missing {
                crate::motion::edit::toggle_key(app, frame, property);
            }
        }
        Action::AnimationStyle => {
            crate::motion::enter(app);
            let quick = app.motion_ui.style_ui.quick;
            app.motion_ui.style_ui.options = Some(quick);
        }
    }
}
