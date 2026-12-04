//! Components in a design space (kit G-06; the model is `fc_core::components`): Ctrl+Alt+K makes the selection a
//! main component, Ctrl+Alt+B detaches an instance, components and instances are outlined and listed in purple, and
//! the Assets tab lists the space's components (a click places an instance, a drag drops one where it lands). The
//! properties panel's instance section is `inspector/design/component.rs`.
//!
//! Every change is one `design_apply` (`Command::Design`), the same operations agents use.
//!
//! Ctrl+Alt+Shift+V combines the selected frames and components as variants (`component_combine`). The Assets tab
//! also lists the components of the space's other pages; clicking or dragging one makes an instance here
//! (`component_link` + `insert`), and the instance follows the main on its page.

use super::component_actions::{self, SwapTarget};
use super::is_design_board;
use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{self, Color32, Key, KeyboardShortcut, Modifiers, Rect, RichText, Sense, Ui, vec2};
use crate::media::frame_preview::{FramePreviews, PreviewFrame, PreviewKey, PreviewRequest};
use fc_core::components::{self, ComponentRole};
use fc_core::design_tree::apply::{
    ComponentCombineOp, ComponentCreateOp, ComponentLinkOp, ComponentSpec, DetachOp, InsertOp, InstanceSetOp, MoveOp,
};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef, NodeSpec, NodeType};
use fc_core::{BoardId, Command, Document, Id, Item, ItemKind, V2, v2};

/// A component tile in the Assets tab (pen `Assets/ComponentTile`): a 108 × 72 thumbnail, 6 px, then the name at
/// 11 px on a 14 px line. Two tiles and the gap between them fill the 240 px panel.
pub const TILE_WIDTH: f32 = 108.0;
pub const TILE_THUMB_HEIGHT: f32 = 72.0;
const TILE_NAME_GAP: f32 = 6.0;
const TILE_NAME_HEIGHT: f32 = 14.0;
/// The whole tile: thumbnail, gap and name.
pub const TILE_HEIGHT: f32 = TILE_THUMB_HEIGHT + TILE_NAME_GAP + TILE_NAME_HEIGHT;
/// Gap between tiles, across and down.
const TILE_GAP: f32 = 8.0;
/// Room kept around the component's picture inside its thumbnail.
const TILE_PREVIEW_PADDING: f32 = 8.0;
/// Height of the row that names another page's components and opens that page.
const PAGE_HEADER_HEIGHT: f32 = 28.0;
/// Inset of that row's label.
const PAGE_HEADER_INSET: f32 = 8.0;

/// Ctrl+Alt+Shift, the modifiers of Combine as variants.
const COMMAND_ALT_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT).plus(Modifiers::SHIFT);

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
    Binding {
        id: "design.combine_variants",
        name: "Combine as variants",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(COMMAND_ALT_SHIFT, Key::V)]),
        scope: Scope::Canvas,
        run: combine_selection,
    },
];

/// A main component dragged out of the Assets tab.
#[derive(Clone, Copy, Debug)]
struct ComponentDrag(Id);

/// A component of another page dragged out of the Assets tab.
#[derive(Clone, Copy, Debug)]
struct LibraryDrag {
    page: BoardId,
    main: Id,
}

/// Key the linked copy gets in the operations that place an instance of it.
const LINKED_KEY: &str = "linked";

/// Whether the item is a main, a set, an instance or a node inside an instance.
pub fn is_component_node(item: &Item) -> bool {
    item.component.is_some()
}

/// The selection colour of an item: purple for components and instances, blue for the rest.
pub fn selection_color(item: &Item) -> Color32 {
    if is_component_node(item) { theme::selection_component() } else { theme::selection_box() }
}

/// The layers panel's icon for a main, a set, an instance or a slot (`None`: the kind's own icon).
pub fn layer_icon(item: &Item) -> Option<Icon> {
    // A slot, in a main or in an instance (kit `icon/comp/slot`).
    if components::is_slot(item) && item.component.as_ref().is_none_or(|role| matches!(role, ComponentRole::Part(_))) {
        return Some(Icon::SelectionAll);
    }
    match item.component.as_ref()? {
        ComponentRole::Main(_) => Some(Icon::DiamondsFour),
        ComponentRole::Set(_) => Some(Icon::Stack),
        ComponentRole::Instance(_) => Some(Icon::Diamond),
        ComponentRole::Part(_) => None,
    }
}

/// The layers panel's name colour: violet inside components and instances.
pub fn layer_text_color(item: &Item, plain: Color32) -> Color32 {
    if is_component_node(item) && !item.is_hidden { theme::text_component() } else { plain }
}

/// The layers panel's icon colour: violet for a component or instance, `icon/default` for the rest (pen
/// `Layers/Row`), faded while the layer is hidden.
pub fn layer_icon_color(item: &Item) -> Color32 {
    if item.is_hidden {
        return theme::icon_disabled();
    }
    if layer_icon(item).is_some() { theme::selection_component() } else { theme::icon_default() }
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
    place_instance_in(app, main, corner, &DropHome::Board);
}

/// Where a dropped instance goes: the board, a frame, or a place in an auto layout flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DropHome {
    Board,
    Frame(Id),
    Flow(fc_core::auto_layout::FlowSlot),
}

/// What a drop at `at` lands in: an auto layout frame (at the slot under the pointer), another frame it can take
/// content, or the board. A frame inside an instance takes nothing unless it is a slot.
pub fn drop_home(doc: &Document, at: V2) -> DropHome {
    use fc_core::auto_layout;
    let takes_content = |frame: Id| {
        doc.item(frame).is_some_and(|item| {
            item.component.is_none() || components::is_main(item) || components::is_slot_part(item)
        })
    };
    if let Some(frame) = auto_layout::flow_frame_at(doc, at, &[]).filter(|frame| takes_content(*frame)) {
        return match auto_layout::flow_slot(doc, frame, at, &[]) {
            Some(slot) => DropHome::Flow(slot),
            None => DropHome::Frame(frame),
        };
    }
    let frame = fc_core::kinds::frame::frame_at(doc, at, &std::collections::HashSet::new());
    match frame.filter(|frame| takes_content(*frame)) {
        Some(frame) => DropHome::Frame(frame),
        None => DropHome::Board,
    }
}

/// The node an instance placed by [`place_instance_in`] gets as a key.
const PLACED_KEY: &str = "placed";

/// Insert, and for a frame or a flow a move into it that keeps the instance where it was dropped.
fn insert_ops(component: NodeRef, corner: V2, home: &DropHome) -> Vec<DesignOp> {
    let props = NodeProps { x: Some(corner.x), y: Some(corner.y), ..NodeProps::default() };
    let extra = ComponentSpec { component: Some(component), ..ComponentSpec::default() };
    let node = NodeSpec {
        node_type: NodeType::Instance,
        key: Some(PLACED_KEY.into()),
        props,
        children: Vec::new(),
        component: extra,
    };
    let mut ops = vec![DesignOp::Insert(InsertOp { parent: None, index: None, node })];
    let placed = NodeRef::Key(format!("@{PLACED_KEY}"));
    match home {
        DropHome::Board => {}
        DropHome::Frame(frame) => {
            ops.push(DesignOp::Move(MoveOp { node: placed, parent: Some(Some(NodeRef::Id(*frame))), index: None, slot: None }));
        }
        DropHome::Flow(slot) => {
            let parent = Some(Some(NodeRef::Id(slot.frame)));
            ops.push(DesignOp::Move(MoveOp { node: placed, parent, index: None, slot: slot.slot }));
        }
    }
    ops
}

/// [`place_instance`] into `home`.
pub fn place_instance_in(app: &mut FrankApp, main: Id, corner: V2, home: &DropHome) {
    apply_ops(app, insert_ops(NodeRef::Id(main), corner, home), Some(PLACED_KEY));
}

/// What the selection can be combined as variants: frames and mains that are not in a set, instances or copies from
/// another page. Empty unless every selected node qualifies and there are at least two.
pub fn combinable(doc: &Document, selected: &[Id]) -> Vec<Id> {
    let qualifies = |id: &Id| {
        let Some(item) = doc.item(*id) else { return false };
        let is_frame = matches!(item.kind, ItemKind::Frame(_));
        let is_plain = match &item.component {
            None => true,
            Some(ComponentRole::Main(_)) => components::linked(item).is_none(),
            Some(ComponentRole::Set(_) | ComponentRole::Instance(_) | ComponentRole::Part(_)) => false,
        };
        let is_in_set = item
            .frame
            .and_then(|frame| doc.item(frame))
            .is_some_and(|holder| matches!(holder.component, Some(ComponentRole::Set(_))));
        is_frame && is_plain && !is_in_set
    };
    if selected.len() < 2 || !selected.iter().all(qualifies) {
        return Vec::new();
    }
    selected.to_vec()
}

/// Ctrl+Alt+Shift+V: the selected frames and components become the variants of a new component set.
pub fn combine_selection(app: &mut FrankApp) {
    if !is_design_board(app) {
        return;
    }
    let nodes = combinable(&app.doc, &app.sel.items);
    if nodes.is_empty() {
        return;
    }
    let combine = ComponentCombineOp {
        nodes: nodes.into_iter().map(NodeRef::Id).collect(),
        key: Some(COMBINED_KEY.into()),
        name: None,
        property_definitions: Vec::new(),
    };
    apply_ops(app, vec![DesignOp::ComponentCombine(combine)], Some(COMBINED_KEY));
}

/// Key the new set gets in [`combine_selection`].
const COMBINED_KEY: &str = "variants";

/// Applies `ops` as one `design_apply` on the current board and selects the node the outcome names `select_key`,
/// returning it.
pub fn apply_ops(app: &mut FrankApp, ops: Vec<DesignOp>, select_key: Option<&str>) -> Option<Id> {
    let board = app.current;
    let outcome = app.dispatch(Command::Design(DesignCommand::Apply(DesignApply { board, ops }))).ok()?;
    let id = *select_key.and_then(|key| outcome.names.get(key))?;
    app.sel.set(id);
    Some(id)
}

/// A component of another page of the space, as the Assets tab and the instance's swap list show it.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryEntry {
    /// The main (a variant, for a set) on its page.
    pub main: Id,
    /// "Pill", or "Button / kind=primary" for a variant.
    pub label: String,
    /// What the Assets tab shows: the name of a lone main or of a set (on its first variant only).
    pub asset_label: Option<String>,
    /// Its size on its page (world units), to centre the instance where it is placed.
    pub size: V2,
}

/// The components of one other page.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryPage {
    pub board: BoardId,
    pub name: String,
    pub entries: Vec<LibraryEntry>,
}

/// The components of the other pages of the current design space (a page's own linked copies don't count).
pub fn library_pages(app: &FrankApp) -> Vec<LibraryPage> {
    let pages = fc_core::design_pages::read(&app.ws, app.current).into_iter().flatten();
    pages
        .filter(|page| page.board != app.current)
        .filter_map(|page| {
            let doc = &app.ws.board(page.board)?.doc;
            let entries = library_entries(doc);
            (!entries.is_empty()).then_some(LibraryPage { board: page.board, name: page.name, entries })
        })
        .collect()
}

fn library_entries(doc: &Document) -> Vec<LibraryEntry> {
    let mut entries = Vec::new();
    for item in doc.items.iter().filter(|item| components::is_main(item) && components::linked(item).is_none()) {
        let set = item.frame.and_then(|frame| doc.item(frame)).filter(|holder| {
            matches!(holder.component, Some(ComponentRole::Set(_)))
        });
        let (label, asset_label) = match set {
            None => (item.name.clone(), Some(item.name.clone())),
            Some(set) => {
                let is_first = doc.items.iter().find(|other| other.frame == Some(set.id)).map(|first| first.id)
                    == Some(item.id);
                (format!("{} / {}", set.name, item.name), is_first.then(|| set.name.clone()))
            }
        };
        entries.push(LibraryEntry { main: item.id, label, asset_label, size: item.transform.size });
    }
    entries
}

/// Places an instance of the component `main` of `page` with its top-left corner at `corner`: links a copy of it to
/// this page first (`component_link`), in the same step.
pub fn insert_from_page(app: &mut FrankApp, page: BoardId, main: Id, corner: V2) {
    insert_from_page_in(app, page, main, corner, &DropHome::Board);
}

/// [`insert_from_page`] into `home`.
pub fn insert_from_page_in(app: &mut FrankApp, page: BoardId, main: Id, corner: V2, home: &DropHome) {
    let link = ComponentLinkOp { page, node: main, key: Some(LINKED_KEY.into()) };
    let mut ops = vec![DesignOp::ComponentLink(link)];
    ops.extend(insert_ops(NodeRef::Key(format!("@{LINKED_KEY}")), corner, home));
    apply_ops(app, ops, Some(PLACED_KEY));
}

/// Swaps the instance to the component `main` of `page` (linking a copy of it to this page in the same step).
pub fn swap_to_page(app: &mut FrankApp, instance: Id, page: BoardId, main: Id) {
    let link = ComponentLinkOp { page, node: main, key: Some(LINKED_KEY.into()) };
    let swap = InstanceSetOp {
        node: NodeRef::Id(instance),
        component: Some(NodeRef::Key(format!("@{LINKED_KEY}"))),
        variant: Default::default(),
        properties: Default::default(),
        overrides: Default::default(),
        exposed: None,
    };
    apply_ops(app, vec![DesignOp::ComponentLink(link), DesignOp::InstanceSet(swap)], None);
}

/// One component tile (pen `Assets/ComponentTile`): the component drawn small in a `bg/input` thumbnail, its name
/// under it, and a violet outline on the thumbnail while the pointer is over it. The picture comes from the frame
/// preview worker (`media/frame_preview.rs`: rendered off the UI thread, once per board revision, only for tiles on
/// screen), so a long list costs the tiles in view.
fn component_tile(
    ui: &mut Ui,
    previews: &mut FramePreviews,
    source: &Document,
    key: PreviewKey,
    name: &str,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(TILE_WIDTH, TILE_HEIGHT), Sense::click_and_drag());
    let response = response.tooltip(&format!("{name}: {tooltip}"));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let thumb = Rect::from_min_size(rect.min, vec2(TILE_WIDTH, TILE_THUMB_HEIGHT));
    let ctx = ui.ctx().clone();
    let request = PreviewRequest {
        key,
        source,
        display_px: TILE_WIDTH * ctx.pixels_per_point(),
        wants_play: false,
        is_hovered: false,
    };
    let picture = previews.frame(&ctx, &request);
    let painter = ui.painter();
    painter.rect_filled(thumb, theme::RADIUS_MD, theme::bg_input());
    match picture {
        PreviewFrame::Ready { texture, size } => {
            let area = thumb.shrink(TILE_PREVIEW_PADDING);
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            // White is the texture's tint (the picture as rendered), not a chrome colour.
            painter.image(texture, fit_inside(size, area), uv, Color32::WHITE);
        }
        PreviewFrame::Loading => widgets::paint_skeleton(painter, thumb, theme::RADIUS_MD),
        PreviewFrame::Missing(_) => {}
    }
    if response.hovered() {
        let outline = egui::Stroke::new(1.0, theme::selection_component());
        painter.rect_stroke(thumb, theme::RADIUS_MD, outline, egui::StrokeKind::Inside);
    }
    let name_rect = Rect::from_min_size(
        egui::pos2(rect.left(), thumb.bottom() + TILE_NAME_GAP),
        vec2(TILE_WIDTH, TILE_NAME_HEIGHT),
    );
    let font = theme::regular(theme::UI_XS);
    painter.with_clip_rect(name_rect).text(name_rect.left_center(), egui::Align2::LEFT_CENTER, name, font, theme::text_primary());
    response
}

/// The largest rect with the picture's proportions that fits in `area`, centred in it.
fn fit_inside(picture: egui::Vec2, area: Rect) -> Rect {
    if picture.x <= 0.0 || picture.y <= 0.0 {
        return area;
    }
    let scale = (area.width() / picture.x).min(area.height() / picture.y);
    Rect::from_center_size(area.center(), picture * scale)
}

/// Tiles in rows of as many as fit (two in the 240 px panel), 8 px apart.
fn tile_grid(ui: &mut Ui, add_tiles: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(TILE_GAP, TILE_GAP);
        add_tiles(ui);
    });
}

/// The row that names another page's components (`Page · 3`) and opens that page.
fn page_header(ui: &mut Ui, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), PAGE_HEADER_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Open page {label}")));
    let color = if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    let label_pos = egui::pos2(rect.left() + PAGE_HEADER_INSET, rect.center().y);
    ui.painter().text(label_pos, egui::Align2::LEFT_CENTER, label, theme::regular(theme::UI_SM), color);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    response.tooltip("Open source page")
}

/// The Assets tab's "Libraries" list: each other page with components, and its components as tiles (a click places
/// an instance in the middle of the view, a drag drops one where it lands). Pages come from the tab's cache.
pub fn library_section(app: &mut FrankApp, ui: &mut Ui, query: &str, pages: &[LibraryPage]) {
    widgets::section_header(ui, "Components on other pages", None);
    let is_match = |name: &str| query.is_empty() || name.to_lowercase().contains(query);
    let mut picked = None;
    let mut open = None;
    for page in pages {
        let page_matches = is_match(&page.name);
        let rows: Vec<(&LibraryEntry, &String)> = page
            .entries
            .iter()
            .filter_map(|entry| Some((entry, entry.asset_label.as_ref()?)))
            .filter(|(_, label)| page_matches || is_match(label))
            .collect();
        if rows.is_empty() {
            continue;
        }
        if page_header(ui, &format!("{} · {}", page.name, rows.len())).clicked() {
            open = Some(page.board);
        }
        let Some(source) = app.ws.board(page.board).map(|found| &found.doc) else { continue };
        let previews = &mut app.media.frame_previews;
        tile_grid(ui, |ui| {
            for (entry, label) in rows {
                let key = PreviewKey { board: page.board, frame: entry.main };
                let response = component_tile(ui, previews, source, key, label, PLACE_HINT);
                response.dnd_set_drag_payload(LibraryDrag { page: page.board, main: entry.main });
                if response.clicked() {
                    picked = Some((page.board, entry.main, entry.size));
                }
            }
        });
    }
    if let Some((page, main, size)) = picked {
        let view = app.canvas.rect;
        let center = app.canvas.cam.to_world(view, view.center());
        insert_from_page(app, page, main, center - size * 0.5);
    }
    if let Some(board) = open {
        super::open_design_space(app, board);
    }
}

/// What a click and a drag on a component tile do.
const PLACE_HINT: &str = "click places an instance in the view, drag drops one";

/// The space's main components in layer order, with their names.
fn mains(doc: &Document) -> Vec<(Id, String)> {
    doc.items
        .iter()
        .filter(|item| fc_core::components::is_main(item) && components::linked(item).is_none())
        .map(|item| (item.id, item.name.clone()))
        .collect()
}

/// The Assets tab's "Local components" tiles: a click places an instance in the middle of the view, a drag where
/// it is dropped.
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
    let board = app.current;
    let previews = &mut app.media.frame_previews;
    let source = &app.doc;
    tile_grid(ui, |ui| {
        for (id, name) in &mains {
            let response = component_tile(ui, previews, source, PreviewKey { board, frame: *id }, name, PLACE_HINT);
            response.dnd_set_drag_payload(ComponentDrag(*id));
            if response.clicked() {
                picked = Some(*id);
            }
        }
    });
    if let Some(main) = picked {
        let view = app.canvas.rect;
        let center = app.canvas.cam.to_world(view, view.center());
        let half = app.doc.item(main).map_or(V2::ZERO, |item| item.transform.size * 0.5);
        place_instance(app, main, center - half);
    }
}

/// A component released over the canvas this frame becomes an instance there: inside the frame it lands on, at the
/// slot of an auto layout it lands in. With Alt held, over an instance, it swaps that instance instead.
pub fn accept_drop(app: &mut FrankApp, ui: &Ui, rect: egui::Rect) {
    let ctx = ui.ctx();
    let Some(pointer) = ctx.pointer_hover_pos().filter(|pointer| rect.contains(*pointer)) else { return };
    if !ctx.input(|input| input.pointer.any_released()) {
        return;
    }
    let at = app.canvas.cam.to_world(rect, pointer);
    let is_swap = ctx.input(|input| input.modifiers.alt);
    if let Some(dragged) = egui::DragAndDrop::take_payload::<LibraryDrag>(ctx) {
        if is_swap && swap_under(app, at, SwapTarget::Page(dragged.page, dragged.main)) {
            return;
        }
        let source = app.ws.board(dragged.page).and_then(|found| found.doc.item(dragged.main));
        let size = source.map(|item| item.transform.size).unwrap_or_default();
        let home = drop_home(&app.doc, at);
        insert_from_page_in(app, dragged.page, dragged.main, at - size * 0.5, &home);
        return;
    }
    let Some(dragged) = egui::DragAndDrop::take_payload::<ComponentDrag>(ctx) else { return };
    let ComponentDrag(main) = *dragged;
    if is_swap && swap_under(app, at, SwapTarget::Local(main)) {
        return;
    }
    let half = app.doc.item(main).map_or(V2::ZERO, |item| item.transform.size * 0.5);
    let home = drop_home(&app.doc, at);
    place_instance_in(app, main, at - half, &home);
}

/// Alt-drop: swaps the instance under `at` (the one a layer inside it belongs to) to `target`. False when nothing
/// there is an instance.
pub(crate) fn swap_under(app: &mut FrankApp, at: V2, target: SwapTarget) -> bool {
    let Some(hit) = canvas::hit::hit_at(app, at) else { return false };
    let Some(instance) = component_actions::root_instance_of(&app.doc, hit) else { return false };
    component_actions::swap(app, &[instance], target);
    app.sel.set(instance);
    true
}

#[cfg(test)]
mod tests {
    use super::super::canvas_tests::Harness;
    use eframe::egui::{Key, Modifiers};
    use fc_core::components::ComponentRole;
    use fc_core::design_pages::{CreatePage, PagesCommand};
    use fc_core::design_tree::{DesignApply, DesignCommand};
    use fc_core::{Command, Id, ItemKind, v2};

    #[test]
    fn a_tile_is_the_kits_108_by_92_and_two_fill_the_panel() {
        assert_eq!((super::TILE_WIDTH, super::TILE_THUMB_HEIGHT, super::TILE_HEIGHT), (108.0, 72.0, 92.0));
        let panel_content = crate::theme::PANEL_LEFT_WIDTH - 2.0 * 8.0;
        assert_eq!(2.0 * super::TILE_WIDTH + super::TILE_GAP, panel_content);
    }

    #[test]
    fn a_picture_is_fitted_inside_the_thumbnails_padding_and_centred() {
        use eframe::egui::{Rect, pos2, vec2};
        let thumb = Rect::from_min_size(pos2(0.0, 0.0), vec2(108.0, 72.0));
        let area = thumb.shrink(super::TILE_PREVIEW_PADDING);
        let wide = super::fit_inside(vec2(128.0, 51.0), area);
        assert_eq!(wide.width(), area.width(), "a wide picture fills the width");
        assert_eq!(wide.center(), area.center());
        let tall = super::fit_inside(vec2(40.0, 80.0), area);
        assert_eq!(tall.height(), area.height(), "a tall picture fills the height");
        assert!(tall.width() < area.width());
        assert_eq!(super::fit_inside(vec2(0.0, 0.0), area), area, "no size yet: the whole area");
    }

    #[test]
    fn components_and_instances_are_violet_in_the_layers_panel_and_the_rest_default() {
        use eframe::egui::Context;
        let ctx = Context::default();
        for mode in [crate::theme::ThemeMode::Light, crate::theme::ThemeMode::Dark] {
            crate::theme::set_mode(&ctx, mode);
            let mut doc = fc_core::Document::default();
            let frame = doc.add_item(ItemKind::Frame(Default::default()), v2(0.0, 0.0), v2(10.0, 10.0));
            assert_eq!(super::layer_icon_color(doc.item(frame).unwrap()), crate::theme::icon_default());
            doc.item_mut(frame).unwrap().component = Some(ComponentRole::Main(Default::default()));
            assert_eq!(super::layer_icon_color(doc.item(frame).unwrap()), crate::theme::selection_component());
            doc.item_mut(frame).unwrap().is_hidden = true;
            assert_eq!(super::layer_icon_color(doc.item(frame).unwrap()), crate::theme::icon_disabled());
        }
        crate::theme::set_mode(&ctx, crate::theme::ThemeMode::Light);
    }

    #[test]
    fn the_assets_tab_draws_tiles_for_local_components_in_both_themes() {
        let mut harness = Harness::new("components-tiles");
        let names = apply_json(&mut harness, serde_json::json!([
            button("one", "One"), { "op": "component_create", "node": "@one" },
            button("two", "Two"), { "op": "component_create", "node": "@two", "x": 300 },
        ]));
        harness.app.design_ui.left_tab = crate::design::LeftTab::Assets;
        for mode in [crate::theme::ThemeMode::Dark, crate::theme::ThemeMode::Light] {
            crate::theme::set_mode(&harness.ctx, mode);
            for _ in 0..3 {
                harness.frame(vec![]);
            }
        }
        let key = |frame| crate::media::frame_preview::PreviewKey { board: harness.app.current, frame };
        assert_ne!(key(names["one"]), key(names["two"]));
    }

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

    /// Applies `design_apply` operations written as JSON on the open board; returns the outcome's names.
    fn apply_json(harness: &mut Harness, ops: serde_json::Value) -> std::collections::BTreeMap<String, Id> {
        let board = harness.app.current;
        let apply: DesignApply = serde_json::from_value(serde_json::json!({ "board": board, "ops": ops })).unwrap();
        harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names.into_iter().collect()
    }

    fn button(key: &str, label: &str) -> serde_json::Value {
        serde_json::json!({ "op": "insert", "node": { "type": "frame", "key": key, "layout": "horizontal",
            "padding": 8, "children": [{ "type": "text", "name": "label", "text": label }] } })
    }

    #[test]
    fn ctrl_alt_shift_v_combines_the_selected_frames_into_a_set_of_variants() {
        let mut harness = Harness::new("components-combine");
        let names = apply_json(&mut harness, serde_json::json!([button("one", "One"), button("two", "Two")]));
        harness.frame(vec![]);
        harness.app.sel.items = vec![names["one"], names["two"]];
        harness.frame(vec![]);
        let modifiers = Modifiers::COMMAND.plus(Modifiers::ALT).plus(Modifiers::SHIFT);
        harness.key(Key::V, modifiers);
        let set = harness.app.sel.single().expect("the new set is selected");
        assert!(matches!(harness.app.doc.item(set).unwrap().component, Some(ComponentRole::Set(_))));
        for key in ["one", "two"] {
            let variant = harness.app.doc.item(names[key]).unwrap();
            assert!(fc_core::components::is_main(variant));
            assert_eq!(variant.frame, Some(set));
        }
        // A single frame, an instance or a set is not combined.
        assert!(super::combinable(&harness.app.doc, &[set, names["one"]]).is_empty());
        assert!(super::combinable(&harness.app.doc, &[names["one"]]).is_empty());
    }

    #[test]
    fn the_panels_draw_for_a_main_a_set_and_an_instance_of_each() {
        let mut harness = Harness::new("components-panels");
        let names = apply_json(&mut harness, serde_json::json!([
            button("one", "One"), button("two", "Two"),
            { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set" },
            { "op": "component_properties", "node": "@one",
              "add": [{ "name": "Label", "kind": "text", "target": "label", "default": "One" }] },
            { "op": "insert", "node": { "type": "instance", "key": "use", "component": "@one", "y": 300 } },
        ]));
        for key in ["one", "set", "use"] {
            harness.app.sel.set(names[key]);
            for _ in 0..3 {
                harness.frame(vec![]);
            }
        }
        assert_eq!(harness.app.doc.items.iter().filter(|item| item.is_hidden).count(), 0);
    }

    #[test]
    fn a_component_from_another_page_is_listed_inserted_swapped_to_and_followed() {
        let mut harness = Harness::new("components-library");
        let space = harness.app.current;
        let request = PagesCommand::Create(CreatePage { board: space, name: Some("Components".into()) });
        let page = harness.app.dispatch(Command::DesignPages(request)).unwrap().boards[0];
        harness.app.open_board(page);
        harness.frame(vec![]);
        let names = apply_json(&mut harness, serde_json::json!([
            button("pill", "Active"), { "op": "component_create", "node": "@pill" },
            button("local", "Local"), { "op": "component_create", "node": "@local", "x": 300 },
        ]));
        harness.app.open_board(space);
        harness.frame(vec![]);
        let pages = super::library_pages(&harness.app);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].name, "Components");
        let labels: Vec<&str> = pages[0].entries.iter().filter_map(|entry| entry.asset_label.as_deref()).collect();
        assert_eq!(labels.len(), 2, "{labels:?}");

        super::insert_from_page(&mut harness.app, page, names["pill"], v2(0.0, 200.0));
        let instance = harness.app.sel.single().expect("the instance is selected");
        let text_of = |app: &crate::app::FrankApp, instance: Id| {
            let part = app.doc.items.iter().find(|item| item.frame == Some(instance)).expect("a part");
            let ItemKind::Text { text, .. } = &part.kind else { panic!("not a text") };
            fc_core::richtext::plain_text(text)
        };
        assert_eq!(text_of(&harness.app, instance), "Active");
        let linked = harness.app.doc.items.iter().filter(|item| fc_core::components::linked(item).is_some()).count();
        assert_eq!(linked, 1);

        // Swapping to another component of the other page reuses the page's copy mechanism.
        super::swap_to_page(&mut harness.app, instance, page, names["local"]);
        assert_eq!(text_of(&harness.app, instance), "Local");

        // Changing the main on its page reaches the instance here.
        harness.app.open_board(page);
        harness.frame(vec![]);
        let label = harness.app.doc.items.iter().find(|item| item.frame == Some(names["local"])).unwrap().id;
        let ops = serde_json::json!([{ "op": "update", "node": label, "text": "Changed" }]);
        apply_json(&mut harness, ops);
        harness.app.open_board(space);
        harness.frame(vec![]);
        assert_eq!(text_of(&harness.app, instance), "Changed");
    }
}
