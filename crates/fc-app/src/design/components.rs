//! Components in a design space (kit G-06; the model is `fc_core::components`): Ctrl+Alt+K makes the selection a
//! main component, Ctrl+Alt+B detaches an instance, components and instances are outlined and listed in purple, and
//! the Assets tab lists the space's components (a click places an instance, a drag drops one where it lands). The
//! properties panel's instance section is `inspector/design/component.rs`.
//!
//! Every change is one `design_apply` (`Command::Design`), the same operations agents use.

use super::is_design_board;
use crate::app::FrankApp;
use crate::canvas;
use crate::icons::{self, Icon};
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{self, Color32, Key, KeyboardShortcut, Modifiers, RichText, Sense, Ui, vec2};
use fc_core::components::ComponentRole;
use fc_core::design_tree::apply::{ComponentCreateOp, ComponentSpec, DetachOp, InsertOp, MoveOp};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef, NodeSpec, NodeType};
use fc_core::{Command, Document, Id, Item, ItemKind, V2, v2};

/// Height of a component row in the Assets tab (screen points).
const ASSET_ROW_HEIGHT: f32 = 28.0;

/// The component keys, Figma's.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.create_component",
        name: "Create component",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::K)]),
        scope: Scope::Canvas,
        run: create_component,
    },
    Binding {
        id: "design.detach",
        name: "Detach instance",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::B)]),
        scope: Scope::Canvas,
        run: detach_selection,
    },
];

/// A main component dragged out of the Assets tab.
#[derive(Clone, Copy, Debug)]
struct ComponentDrag(Id);

/// Whether the item is a main, a set, an instance or a node inside an instance.
pub fn is_component_node(item: &Item) -> bool {
    item.component.is_some()
}

/// The selection colour of an item: purple for components and instances, blue for the rest.
pub fn selection_color(item: &Item) -> Color32 {
    if is_component_node(item) { theme::selection_component() } else { theme::selection_box() }
}

/// The layers panel's icon for a main, a set or an instance (`None`: the kind's own icon).
pub fn layer_icon(item: &Item) -> Option<Icon> {
    match item.component.as_ref()? {
        ComponentRole::Main(_) | ComponentRole::Set(_) => Some(Icon::DiamondsFour),
        ComponentRole::Instance(_) => Some(Icon::Diamond),
        ComponentRole::Part(_) => None,
    }
}

/// The layers panel's name colour: violet inside components and instances.
pub fn layer_text_color(item: &Item, plain: Color32) -> Color32 {
    if is_component_node(item) && !item.is_hidden { theme::text_component() } else { plain }
}

/// The layers panel's icon colour.
pub fn layer_icon_color(item: &Item) -> Color32 {
    if layer_icon(item).is_some() { theme::selection_component() } else { theme::icon_secondary() }
}

/// Ctrl+Alt+K: one selected frame becomes a main component; any other selection is put in a new frame that does.
pub fn create_component(app: &mut FrankApp) {
    if !is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    let board = app.current;
    let selected = app.sel.items.clone();
    let single_frame = match selected.as_slice() {
        [only] => {
            let is_plain_frame = |item: &&Item| matches!(item.kind, ItemKind::Frame(_)) && item.component.is_none();
            app.doc.item(*only).filter(is_plain_frame)
        }
        _ => None,
    };
    let ops = match single_frame {
        Some(frame) => vec![create_op(NodeRef::Id(frame.id))],
        None => wrap_ops(&app.doc, &selected),
    };
    let Some(ops) = Some(ops).filter(|ops| !ops.is_empty()) else { return };
    let Ok(outcome) = app.dispatch(Command::Design(DesignCommand::Apply(DesignApply { board, ops }))) else { return };
    if let Some(wrapper) = outcome.names.get(WRAPPER_KEY) {
        app.sel.set(*wrapper);
    }
}

/// The key the new frame around a selection gets in [`wrap_ops`].
const WRAPPER_KEY: &str = "component";

fn create_op(node: NodeRef) -> DesignOp {
    DesignOp::ComponentCreate(ComponentCreateOp { node, variant: Default::default(), property_definitions: Vec::new() })
}

/// A frame around the selected nodes (in the first one's parent, at their box), the nodes moved into it, and the
/// frame made a component. Nothing when a node is inside an instance.
fn wrap_ops(doc: &Document, selected: &[Id]) -> Vec<DesignOp> {
    let items: Vec<&Item> = selected.iter().filter_map(|id| doc.item(*id)).collect();
    let Some(first) = items.first() else { return Vec::new() };
    if items.iter().any(|item| matches!(item.component, Some(ComponentRole::Part(_)))) {
        return Vec::new();
    }
    let parent = fc_core::design_tree::tree_parent(first);
    let mut min = v2(f32::INFINITY, f32::INFINITY);
    let mut max = v2(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for item in &items {
        let (corner, size) = fc_core::design_tree::relative_box(doc, item);
        min = min.min(corner);
        max = max.max(corner + size);
    }
    let size = max - min;
    let props = NodeProps {
        name: Some("Component".into()),
        x: Some(min.x),
        y: Some(min.y),
        width: Some(fc_core::design_tree::spec::Dimension::Fixed(size.x.max(1.0))),
        height: Some(fc_core::design_tree::spec::Dimension::Fixed(size.y.max(1.0))),
        fill: Some(fc_core::design_tree::spec::ColorValue::Text("none".into())),
        clip: Some(false),
        ..NodeProps::default()
    };
    let node = NodeSpec {
        node_type: NodeType::Frame,
        key: Some(WRAPPER_KEY.into()),
        props,
        children: Vec::new(),
        component: ComponentSpec::default(),
    };
    let mut ops = vec![DesignOp::Insert(InsertOp { parent: parent.map(NodeRef::Id), index: None, node })];
    for item in &items {
        let wrapper = Some(NodeRef::Key(format!("@{WRAPPER_KEY}")));
        ops.push(DesignOp::Move(MoveOp { node: NodeRef::Id(item.id), parent: Some(wrapper), index: None, slot: None }));
    }
    ops.push(create_op(NodeRef::Key(format!("@{WRAPPER_KEY}"))));
    ops
}

/// Ctrl+Alt+B: the selected instances become plain frames.
pub fn detach_selection(app: &mut FrankApp) {
    if !is_design_board(app) {
        return;
    }
    let instances: Vec<Id> = app
        .sel
        .items
        .iter()
        .copied()
        .filter(|id| app.doc.item(*id).and_then(fc_core::components::instance).is_some_and(|i| i.source.is_none()))
        .collect();
    if instances.is_empty() {
        return;
    }
    let ops = instances.into_iter().map(|id| DesignOp::Detach(DetachOp { node: NodeRef::Id(id) })).collect();
    canvas::emit(app, Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops })));
}

/// Places an instance of `main` with its top-left corner at `corner` (world units, on the board), and selects it.
pub fn place_instance(app: &mut FrankApp, main: Id, corner: V2) {
    let props = NodeProps { x: Some(corner.x), y: Some(corner.y), ..NodeProps::default() };
    let extra = ComponentSpec { component: Some(NodeRef::Id(main)), ..ComponentSpec::default() };
    let node = NodeSpec {
        node_type: NodeType::Instance,
        key: Some("placed".into()),
        props,
        children: Vec::new(),
        component: extra,
    };
    let ops = vec![DesignOp::Insert(InsertOp { parent: None, index: None, node })];
    let apply = DesignApply { board: app.current, ops };
    let Ok(outcome) = app.dispatch(Command::Design(DesignCommand::Apply(apply))) else { return };
    if let Some(placed) = outcome.names.get("placed") {
        app.sel.set(*placed);
    }
}

/// The space's main components in layer order, with their names.
fn mains(doc: &Document) -> Vec<(Id, String)> {
    doc.items
        .iter()
        .filter(|item| fc_core::components::is_main(item))
        .map(|item| (item.id, item.name.clone()))
        .collect()
}

/// The Assets tab's "Components" list: a click places an instance in the middle of the view, a drag where it is
/// dropped.
pub fn assets_section(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    widgets::section_header(ui, "Local components", None);
    let is_match = |name: &String| query.is_empty() || name.to_lowercase().contains(query);
    let mains: Vec<(Id, String)> = mains(&app.doc).into_iter().filter(|(_, name)| is_match(name)).collect();
    if mains.is_empty() {
        let text = "No components yet. Select a frame and press Ctrl+Alt+K.";
        ui.label(RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        return;
    }
    let mut picked = None;
    for (id, name) in &mains {
        let row_size = vec2(ui.available_width(), ASSET_ROW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(row_size, Sense::click_and_drag());
        if response.hovered() {
            ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_hover);
        }
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + theme::ICON_SIZE, rect.center().y),
            egui::Vec2::splat(theme::ICON_SIZE),
        );
        icons::paint(ui.painter(), icon_rect, Icon::DiamondsFour, theme::selection_component());
        let text_pos = egui::pos2(icon_rect.right() + 8.0, rect.center().y);
        let font = theme::regular(theme::UI_SM);
        ui.painter().text(text_pos, egui::Align2::LEFT_CENTER, name, font, theme::text_component());
        let response = response.tooltip("Click places an instance in the view, drag drops one");
        response.dnd_set_drag_payload(ComponentDrag(*id));
        if response.clicked() {
            picked = Some(*id);
        }
    }
    if let Some(main) = picked {
        let view = app.canvas.rect;
        let center = app.canvas.cam.to_world(view, view.center());
        let half = app.doc.item(main).map_or(V2::ZERO, |item| item.transform.size * 0.5);
        place_instance(app, main, center - half);
    }
}

/// A component released over the canvas this frame becomes an instance there.
pub fn accept_drop(app: &mut FrankApp, ui: &Ui, rect: egui::Rect) {
    let ctx = ui.ctx();
    let Some(pointer) = ctx.pointer_hover_pos().filter(|pointer| rect.contains(*pointer)) else { return };
    if !ctx.input(|input| input.pointer.any_released()) {
        return;
    }
    let Some(dragged) = egui::DragAndDrop::take_payload::<ComponentDrag>(ctx) else { return };
    let ComponentDrag(main) = *dragged;
    let at = app.canvas.cam.to_world(rect, pointer);
    let half = app.doc.item(main).map_or(V2::ZERO, |item| item.transform.size * 0.5);
    place_instance(app, main, at - half);
}

#[cfg(test)]
mod tests {
    use super::super::canvas_tests::Harness;
    use eframe::egui::{Key, Modifiers};
    use fc_core::{ItemKind, v2};

    #[test]
    fn ctrl_alt_k_makes_the_selection_a_component_and_an_instance_follows_it() {
        let mut harness = Harness::new("components-create");
        let first = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(40.0, 40.0));
        let second = harness.create(ItemKind::Ellipse, v2(60.0, 0.0), v2(40.0, 40.0));
        harness.frame(vec![]);
        harness.app.sel.items = vec![first, second];
        harness.key(Key::K, Modifiers::COMMAND.plus(Modifiers::ALT));
        let main = harness.app.sel.single().expect("the new component is selected");
        let main_item = harness.app.doc.item(main).unwrap();
        assert!(fc_core::components::is_main(main_item));
        assert_eq!(harness.app.doc.item(first).unwrap().frame, Some(main));
        super::place_instance(&mut harness.app, main, v2(0.0, 200.0));
        let instance = harness.app.sel.single().unwrap();
        let parts = harness.app.doc.items.iter().filter(|item| item.frame == Some(instance)).count();
        assert_eq!(parts, 2);
        harness.key(Key::B, Modifiers::COMMAND.plus(Modifiers::ALT));
        assert!(harness.app.doc.item(instance).unwrap().component.is_none(), "Ctrl+Alt+B detaches");
    }
}
