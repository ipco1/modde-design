//! `design_apply`: many node edits in one command, so one undo step, all or nothing.
//!
//! The operations run in order on a copy of the board; the first one that fails stops the call with an error that
//! names it (`op 3 (insert "row"): no Phosphor icon `clok`; try clock, …`) and the board is left as it was. Nodes
//! created in the call get local names (`key`) that later operations use as `"@key"`; the outcome's `names` maps
//! each key to its id.
//!
//! Each operation does what the UI does for the same gesture (MCP parity): the layers panel's drag is `move`
//! (`design_move` is the same operation on its own), Delete is `delete`, Ctrl+D or Alt+drag is `copy`, the
//! properties panel is `update`, the tools are `insert`. The command runs through `command::apply` like any
//! other, so auto layout, text sizes and variables are settled once, after the last operation.

use super::spec::{
    Align, ColorChoice, ColorValue, Dimension, Justify, LayoutMode, NodeProps, NodeRef, NodeSpec, NodeType,
    BoolValue, NumberValue, SizeMode, TextGrowth,
};
use super::text;
use crate::components::watch as components_watch;
use crate::auto_layout::{AutoLayout, ChildLayout, Constraint, Direction, Distribution, FrameSizing, Place, Sizing};
use crate::command::{CommandError, Outcome};
use crate::kinds::frame::{self, Frame, FrameRole};
use crate::kinds::{Icon, Polygon, icon};
use crate::layers::LayerSlot;
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Rgba, Style, Transform};
use crate::typeface::{self, Typeface};
use crate::typography::TextResize;
use crate::variables::{Palette, TokenBindings, VariableKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

mod components;
mod frame_geometry;
mod import_layers;
mod text_replace;
pub use frame_geometry::{FitFrameOp, FrameSelectionOp, UngroupFrameOp};
pub use import_layers::ImportLayersOp;
pub use text_replace::{ReplaceTextOp, replaceable_text};
pub(crate) use components::{place_parts as place_component_parts, sync as sync_components};
pub(crate) use components::{prepare_links, propagate_links};
pub use components::{
    BindField, ComponentCombineOp, ComponentCreateMultipleOp, ComponentCreateOp, ComponentLinkOp,
    ComponentPropertiesOp, ComponentSpec, DetachOp, InstancePushOp, InstanceResetOp, InstanceSetOp, MainRestoreOp,
    PropertyBindOp, PropertyUpdate, SlotOp, VariantAddOp, VariantRenameOp, VariantSetOp, variant_name,
};
pub(crate) use components::repair_cycles;

/// Most operations one call takes, and most nodes one call creates, so a bad call can't stall the board.
pub const MAX_OPS: usize = 1_000;
pub const MAX_NEW_NODES: usize = 5_000;
/// Longest name a text layer gets from its words (characters).
const MAX_TEXT_NAME_CHARS: usize = 60;
/// Sizes and positions accepted (world units).
const MAX_COORDINATE: f32 = 1_000_000.0;
/// Size of a new shape or frame without one (world units).
const DEFAULT_SHAPE_SIDE: f32 = 100.0;
/// Font size of a new text without one (world units), the kit's body text.
const DEFAULT_FONT_SIZE: f32 = 14.0;
/// Weight of a new design text without one: regular.
const DEFAULT_TEXT_WEIGHT: u16 = 400;
// ponytail: new design shapes are Figma's light grey and new text and icons the kit's near-black; the agent or
// the variables give the real colours.
const SHAPE_FILL: Rgba = Rgba::rgb(0xD9, 0xD9, 0xD9);
const INK: Rgba = Rgba::rgb(0x18, 0x18, 0x1B);
const FRAME_FILL: Rgba = Rgba::rgb(255, 255, 255);

/// Design node edits (Design mode: tools, layers panel, properties panel). `design_apply` takes many, `design_move`
/// one move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DesignCommand {
    Apply(DesignApply),
    Move(DesignMove),
}

impl DesignCommand {
    pub fn board(&self) -> BoardId {
        match self {
            DesignCommand::Apply(apply) => apply.board,
            DesignCommand::Move(moved) => moved.board,
        }
    }

    pub(crate) fn ungroups_frames(&self) -> bool {
        matches!(self, Self::Apply(batch) if batch.ops.iter().any(|op| matches!(op, DesignOp::UngroupFrame(_))))
    }

    /// The existing nodes the command names (created ones come in the outcome).
    pub fn items(&self) -> Vec<Id> {
        let ops = match self {
            DesignCommand::Apply(apply) => apply.ops.as_slice(),
            DesignCommand::Move(moved) => return moved.items.clone(),
        };
        let named = |node: &NodeRef| match node {
            NodeRef::Id(id) => Some(*id),
            NodeRef::Key(_) => None,
        };
        ops.iter()
            .filter_map(|op| match op {
                DesignOp::Update(update) => named(&update.node),
                DesignOp::ReplaceText(replace) => replace.node.as_ref().and_then(named),
                DesignOp::Move(moved) => named(&moved.node),
                DesignOp::Replace(replace) => named(&replace.node),
                DesignOp::InstanceSet(set) => named(&set.node),
                DesignOp::Detach(detach) => named(&detach.node),
                DesignOp::InstanceReset(reset) => named(&reset.node),
                DesignOp::InstancePush(push) => named(&push.node),
                DesignOp::MainRestore(restore) => named(&restore.node),
                DesignOp::PropertyBind(bind) => named(&bind.node),
                DesignOp::ComponentCreate(create) => named(&create.node),
                DesignOp::FitFrame(fit) => named(&fit.node),
                DesignOp::UngroupFrame(frame) => named(&frame.node),
                DesignOp::ImportLayers(import) => import.replace.as_ref().and_then(named),
                DesignOp::VariantSet(variant) => named(&variant.node),
                DesignOp::VariantAdd(variant) => named(&variant.node),
                DesignOp::VariantRename(variant) => named(&variant.node),
                DesignOp::ComponentProperties(properties) => named(&properties.node),
                DesignOp::Slot(slot) => named(&slot.node),
                DesignOp::Insert(_)
                | DesignOp::ComponentLink(_)
                | DesignOp::Arrow(_)
                | DesignOp::Delete(_)
                | DesignOp::Copy(_)
                | DesignOp::ComponentCombine(_)
                | DesignOp::ComponentCreateMultiple(_)
                | DesignOp::Flip(_)
                | DesignOp::FrameSelection(_)
                | DesignOp::Resize(_)
                | DesignOp::Rotate(_) => None,
            })
            .collect()
    }
}

/// Builds and changes a design in one call: insert whole subtrees (a frame with auto layout and its children),
/// update, move, delete, copy and replace nodes. One undo step; if one operation fails, nothing changes and the
/// error names it. Returns the new ids and `names` (key → id). Positions are relative to the parent frame; sizes are
/// numbers, `"fill"` or `"hug"`; colours `#hex` or `"$variable"`. Then call `design_check` and `design_render`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignApply {
    pub board: BoardId,
    /// The operations, applied in order.
    pub ops: Vec<DesignOp>,
}

/// One edit of `design_apply`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DesignOp {
    Insert(InsertOp),
    Arrow(super::arrow::ArrowOp),
    Update(UpdateOp),
    /// Replaces literal copy in unlocked plain-text layers.
    ReplaceText(ReplaceTextOp),
    Move(MoveOp),
    Delete(DeleteOp),
    Copy(CopyOp),
    Replace(ReplaceOp),
    /// Makes a frame a main component.
    ComponentCreate(ComponentCreateOp),
    /// Makes a component of each of several frames.
    ComponentCreateMultiple(ComponentCreateMultipleOp),
    /// Puts main components into a component set (variants).
    ComponentCombine(ComponentCombineOp),
    /// Sets a main's variant values.
    VariantSet(VariantSetOp),
    /// Adds a variant to a set by copying one.
    VariantAdd(VariantAddOp),
    /// Renames a variant property or its values across a set.
    VariantRename(VariantRenameOp),
    /// Adds, renames, changes the default of or deletes component properties on an existing main or set.
    ComponentProperties(ComponentPropertiesOp),
    /// Makes a component of another page of the space usable here, under a key.
    ComponentLink(ComponentLinkOp),
    /// Changes an instance: swap, variant, property values, overrides.
    InstanceSet(InstanceSetOp),
    /// Turns an instance into plain frames.
    Detach(DetachOp),
    /// Clears what an instance, a part or a nested instance changed (all, or some groups).
    #[serde(alias = "reset_overrides")]
    InstanceReset(InstanceResetOp),
    /// Writes an instance's changes into its main and clears them on the instance.
    InstancePush(InstancePushOp),
    /// Rebuilds a deleted main from one of its instances.
    MainRestore(MainRestoreOp),
    /// Binds a layer of a main to a component property, or unbinds it.
    PropertyBind(PropertyBindOp),
    /// Marks a frame of a main component as a slot, or replaces what an instance's slot holds.
    Slot(SlotOp),
    /// Mirrors nodes across the centre of their joint box (Shift+H, Shift+V).
    Flip(super::flip::FlipOp),
    /// Maps nodes from one world box to another (a multi-selection's resize handles).
    Resize(super::transform::ResizeOp),
    /// Turns nodes around a point (a multi-selection's rotate handle).
    Rotate(super::transform::RotateOp),
    FrameSelection(FrameSelectionOp),
    FitFrame(FitFrameOp),
    UngroupFrame(UngroupFrameOp),
    /// Imports a web page, an SVG file or a tree of layers as layers (I7.4, C12.1, I7.3).
    ImportLayers(ImportLayersOp),
}

/// Adds a node and its children inside `parent` (a frame or group; leave out for the board itself).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InsertOp {
    #[serde(default)]
    pub parent: Option<NodeRef>,
    /// Place among the parent's children, 0 = first (bottom layer, first in auto layout). Default: last.
    #[serde(default)]
    pub index: Option<usize>,
    pub node: NodeSpec,
}

/// Changes the properties given; the others stay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateOp {
    pub node: NodeRef,
    #[serde(flatten)]
    pub props: NodeProps,
}

/// Puts a node (with what is inside it) into another parent, or at another place among its siblings. It keeps its
/// place on the board unless the new parent lays it out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MoveOp {
    pub node: NodeRef,
    /// The new parent; `null` for the board itself. Leave out to stay in the same parent.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub parent: Option<Option<NodeRef>>,
    #[serde(default)]
    pub index: Option<usize>,
    /// Right in front of or behind a sibling, in that sibling's parent: `{"in_front_of": 12}`. Wins over
    /// `parent` and `index`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<LayerSlot>,
}

/// Deletes a node and everything inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DeleteOp {
    pub node: NodeRef,
}

/// Copies a node with what is inside it, then applies the properties given to the copy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CopyOp {
    pub node: NodeRef,
    /// Where the copy goes; `null` for the board. Default: the original's parent, right after it.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub parent: Option<Option<NodeRef>>,
    #[serde(default)]
    pub index: Option<usize>,
    /// A local name for the copy.
    #[serde(default)]
    pub key: Option<String>,
    #[serde(flatten)]
    pub props: NodeProps,
    /// Properties of the copy's descendants by key path (`{"label": {"text": "Save"}}`). On a copy of an instance
    /// they are kept as its overrides.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, crate::components::Override>,
}

/// Replaces a node with a new one in the same place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReplaceOp {
    pub node: NodeRef,
    pub with: NodeSpec,
}

/// Re-parents or reorders nodes (Design: drag in the layers panel, drop on a frame, drag out of one). They keep
/// their place on screen and their order among themselves. Same as a `design_apply` `move` per item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignMove {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// A frame or group; `null` for the board itself.
    #[serde(default)]
    pub parent: Option<Id>,
    /// Place among the parent's children, 0 = first (back). Default: last (front).
    #[serde(default)]
    pub index: Option<usize>,
    /// Right in front of or behind a sibling, in that sibling's parent. Wins over `parent` and `index`.
    #[serde(default)]
    pub slot: Option<LayerSlot>,
}

pub(crate) fn apply(
    doc: &mut Document,
    cmd: &DesignCommand,
    palette: &Palette,
) -> std::result::Result<Outcome, CommandError> {
    apply_with_fits(doc, cmd, palette, &mut FittedFrames::new(), None)
}

/// Frame boxes established by fitting, not by moving or resizing the contents.
pub(crate) type FittedFrames = HashMap<Id, (V2, V2)>;

pub(crate) fn apply_with_fits(
    doc: &mut Document,
    cmd: &DesignCommand,
    palette: &Palette,
    fitted_frames: &mut FittedFrames,
    draft_frames: Option<&HashSet<Id>>,
) -> std::result::Result<Outcome, CommandError> {
    let moves: Vec<DesignOp>;
    let ops: &[DesignOp] = match cmd {
        DesignCommand::Apply(apply) => &apply.ops,
        DesignCommand::Move(moved) => {
            moves = move_ops(moved);
            &moves
        }
    };
    if ops.len() > MAX_OPS {
        return Err(CommandError(format!("one call takes at most {MAX_OPS} operations")));
    }
    let mut scratch = doc.clone();
    let mut run = Run {
        doc: &mut scratch,
        palette,
        keys: BTreeMap::new(),
        created: Vec::new(),
        scope: Vec::new(),
        fitted_frames: FittedFrames::new(),
        draft_frames,
        has_components: doc.items.iter().any(|item| item.component.is_some()),
        forced: components_watch::Dirty::default(),
    };
    for (index, op) in ops.iter().enumerate() {
        if let Err(error) = run.op(op) {
            return Err(CommandError(format!("op {index} ({}): {error}", describe(op))));
        }
    }
    let names = std::mem::take(&mut run.keys);
    let created = std::mem::take(&mut run.created);
    *fitted_frames = std::mem::take(&mut run.fitted_frames);
    *doc = scratch;
    Ok(Outcome { items: created, names, ..Default::default() })
}

/// The `move` operations of a `design_move`, so the items keep their order among themselves: each one after the
/// first goes in front of the one before it, or at the next index.
fn move_ops(moved: &DesignMove) -> Vec<DesignOp> {
    let parent = Some(moved.parent.map(NodeRef::Id));
    let mut ops = Vec::with_capacity(moved.items.len());
    for (offset, item) in moved.items.iter().enumerate() {
        let previous = offset.checked_sub(1).map(|before| moved.items[before]);
        let slot = match (moved.slot, previous) {
            (Some(LayerSlot::InFrontOf(_)), Some(previous)) => Some(LayerSlot::InFrontOf(previous)),
            (slot, _) => slot,
        };
        let index = moved.index.map(|index| index + offset);
        ops.push(DesignOp::Move(MoveOp { node: NodeRef::Id(*item), parent: parent.clone(), index, slot }));
    }
    ops
}

/// `insert "row"`, `update 12`, for error messages.
fn describe(op: &DesignOp) -> String {
    let node = |node: &NodeRef| match node {
        NodeRef::Id(id) => id.to_string(),
        NodeRef::Key(key) => key.clone(),
    };
    match op {
        DesignOp::Arrow(_) => "draw arrow".into(),
        DesignOp::Insert(insert) => {
            let label = insert.node.key.clone().or(insert.node.props.name.clone()).unwrap_or_default();
            format!("insert {:?} {label:?}", insert.node.node_type).to_lowercase()
        }
        DesignOp::Update(update) => format!("update {}", node(&update.node)),
        DesignOp::ReplaceText(_) => "replace_text".into(),
        DesignOp::Move(moved) => format!("move {}", node(&moved.node)),
        DesignOp::Delete(delete) => format!("delete {}", node(&delete.node)),
        DesignOp::Copy(copy) => format!("copy {}", node(&copy.node)),
        DesignOp::Replace(replace) => format!("replace {}", node(&replace.node)),
        DesignOp::ComponentCreate(create) => format!("component_create {}", node(&create.node)),
        DesignOp::ComponentCombine(combine) => format!("component_combine {}", combine.nodes.len()),
        DesignOp::VariantSet(variant) => format!("variant_set {}", node(&variant.node)),
        DesignOp::VariantAdd(variant) => format!("variant_add {}", node(&variant.node)),
        DesignOp::VariantRename(variant) => format!("variant_rename {}", node(&variant.node)),
        DesignOp::ComponentProperties(properties) => format!("component_properties {}", node(&properties.node)),
        DesignOp::ComponentLink(link) => format!("component_link {}", link.node),
        DesignOp::InstanceSet(set) => format!("instance_set {}", node(&set.node)),
        DesignOp::Detach(detach) => format!("detach {}", node(&detach.node)),
        DesignOp::InstanceReset(reset) => format!("instance_reset {}", node(&reset.node)),
        DesignOp::InstancePush(push) => format!("instance_push {}", node(&push.node)),
        DesignOp::MainRestore(restore) => format!("main_restore {}", node(&restore.node)),
        DesignOp::PropertyBind(bind) => format!("property_bind {}", node(&bind.node)),
        DesignOp::ComponentCreateMultiple(create) => format!("component_create_multiple {}", create.nodes.len()),
        DesignOp::Slot(slot) => format!("slot {}", node(&slot.node)),
        DesignOp::Flip(flip) => format!("flip {} nodes", flip.nodes.len()),
        DesignOp::Resize(resize) => format!("resize {} nodes", resize.nodes.len()),
        DesignOp::Rotate(rotate) => format!("rotate {} nodes", rotate.nodes.len()),
        DesignOp::FrameSelection(selection) => format!("frame {} nodes", selection.nodes.len()),
        DesignOp::FitFrame(fit) => format!("fit frame {}", node(&fit.node)),
        DesignOp::UngroupFrame(frame) => format!("ungroup frame {}", node(&frame.node)),
        DesignOp::ImportLayers(_) => "import_layers".into(),
    }
}

/// Where a moved node goes among its new siblings.
#[derive(Clone, Copy, Debug)]
enum Anchor {
    /// At this index of the parent's children (`None`: last).
    Index(Option<usize>),
    /// Next to a sibling.
    Next(LayerSlot),
}

/// Where a node sits: on the board, in a frame or in a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    Board,
    Frame(Id),
    Group(Id),
}

type Result<T> = std::result::Result<T, String>;

struct Run<'a> {
    doc: &'a mut Document,
    palette: &'a Palette,
    keys: BTreeMap<String, Id>,
    created: Vec<Id>,
    /// Keys of the components being inserted, outermost first (see `register`).
    scope: Vec<String>,
    fitted_frames: FittedFrames,
    draft_frames: Option<&'a HashSet<Id>>,
    /// Whether the board has a component (or one was made in this call); a board without one needs no override
    /// recording and no sync.
    has_components: bool,
    /// Mains and instances an operation changed that the generic note of touched nodes can't see.
    forced: components_watch::Dirty,
}

impl Run<'_> {
    /// One operation: the nodes it names are noted, it runs, then the overrides its edits made are recorded, what
    /// it may not do to an instance is refused, and the instances of the mains it changed are rebuilt.
    fn op(&mut self, op: &DesignOp) -> Result<()> {
        let touched = self.touched_by(op);
        let watch = if self.has_components {
            components_watch::Watch::start(self.doc, &touched, false)
        } else {
            None
        };
        let created_from = self.created.len();
        self.run_op(op)?;
        let forced = std::mem::take(&mut self.forced);
        if let Some(watch) = watch {
            let created = self.created[created_from..].to_vec();
            let mut dirty = watch.finish(self.doc, &created).map_err(|error| error.0)?;
            dirty.mains.extend(forced.mains);
            dirty.instances.extend(forced.instances);
            self.sync_dirty(dirty);
        } else if !forced.is_empty() {
            self.sync_dirty(forced);
        }
        crate::variables::resolve(self.doc, self.palette);
        Ok(())
    }

    fn sync_dirty(&mut self, dirty: components_watch::Dirty) {
        if dirty.is_empty() {
            return;
        }
        let rebuilt = components::sync(self.doc, &dirty);
        if !rebuilt.is_empty() {
            components::clear_stray_parts(self.doc);
        }
    }

    /// The existing nodes an operation names or changes, for the note of what it touched.
    fn touched_by(&self, op: &DesignOp) -> Vec<Id> {
        let one = |node: &NodeRef| self.resolve(node).ok().into_iter().collect::<Vec<Id>>();
        let many = |nodes: &[NodeRef]| nodes.iter().filter_map(|node| self.resolve(node).ok()).collect::<Vec<Id>>();
        match op {
            DesignOp::Update(update) => one(&update.node),
            DesignOp::ReplaceText(replace) => match &replace.node {
                Some(node) => one(node),
                None => self
                    .doc
                    .items
                    .iter()
                    .filter(|item| matches!(item.kind, ItemKind::Text { .. }))
                    .map(|item| item.id)
                    .collect(),
            },
            DesignOp::Move(moved) => one(&moved.node),
            DesignOp::Delete(delete) => one(&delete.node),
            DesignOp::Copy(copy) => one(&copy.node),
            DesignOp::Replace(replace) => one(&replace.node),
            DesignOp::ComponentCreate(create) => one(&create.node),
            DesignOp::ComponentCreateMultiple(create) => many(&create.nodes),
            DesignOp::ComponentCombine(combine) => many(&combine.nodes),
            DesignOp::VariantSet(variant) => one(&variant.node),
            DesignOp::VariantAdd(variant) => one(&variant.node),
            DesignOp::VariantRename(variant) => one(&variant.node),
            DesignOp::ComponentProperties(properties) => one(&properties.node),
            DesignOp::PropertyBind(bind) => one(&bind.node),
            DesignOp::Slot(slot) => one(&slot.node),
            DesignOp::Flip(flip) => many(&flip.nodes),
            DesignOp::Resize(resize) => many(&resize.nodes),
            DesignOp::Rotate(rotate) => many(&rotate.nodes),
            DesignOp::FrameSelection(selection) => many(&selection.nodes),
            DesignOp::FitFrame(fit) => one(&fit.node),
            DesignOp::UngroupFrame(frame) => one(&frame.node),
            DesignOp::ImportLayers(import) => import.replace.as_ref().map(one).unwrap_or_default(),
            DesignOp::Insert(_)
            | DesignOp::Arrow(_)
            | DesignOp::ComponentLink(_)
            | DesignOp::InstanceSet(_)
            | DesignOp::Detach(_)
            | DesignOp::InstanceReset(_)
            | DesignOp::InstancePush(_)
            | DesignOp::MainRestore(_) => Vec::new(),
        }
    }

    fn run_op(&mut self, op: &DesignOp) -> Result<()> {
        match op {
            DesignOp::Arrow(arrow) => {
                if self.created.len() >= MAX_NEW_NODES {
                    return Err(format!("a batch may create at most {MAX_NEW_NODES} nodes"));
                }
                let id = super::arrow::insert(self.doc, arrow)?;
                self.created.push(id);
                if let Some(key) = &arrow.key {
                    self.register(key, id)?;
                }
            }
            DesignOp::Insert(insert) => {
                let holder = self.holder_from(insert.parent.as_ref())?;
                self.insert(holder, insert.index, &insert.node)?;
            }
            DesignOp::Update(update) => {
                let id = self.resolve(&update.node)?;
                self.check_slot_props(id, &update.props)?;
                self.refuse_part_props(id, &update.props)?;
                self.set_props(id, &update.props, false)?;
            }
            DesignOp::ReplaceText(replace) => self.replace_text(replace)?,
            DesignOp::Move(moved) => {
                let id = self.resolve(&moved.node)?;
                self.refuse_inside_instance(id, "move")?;
                if let Some(slot) = moved.slot {
                    let (LayerSlot::InFrontOf(sibling) | LayerSlot::Behind(sibling)) = slot;
                    let sibling = self.resolve(&NodeRef::Id(sibling))?;
                    if sibling == id {
                        return Err("a node can't move next to itself".into());
                    }
                    let holder = self.holder_of(sibling);
                    self.refuse_set_change(id, holder)?;
                    return self.move_node(id, holder, Anchor::Next(slot)).map(|()| {
                        crate::variables::resolve(self.doc, self.palette);
                    });
                }
                let holder = match &moved.parent {
                    Some(parent) => self.holder_from(parent.as_ref())?,
                    None => self.holder_of(id),
                };
                self.refuse_set_change(id, holder)?;
                self.move_node(id, holder, Anchor::Index(moved.index))?;
            }
            DesignOp::Delete(delete) => {
                let id = self.resolve(&delete.node)?;
                if self.is_inside_instance(id) {
                    // A node of an instance can't be removed: deleting hides it, and the part overrides `visible`.
                    if let Some(item) = self.doc.item_mut(id) {
                        item.is_hidden = true;
                    }
                } else {
                    self.delete(id);
                }
            }
            DesignOp::Copy(copy) => self.copy_op(copy)?,
            DesignOp::Replace(replace) => {
                let id = self.resolve(&replace.node)?;
                self.refuse_inside_instance(id, "replace")?;
                let holder = self.holder_of(id);
                let index = self.index_in_holder(id);
                self.delete(id);
                self.insert(holder, index, &replace.with)?;
            }
            DesignOp::ComponentCreate(create) => self.component_create(create)?,
            DesignOp::ComponentCombine(combine) => {
                self.component_combine(combine)?;
            }
            DesignOp::VariantSet(variant) => self.variant_set(variant)?,
            DesignOp::VariantAdd(variant) => {
                self.variant_add(variant)?;
            }
            DesignOp::VariantRename(variant) => self.variant_rename(variant)?,
            DesignOp::ComponentProperties(properties) => self.component_properties(properties)?,
            DesignOp::ComponentLink(link) => self.component_link(link)?,
            DesignOp::InstanceSet(set) => self.instance_set(set)?,
            DesignOp::Detach(detach) => self.detach(detach)?,
            DesignOp::InstanceReset(reset) => self.instance_reset(reset)?,
            DesignOp::InstancePush(push) => self.instance_push(push)?,
            DesignOp::MainRestore(restore) => self.main_restore(restore)?,
            DesignOp::PropertyBind(bind) => self.property_bind(bind)?,
            DesignOp::ComponentCreateMultiple(create) => self.component_create_multiple(create)?,
            DesignOp::Slot(slot) => self.slot_op(slot)?,
            DesignOp::Flip(flip) => {
                let ids = flip.nodes.iter().map(|node| self.resolve(node)).collect::<Result<Vec<Id>>>()?;
                super::flip::flip(self.doc, &ids, flip.axis);
            }
            DesignOp::Resize(resize) => {
                let ids = resize.nodes.iter().map(|node| self.resolve(node)).collect::<Result<Vec<Id>>>()?;
                super::transform::resize(self.doc, &ids, resize.from, resize.to)?;
            }
            DesignOp::Rotate(rotate) => {
                let ids = rotate.nodes.iter().map(|node| self.resolve(node)).collect::<Result<Vec<Id>>>()?;
                super::transform::rotate(self.doc, &ids, rotate.center, rotate.angle)?;
            }
            DesignOp::FrameSelection(selection) => self.frame_selection(selection)?,
            DesignOp::FitFrame(fit) => self.fit_frame(fit)?,
            DesignOp::UngroupFrame(frame) => self.ungroup_frame(frame)?,
            DesignOp::ImportLayers(import) => self.import_layers(import)?,
        }
        Ok(())
    }

    // ------------------------------------------------------------- references

    fn resolve(&self, node: &NodeRef) -> Result<Id> {
        let id = match node {
            NodeRef::Id(id) => *id,
            NodeRef::Key(key) => {
                // Not a key of this call: a path of layer names (`Sidebar/Nav/Customers`, `design_tree::find`).
                let Some(name) = key.strip_prefix('@') else { return super::find::resolve_path(self.doc, key) };
                match self.keys.get(name) {
                    Some(id) => *id,
                    None => return Err(format!("no node `@{name}` made earlier in this call")),
                }
            }
        };
        match self.doc.item(id) {
            Some(item) if item.parent.is_some() => Err(format!("item {id} is stacked in a wall, not a design node")),
            Some(_) => Ok(id),
            None => Err(format!("node {id} does not exist on this board")),
        }
    }

    fn register(&mut self, key: &str, id: Id) -> Result<()> {
        let key = key.trim().trim_start_matches('@');
        if key.is_empty() {
            return Err("a key can't be empty".into());
        }
        // Keys inside a component being inserted are the component's own (every variant has its `label`), so
        // they are named through it: `@button/label`.
        let scoped;
        let key = if self.scope.is_empty() {
            key
        } else {
            scoped = format!("{}/{key}", self.scope.join("/"));
            scoped.as_str()
        };
        if self.keys.insert(key.to_owned(), id).is_some() {
            return Err(format!("key `{key}` is used twice in this call"));
        }
        Ok(())
    }

    fn holder_from(&self, parent: Option<&NodeRef>) -> Result<Holder> {
        let Some(parent) = parent else { return Ok(Holder::Board) };
        let id = self.resolve(parent)?;
        self.can_hold(id)?;
        let item = self.doc.item(id).expect("resolved");
        match item.kind {
            ItemKind::Frame(ref frame) if frame.role != FrameRole::Slice => Ok(Holder::Frame(id)),
            ItemKind::Group(_) => Ok(Holder::Group(id)),
            ref other => Err(format!("node {id} is a {}; only frames and groups hold nodes", other.label().to_lowercase())),
        }
    }

    fn holder_of(&self, id: Id) -> Holder {
        let Some(item) = self.doc.item(id) else { return Holder::Board };
        match (item.group, item.frame) {
            (Some(group), _) => Holder::Group(group),
            (None, Some(frame)) => Holder::Frame(frame),
            (None, None) => Holder::Board,
        }
    }

    /// The frame a holder's nodes are inside.
    fn frame_of_holder(&self, holder: Holder) -> Option<Id> {
        match holder {
            Holder::Board => None,
            Holder::Frame(frame) => Some(frame),
            Holder::Group(group) => self.doc.item(group).and_then(|item| item.frame),
        }
    }

    /// The top-left corner positions are relative to: the holder's frame, or the board's origin.
    fn origin(&self, holder: Holder) -> V2 {
        self.frame_of_holder(holder)
            .and_then(|frame| self.doc.item(frame))
            .map_or(V2::ZERO, |frame| frame.transform.pos - frame.transform.size * 0.5)
    }

    /// The holder's direct children, in stacking order.
    fn children(&self, holder: Holder) -> Vec<Id> {
        self.doc
            .items
            .iter()
            .filter(|item| item.parent.is_none() && holds(holder, item))
            .map(|item| item.id)
            .collect()
    }

    fn index_in_holder(&self, id: Id) -> Option<usize> {
        self.children(self.holder_of(id)).iter().position(|child| *child == id)
    }

    /// Whether `item` is `ancestor` or inside it (through groups and frames).
    fn is_under(&self, item: Id, ancestor: Id) -> bool {
        let mut current = Some(item);
        for _ in 0..frame::MAX_DEPTH {
            let Some(id) = current else { return false };
            if id == ancestor {
                return true;
            }
            current = self.doc.item(id).and_then(|item| item.group.or(item.frame));
        }
        false
    }

    /// The node and everything inside it, in stacking order.
    fn subtree(&self, id: Id) -> Vec<Id> {
        self.doc.items.iter().filter(|item| self.is_under(item.id, id)).map(|item| item.id).collect()
    }

    /// Where in `Document::items` a node put at `index` of `holder` goes.
    fn slot(&self, holder: Holder, index: Option<usize>) -> usize {
        let siblings = self.children(holder);
        let position = |id: Id| self.doc.items.iter().position(|item| item.id == id);
        if let Some(sibling) = index.and_then(|index| siblings.get(index)) {
            return position(*sibling).unwrap_or(self.doc.items.len());
        }
        let root = match holder {
            Holder::Board => return self.doc.items.len(),
            Holder::Frame(id) | Holder::Group(id) => id,
        };
        let last = self.doc.items.iter().rposition(|item| self.is_under(item.id, root));
        last.map_or(self.doc.items.len(), |last| last + 1)
    }

    // ------------------------------------------------------------- operations

    fn insert(&mut self, holder: Holder, index: Option<usize>, spec: &NodeSpec) -> Result<Id> {
        if self.created.len() >= MAX_NEW_NODES {
            return Err(format!("one call creates at most {MAX_NEW_NODES} nodes"));
        }
        let kind = kind_for(spec)?;
        if spec.node_type == NodeType::Slice && holder != Holder::Board {
            return Err("slices must be on the page, not inside a layer".into());
        }
        let can_hold =
            matches!(spec.node_type, NodeType::Frame | NodeType::Section | NodeType::Group | NodeType::Component | NodeType::ComponentSet);
        if !spec.children.is_empty() && !can_hold {
            return Err(format!("a {:?} node can't have children", spec.node_type).to_lowercase());
        }
        if spec.node_type == NodeType::Group && spec.children.is_empty() {
            return Err("a group needs at least one child".into());
        }
        if spec.node_type == NodeType::Instance && !spec.children.is_empty() {
            return Err("an instance has no children of its own; they come from its main component".into());
        }
        if matches!(spec.node_type, NodeType::Component | NodeType::ComponentSet)
            && holder != Holder::Board
            && self.frame_of_holder(holder).is_some_and(|frame| self.is_in_slot_content(frame))
        {
            return Err("a component can't go inside an instance's slot; put an instance of it there".into());
        }
        let id = self.doc.alloc_id();
        let size = default_size(spec);
        let name = match (spec.node_type, &spec.props.text, &spec.props.rich_text) {
            (NodeType::Text, Some(words), _) if !words.trim().is_empty() => text_layer_name(words),
            (NodeType::Text, None, Some(markup)) if !crate::richtext::plain_text(markup).trim().is_empty() => {
                text_layer_name(&crate::richtext::plain_text(markup))
            }
            _ => default_name(self.doc, &kind),
        };
        let mut item = Item::new(id, name, kind, Transform::new(size * 0.5, size));
        item.style = design_style(spec.node_type, &item.style);
        item.key = spec.key.as_ref().map(|key| key.trim().trim_start_matches('@').to_owned());
        if spec.node_type == NodeType::Text {
            item.typeface = Some(Typeface { weight: DEFAULT_TEXT_WEIGHT, ..Typeface::default() });
        }
        match holder {
            Holder::Board => {}
            Holder::Frame(frame) => item.frame = Some(frame),
            Holder::Group(group) => {
                item.group = Some(group);
                item.frame = self.frame_of_holder(holder);
            }
        }
        let origin = self.origin(holder);
        item.transform.pos = origin + size * 0.5;
        if holder == Holder::Board && spec.props.x.is_none() && spec.props.y.is_none() {
            item.transform.pos = frame::free_position(self.doc, size);
        }
        let slot = self.slot(holder, index);
        self.doc.items.insert(slot, item);
        self.created.push(id);
        if let Some(key) = &spec.key {
            self.register(key, id)?;
        }
        if spec.node_type == NodeType::Instance {
            self.make_instance(id, spec)?;
        }
        let root_note =
            (spec.node_type == NodeType::Instance).then(|| components_watch::snap(self.doc, &[id]));
        self.set_props(id, &spec.props, true)?;
        if let Some(note) = root_note {
            components_watch::record(self.doc, &note)?;
            self.finish_instance(id, spec)?;
        }
        if spec.node_type == NodeType::ComponentSet {
            self.make_set(id, &[])?;
        }
        let inner = match spec.node_type {
            NodeType::Group => Holder::Group(id),
            _ => Holder::Frame(id),
        };
        let opens_scope = spec.node_type == NodeType::Component;
        if opens_scope {
            self.scope.push(spec.key.clone().unwrap_or_else(|| id.to_string()));
        }
        for child in &spec.children {
            self.insert(inner, None, child)?;
        }
        if opens_scope {
            self.scope.pop();
        }
        if spec.node_type == NodeType::Group {
            crate::kinds::group::refit(self.doc);
        }
        self.finish_component_node(id, spec)?;
        Ok(id)
    }

    /// A new `component` becomes a main and a new `component_set` checks its variants, once their children exist.
    fn finish_component_node(&mut self, id: Id, spec: &NodeSpec) -> Result<()> {
        match spec.node_type {
            NodeType::Component => {
                self.make_main(id, &spec.component.variant, &spec.component.property_definitions)?;
                if let Some(text) = &spec.component.description {
                    self.store_description(id, text)?;
                }
            }
            NodeType::ComponentSet => {
                let tree = crate::components::Tree::of(self.doc);
                let variants = tree.children_of(id).to_vec();
                if variants.iter().any(|variant| !self.doc.item(*variant).is_some_and(crate::components::is_main)) {
                    return Err("a component_set holds only `component` children".into());
                }
                let definitions = self.make_set(id, &spec.component.property_definitions)?;
                components::check_definitions(self.doc, &tree, &variants, &definitions)?;
                if let Some(text) = &spec.component.description {
                    self.store_description(id, text)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Refuses structural edits of a node inside an instance: its structure is its main's.
    /// A variant stays in its component set (it can be reordered there), and only a main component can join a set,
    /// as Figma's. Dragging a variant out of its set used to leave an empty set and loose variants.
    fn refuse_set_change(&self, id: Id, holder: Holder) -> Result<()> {
        let set = self.doc.item(id).and_then(|item| item.frame).filter(|frame| self.is_set(*frame));
        if let Some(set) = set
            && holder != Holder::Frame(set)
        {
            return Err(format!("node {id} is a variant of set {set}: it stays in the set (reorder it there)"));
        }
        let is_main = self.doc.item(id).is_some_and(crate::components::is_main);
        if let Holder::Frame(target) = holder
            && self.is_set(target)
            && !is_main
        {
            return Err(format!("node {id} can't go into component set {target}: only main components are variants"));
        }
        Ok(())
    }

    fn refuse_inside_instance(&self, id: Id, what: &str) -> Result<()> {
        if self.is_inside_instance(id) {
            return Err(format!(
                "can't {what} node {id}: it is inside an instance; {} (delete hides it, and what an instance's \
                 slot holds can be changed)",
                components_watch::LOCKED_STRUCTURE
            ));
        }
        Ok(())
    }

    /// `copy`: a copy of a main is an instance of it (a variant copied inside its set is a new variant); anything
    /// else is a copy of the nodes. A part copied out of an instance is a plain node.
    fn copy_op(&mut self, copy: &CopyOp) -> Result<()> {
        use crate::components::ComponentRole;
        let id = self.resolve(&copy.node)?;
        let (holder, index) = match &copy.parent {
            Some(parent) => (self.holder_from(parent.as_ref())?, copy.index),
            None => (self.holder_of(id), copy.index.or_else(|| self.index_in_holder(id).map(|index| index + 1))),
        };
        let role = self.doc.item(id).and_then(crate::components::role).cloned();
        if let Some(ComponentRole::Main(_) | ComponentRole::Set(_)) = role {
            let source_set = self.doc.item(id).and_then(|item| item.frame);
            let stays_in_set = matches!(role, Some(ComponentRole::Main(_)))
                && copy.parent.is_none()
                && source_set.is_some_and(|set| self.is_set_item(set));
            if stays_in_set {
                let add = VariantAddOp {
                    node: NodeRef::Id(id),
                    variant: BTreeMap::new(),
                    key: copy.key.clone(),
                    property: None,
                    beside: None,
                };
                let added = self.variant_add(&add)?;
                if copy.props != NodeProps::default() {
                    self.set_props(added, &copy.props, false)?;
                }
                return Ok(());
            }
            let spec = NodeSpec {
                node_type: NodeType::Instance,
                key: copy.key.clone(),
                props: copy.props.clone(),
                children: Vec::new(),
                component: ComponentSpec {
                    component: Some(NodeRef::Id(id)),
                    overrides: copy.overrides.clone(),
                    ..ComponentSpec::default()
                },
            };
            self.insert(holder, index, &spec)?;
            return Ok(());
        }
        if let Holder::Frame(frame) | Holder::Group(frame) = holder
            && self.is_inside_instance(frame)
            && !self.is_in_slot_content(frame)
        {
            return Err(format!(
                "can't copy into node {frame}: it is inside an instance; {}",
                components_watch::LOCKED_STRUCTURE
            ));
        }
        let copied = self.copy(id, holder, index)?;
        self.make_copy_plain(copied);
        self.set_props(copied, &copy.props, false)?;
        if let Some(key) = &copy.key {
            self.register(key, copied)?;
        }
        self.copy_overrides(copied, &copy.overrides)
    }

    fn is_set_item(&self, id: Id) -> bool {
        matches!(self.doc.item(id).and_then(crate::components::role), Some(crate::components::ComponentRole::Set(_)))
    }

    /// A copy taken out of an instance stands on its own: its parts are plain nodes, a nested instance stays an
    /// instance of its own main.
    fn make_copy_plain(&mut self, copied: Id) {
        use crate::components::{ComponentRole, Tree};
        let tree = Tree::of(self.doc);
        let inside: HashSet<Id> = tree.descendants(copied).into_iter().collect();
        let copied_item = self.doc.item(copied);
        let was_a_part = matches!(copied_item.and_then(|item| item.component.as_ref()), Some(ComponentRole::Part(_)));
        let was_nested =
            copied_item.and_then(crate::components::instance).is_some_and(|nested| nested.source.is_some());
        if !was_a_part && !was_nested {
            return;
        }
        for item in self.doc.items.iter_mut().filter(|item| item.id == copied || inside.contains(&item.id)) {
            if matches!(item.component, Some(ComponentRole::Part(_))) && (item.id == copied || was_a_part) {
                crate::components::make_plain(item);
            } else if let Some(ComponentRole::Instance(nested)) = &mut item.component
                && item.id == copied
            {
                nested.source = None;
                nested.overridden.clear();
            }
        }
        components::clear_stray_parts(self.doc);
    }

    /// A `copy`'s edits to the copy's descendants by path: kept as overrides on a copied instance, set on the nodes
    /// of any other copy.
    fn copy_overrides(&mut self, copied: Id, overrides: &BTreeMap<String, crate::components::Override>) -> Result<()> {
        if overrides.is_empty() {
            return Ok(());
        }
        if self.doc.item(copied).and_then(crate::components::instance).is_some() {
            return self.apply_overrides(copied, overrides);
        }
        let tree = crate::components::Tree::of(self.doc);
        for (path, edit) in overrides {
            let Some(target) = tree.find(self.doc, copied, path) else {
                return Err(format!("the copy has no node `{path}`"));
            };
            self.set_props(target, &edit.props, false)?;
        }
        Ok(())
    }

    fn move_node(&mut self, id: Id, holder: Holder, anchor: Anchor) -> Result<()> {
        if holder != Holder::Board
            && self.doc.item(id).is_some_and(|item| matches!(&item.kind, ItemKind::Frame(frame) if frame.role == FrameRole::Slice))
        {
            return Err("slices must be on the page, not inside a layer".into());
        }
        if let Holder::Frame(target) | Holder::Group(target) = holder
            && self.is_under(target, id)
        {
            return Err(format!("can't put node {id} inside itself or a node inside it"));
        }
        let moved_ids: HashSet<Id> = self.subtree(id).into_iter().collect();
        let previous_frame = self.doc.item(id).and_then(|item| item.frame);
        let mut moved: Vec<Item> = Vec::new();
        let mut kept: Vec<Item> = Vec::new();
        for item in self.doc.items.drain(..) {
            if moved_ids.contains(&item.id) { moved.push(item) } else { kept.push(item) }
        }
        self.doc.items = kept;
        let new_frame = self.frame_of_holder(holder);
        let is_group = moved.iter().any(|item| item.id == id && matches!(item.kind, ItemKind::Group(_)));
        for item in moved.iter_mut() {
            if item.id == id {
                item.group = match holder {
                    Holder::Group(group) => Some(group),
                    Holder::Board | Holder::Frame(_) => None,
                };
                item.frame = new_frame;
            } else if is_group && item.group.is_some() && item.frame == previous_frame {
                // Members travel with the group, except content of a frame nested in it.
                item.frame = new_frame;
            }
        }
        let slot = match anchor {
            Anchor::Index(index) => self.slot(holder, index),
            Anchor::Next(LayerSlot::Behind(sibling)) => self.position(sibling),
            Anchor::Next(LayerSlot::InFrontOf(sibling)) => {
                let last = self.doc.items.iter().rposition(|item| self.is_under(item.id, sibling));
                last.map_or(self.doc.items.len(), |last| last + 1)
            }
        };
        let tail = self.doc.items.split_off(slot);
        self.doc.items.extend(moved);
        self.doc.items.extend(tail);
        Ok(())
    }

    fn position(&self, id: Id) -> usize {
        self.doc.items.iter().position(|item| item.id == id).unwrap_or(self.doc.items.len())
    }

    fn delete(&mut self, id: Id) {
        let gone = self.subtree(id);
        self.doc.remove(&gone);
    }

    fn copy(&mut self, id: Id, holder: Holder, index: Option<usize>) -> Result<Id> {
        let originals: Vec<Item> =
            self.subtree(id).into_iter().filter_map(|child| self.doc.item(child).cloned()).collect();
        if self.created.len() + originals.len() > MAX_NEW_NODES {
            return Err(format!("one call creates at most {MAX_NEW_NODES} nodes"));
        }
        let new_ids: HashMap<Id, Id> = originals.iter().map(|item| (item.id, self.doc.alloc_id())).collect();
        let delta = self.origin(holder) - self.origin(self.holder_of(id));
        let new_frame = self.frame_of_holder(holder);
        let mut copies: Vec<Item> = originals
            .into_iter()
            .map(|mut item| {
                let is_root = item.id == id;
                item.id = new_ids[&item.id];
                item.transform.pos = item.transform.pos + delta;
                item.created = None;
                item.edited = None;
                item.synced = None;
                item.group = if is_root {
                    match holder {
                        Holder::Group(group) => Some(group),
                        Holder::Board | Holder::Frame(_) => None,
                    }
                } else {
                    item.group.map(|group| new_ids.get(&group).copied().unwrap_or(group))
                };
                item.frame = if is_root { new_frame } else { item.frame.map(|frame| new_ids.get(&frame).copied().unwrap_or(frame)) };
                if let ItemKind::Frame(data) = &mut item.kind {
                    // A board has one cover frame (`frame_update` keeps it so); a copy is a plain frame.
                    data.is_cover = false;
                    data.children = data
                        .children
                        .iter()
                        .map(|(child, layout)| (new_ids.get(child).copied().unwrap_or(*child), *layout))
                        .collect();
                }
                item
            })
            .collect();
        // Members of a copied group follow the copy's frame.
        let root_frame = copies.iter().find(|item| item.id == new_ids[&id]).and_then(|item| item.frame);
        for item in copies.iter_mut().filter(|item| item.group.is_some() && item.frame != root_frame) {
            if !new_ids.values().any(|copy| item.frame == Some(*copy)) {
                item.frame = root_frame;
            }
        }
        let slot = self.slot(holder, index);
        let tail = self.doc.items.split_off(slot);
        self.created.extend(copies.iter().map(|item| item.id));
        self.doc.items.extend(copies);
        self.doc.items.extend(tail);
        Ok(new_ids[&id])
    }

    // ------------------------------------------------------------- properties

    fn set_props(&mut self, id: Id, props: &NodeProps, is_new: bool) -> Result<()> {
        let holder = self.holder_of(id);
        let parent_frame = self.frame_of_holder(holder);
        let parent_has_layout = parent_frame.is_some_and(|frame| has_layout(self.doc, frame));
        let parent_box = parent_frame.and_then(|frame| self.doc.item(frame)).map(|frame| frame.transform.size);
        let origin = self.origin(holder);
        let palette = self.palette;
        let item = self.doc.item_mut(id).expect("resolved");
        if matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard())
            && (props.clip == Some(true) || props.layout.is_some() || props.columns.is_some() || props.rows.is_some())
        {
            return Err("sections and slices do not use clipping or auto layout".into());
        }
        if let Some(projection) = props.projection {
            crate::projection::set(item, projection).map_err(|error| error.0)?;
        }
        set_content(item, props, palette)?;
        set_typography(item, props, palette)?;
        set_style(item, props, palette)?;
        set_layout(item, props, palette)?;
        super::layout_props::set_grid(item, props, palette)?;
        super::layout_props::set_guides(item, props)?;
        super::layout_props::set_exports(item, props)?;
        let child_layout = set_size(item, props, is_new, parent_has_layout, parent_box, origin)?;
        let before = item.transform.pos;
        set_position(item, props, origin)?;
        let delta = item.transform.pos - before;
        text::fit(item);
        if let Some(frame) = parent_frame
            && let Some(update) = child_layout
        {
            self.set_child_layout(frame, id, update);
        }
        if super::layout_props::has_child_props(props) {
            let Some(frame) = parent_frame else { return Err("grid cells and constraints need a parent frame".into()) };
            if let Some(ItemKind::Frame(data)) = self.doc.item_mut(frame).map(|item| &mut item.kind) {
                let settings = data.children.entry(id).or_default();
                super::layout_props::set_child(settings, &data.guides, props)?;
            }
        }
        if delta != V2::ZERO {
            // Everything inside the node moves with it.
            for inside in self.subtree(id).into_iter().filter(|inside| *inside != id) {
                if let Some(item) = self.doc.item_mut(inside) {
                    item.transform.pos = item.transform.pos + delta;
                }
            }
        }
        Ok(())
    }

    fn set_child_layout(&mut self, frame: Id, child: Id, update: ChildUpdate) {
        let Some(ItemKind::Frame(data)) = self.doc.item_mut(frame).map(|item| &mut item.kind) else { return };
        let settings = data.children.entry(child).or_default();
        update.apply(settings);
    }
}

/// Whether `item` is a direct child of `holder`.
fn holds(holder: Holder, item: &Item) -> bool {
    match holder {
        Holder::Board => item.group.is_none() && item.frame.is_none(),
        Holder::Frame(frame) => item.group.is_none() && item.frame == Some(frame),
        Holder::Group(group) => item.group == Some(group),
    }
}

fn has_layout(doc: &Document, frame: Id) -> bool {
    matches!(doc.item(frame).map(|item| &item.kind), Some(ItemKind::Frame(Frame { layout: Some(_), .. })))
}

/// "Frame 3", "Text 12": the kind's label and a number, as the tools name new layers.
fn default_name(doc: &Document, kind: &ItemKind) -> String {
    let count = doc.items.iter().filter(|item| item.kind.label() == kind.label()).count() + 1;
    format!("{} {count}", kind.label())
}

/// A text layer is named after its words, as in Figma: the first line, cut to [`MAX_TEXT_NAME_CHARS`].
fn text_layer_name(words: &str) -> String {
    let first_line = words.trim().lines().next().unwrap_or_default();
    first_line.chars().take(MAX_TEXT_NAME_CHARS).collect()
}

fn kind_for(spec: &NodeSpec) -> Result<ItemKind> {
    let props = &spec.props;
    Ok(match spec.node_type {
        NodeType::Frame | NodeType::Component | NodeType::Instance => {
            ItemKind::Frame(Frame { clips_content: props.clip.unwrap_or(true), ..Frame::default() })
        }
        NodeType::Section => ItemKind::Frame(Frame::section()),
        NodeType::Slice => ItemKind::Frame(Frame::slice()),
        NodeType::ComponentSet => ItemKind::Frame(Frame { clips_content: false, ..Frame::default() }),
        NodeType::Text => ItemKind::Text { text: String::new(), font_size: DEFAULT_FONT_SIZE },
        NodeType::Rect => ItemKind::Rect { radius: 0.0 },
        NodeType::Ellipse => ItemKind::Ellipse,
        NodeType::Polygon => ItemKind::Polygon(Polygon::regular(crate::kinds::polygon::DEFAULT_POLYGON_CORNERS)),
        NodeType::Icon => {
            let Some(name) = &props.icon else { return Err("an icon node needs `icon` (icon_search finds one)".into()) };
            let name = icon::check_name(name).map_err(|error| error.0)?;
            ItemKind::Icon(Icon { library: Default::default(), name: name.to_owned() })
        }
        NodeType::Image => {
            let Some(asset) = &props.asset else { return Err("an image node needs `asset` (from media_import)".into()) };
            check_asset(asset)?;
            ItemKind::Media { asset: asset.clone(), media: crate::assets::MediaKind::Image }
        }
        NodeType::Group => ItemKind::Group(Default::default()),
        NodeType::Path => return Err("draw paths with path_create".into()),
        NodeType::Other => return Err("`other` nodes are read only; use item_create for cards".into()),
    })
}

fn check_asset(asset: &str) -> Result<()> {
    if crate::assets::is_asset_id(asset) {
        return Ok(());
    }
    Err(format!("`{asset}` is not an asset id; import the file with media_import first"))
}

fn default_size(spec: &NodeSpec) -> V2 {
    let side = match spec.node_type {
        NodeType::Icon => icon::DEFAULT_SIZE,
        NodeType::Text | NodeType::Group => 1.0,
        _ => DEFAULT_SHAPE_SIDE,
    };
    v2(side, side)
}

fn design_style(node_type: NodeType, kind_style: &Style) -> Style {
    let clear = Rgba::TRANSPARENT;
    let (fill, text_color) = match node_type {
        NodeType::Frame | NodeType::Component | NodeType::Instance => (FRAME_FILL, INK),
        NodeType::ComponentSet | NodeType::Section | NodeType::Slice => (clear, INK),
        NodeType::Rect | NodeType::Ellipse | NodeType::Polygon => (SHAPE_FILL, INK),
        NodeType::Icon => (INK, INK),
        NodeType::Text | NodeType::Group => (clear, INK),
        NodeType::Image | NodeType::Path | NodeType::Other => return kind_style.clone(),
    };
    Style { fill, stroke: clear, stroke_width: 0.0, text_color }
}

fn finite(value: f32, what: &str) -> Result<f32> {
    if value.is_finite() && value.abs() <= MAX_COORDINATE {
        return Ok(value);
    }
    Err(format!("{what} must be a number within ±{MAX_COORDINATE}"))
}

/// A number, or a variable's value now (the binding is noted in `tokens`).
fn number(value: &NumberValue, palette: &Palette, what: &str) -> Result<(f32, Option<String>)> {
    match value {
        NumberValue::Number(number) => Ok((finite(*number, what)?, None)),
        NumberValue::Variable(name) => {
            let name = name.trim().trim_start_matches('$');
            let variable = palette.get(name).map_err(|error| error.0)?;
            if variable.kind != VariableKind::Number {
                return Err(format!("variable `${name}` is a {:?}, not a number", variable.kind).to_lowercase());
            }
            let value = palette.value(name, &board_chain(palette)).and_then(crate::variables::number_of);
            let value = value.unwrap_or_default();
            Ok((value, Some(name.to_owned())))
        }
    }
}

/// A colour, or a variable's colour now (the binding is noted in `tokens`).
fn color(value: &ColorValue, palette: &Palette) -> Result<(Rgba, Option<String>)> {
    match value.choice()? {
        ColorChoice::Plain(rgba) => Ok((rgba, None)),
        ColorChoice::Variable(name) => {
            let variable = palette.get(name).map_err(|error| error.0)?;
            if variable.kind != VariableKind::Color {
                return Err(format!("variable `${name}` is a {:?}, not a colour", variable.kind).to_lowercase());
            }
            let value = palette.value(name, &board_chain(palette)).and_then(crate::variables::color_of);
            Ok((value.unwrap_or(Rgba::TRANSPARENT), Some(name.to_owned())))
        }
    }
}

/// The modes a node sees while the call runs: the board's. The final resolve after the call uses each node's own.
fn board_chain(palette: &Palette) -> Vec<&str> {
    palette.board_mode.as_deref().into_iter().collect()
}

fn tokens(item: &mut Item) -> &mut TokenBindings {
    item.tokens.get_or_insert_with(TokenBindings::default)
}

fn set_content(item: &mut Item, props: &NodeProps, palette: &Palette) -> Result<()> {
    if let Some(name) = &props.name {
        let name = name.trim();
        if !name.is_empty() {
            item.name = name.to_owned();
        }
    }
    if props.rich_text.is_some() && props.text.is_some() {
        return Err("give `text` or `rich_text`, not both".into());
    }
    if let Some(markup) = &props.rich_text {
        let ItemKind::Text { text, .. } = &mut item.kind else {
            return Err("only text nodes have `rich_text`".into());
        };
        let is_named_by_words = item.name == text_layer_name(&crate::richtext::plain_text(text));
        *text = crate::richtext::to_markdown(&crate::richtext::parse(markup));
        let words = crate::richtext::plain_text(text);
        if is_named_by_words && props.name.is_none() && !words.trim().is_empty() {
            item.name = text_layer_name(&words);
        }
    }
    if let Some(new_text) = &props.text {
        let ItemKind::Text { text, .. } = &mut item.kind else { return Err("only text nodes have `text`".into()) };
        // A layer still named after its words follows them, as in Figma; a renamed one keeps its name.
        let is_named_by_words = item.name == text_layer_name(&crate::richtext::plain_text(text));
        *text = crate::richtext::escape_plain(new_text);
        if is_named_by_words && props.name.is_none() && !new_text.trim().is_empty() {
            item.name = text_layer_name(new_text);
        }
    }
    if let Some(name) = &props.icon {
        let ItemKind::Icon(icon) = &mut item.kind else { return Err("only icon nodes have `icon`".into()) };
        icon.name = icon::check_name(name).map_err(|error| error.0)?.to_owned();
    }
    if let Some(sides) = props.sides {
        let ItemKind::Polygon(polygon) = &mut item.kind else { return Err("only polygons have `sides`".into()) };
        polygon.corners = sides;
        polygon.check().map_err(|error| error.0)?;
    }
    if let Some(asset) = &props.asset {
        let ItemKind::Media { asset: own, .. } = &mut item.kind else { return Err("only images have `asset`".into()) };
        check_asset(asset)?;
        *own = asset.clone();
    }
    match &props.visible {
        Some(BoolValue::Bool(is_visible)) => {
            item.is_hidden = !is_visible;
            tokens(item).visible = None;
        }
        Some(BoolValue::Variable(name)) => {
            let name = name.trim().trim_start_matches('$');
            let variable = palette.get(name).map_err(|error| error.0)?;
            if variable.kind != VariableKind::Boolean {
                return Err(format!("variable `${name}` is a {:?}, not a boolean", variable.kind).to_lowercase());
            }
            let value = palette.value(name, &board_chain(palette)).and_then(crate::variables::bool_of);
            item.is_hidden = !value.unwrap_or(true);
            tokens(item).visible = Some(name.to_owned());
        }
        None => {}
    }
    if let Some(opacity) = props.opacity {
        item.transform.opacity = finite(opacity, "opacity")?.clamp(0.0, 1.0);
    }
    Ok(())
}

fn set_typography(item: &mut Item, props: &NodeProps, palette: &Palette) -> Result<()> {
    let has_text_props = props.font_size.is_some()
        || props.text_style.is_some()
        || props.font_family.is_some()
        || props.font_weight.is_some()
        || props.line_height.is_some()
        || props.letter_spacing.is_some()
        || props.text_align.is_some()
        || props.vertical_align.is_some()
        || props.text_growth.is_some();
    if !has_text_props {
        return Ok(());
    }
    if !matches!(item.kind, ItemKind::Text { .. }) {
        return Err("only text nodes have font and text settings".into());
    }
    let is_set_by_hand = props.font_size.is_some()
        || props.font_family.is_some()
        || props.font_weight.is_some()
        || props.line_height.is_some()
        || props.letter_spacing.is_some();
    if let Some(name) = &props.text_style {
        let name = name.trim();
        if name.is_empty() {
            tokens(item).text_style = None;
        } else {
            let Some(style) = palette.text_styles.get(name) else {
                let mut known: Vec<&str> = palette.text_styles.keys().map(String::as_str).collect();
                known.sort_unstable();
                return Err(format!("no text style `{name}`; the project has: {}", known.join(", ")));
            };
            style.apply_to(item);
            tokens(item).text_style = Some(name.to_owned());
        }
    } else if is_set_by_hand {
        // A font setting given by hand detaches the text style, as in Figma.
        tokens(item).text_style = None;
    }
    let ItemKind::Text { font_size, .. } = &mut item.kind else { unreachable!("checked above") };
    if let Some(size) = &props.font_size {
        let (size, variable) = number(size, palette, "font_size")?;
        *font_size = size.clamp(1.0, 1_000.0);
        tokens(item).font_size = variable;
    }
    let ItemKind::Text { font_size, .. } = &item.kind else { unreachable!("checked above") };
    let font_size = *font_size;
    let typeface = item.typeface.get_or_insert_with(Typeface::default);
    let mut family_variable = None;
    if let Some(family) = &props.font_family {
        match family.trim().strip_prefix('$') {
            Some(name) => {
                let variable = palette.get(name).map_err(|error| error.0)?;
                if variable.kind != VariableKind::String {
                    return Err(format!("variable `${name}` is a {:?}, not a string", variable.kind).to_lowercase());
                }
                let value = palette.value(name, &board_chain(palette));
                if let Some(crate::variables::VariableValue::Text(value)) = value {
                    typeface.family = typeface::check_family(value).map_err(|error| error.0)?;
                }
                family_variable = Some(Some(name.to_owned()));
            }
            None => {
                typeface.family = typeface::check_family(family).map_err(|error| error.0)?;
                family_variable = Some(None);
            }
        }
    }
    if let Some(weight) = props.font_weight {
        typeface.weight = typeface::check_weight(weight).map_err(|error| error.0)?;
    }
    let typography = &mut typeface.typography;
    if let Some(ratio) = props.line_height {
        let percent = finite(ratio, "line_height")? * 100.0;
        typography.line_height_percent = Some(percent.clamp(
            *crate::typography::LINE_HEIGHT_PERCENT.start(),
            *crate::typography::LINE_HEIGHT_PERCENT.end(),
        ));
    }
    if let Some(spacing) = props.letter_spacing {
        let percent = finite(spacing, "letter_spacing")? / font_size.max(1.0) * 100.0;
        typography.letter_spacing_percent = percent.clamp(
            *crate::typography::LETTER_SPACING_PERCENT.start(),
            *crate::typography::LETTER_SPACING_PERCENT.end(),
        );
    }
    if let Some(align) = props.text_align {
        typography.align = align;
    }
    if let Some(align) = props.vertical_align {
        typography.vertical_align = align;
    }
    if let Some(growth) = props.text_growth {
        typography.resize = match growth {
            TextGrowth::Auto => TextResize::AutoWidth,
            TextGrowth::FixedWidth => TextResize::AutoHeight,
            TextGrowth::FixedSize => TextResize::Fixed,
        };
    }
    if let Some(binding) = family_variable {
        tokens(item).font_family = binding;
    }
    Ok(())
}

fn set_style(item: &mut Item, props: &NodeProps, palette: &Palette) -> Result<()> {
    if let Some(fill) = &props.fill {
        let (rgba, variable) = color(fill, palette)?;
        item.style.fill = rgba;
        tokens(item).fill = variable;
        crate::paint::forget_hidden(item, true, false);
    }
    if let Some(stroke) = &props.stroke {
        let (rgba, variable) = color(stroke, palette)?;
        item.style.stroke = rgba;
        tokens(item).stroke = variable;
        crate::paint::forget_hidden(item, false, true);
        if item.style.stroke_width == 0.0 && props.stroke_width.is_none() {
            item.style.stroke_width = 1.0;
        }
    }
    if let Some(fills) = &props.fills {
        crate::paint::set_fills(item, fills).map_err(|error| error.0)?;
    }
    if let Some(strokes) = &props.strokes {
        crate::paint::set_strokes(item, strokes).map_err(|error| error.0)?;
    }
    if let Some(effects) = &props.effects {
        crate::paint::set_effects(item, effects).map_err(|error| error.0)?;
    }
    if let Some(width) = &props.stroke_width {
        let (width, variable) = number(width, palette, "stroke_width")?;
        item.style.stroke_width = width.max(0.0);
        tokens(item).stroke_width = variable;
        // One width for the whole stroke replaces the width per side.
        crate::paint::clear_side_widths(item);
    }
    if let Some(update) = &props.stroke_widths {
        // A stroke with one width on every side starts from no width on any: `{"bottom": 1}` is a divider line.
        let current = item.paint.as_ref().and_then(|paint| paint.stroke.sides).unwrap_or_default();
        crate::paint::set_side_widths(item, update.over(current)).map_err(|error| error.0)?;
        tokens(item).stroke_width = None;
    }
    if let Some(value) = &props.color {
        let (rgba, variable) = color(value, palette)?;
        match item.kind {
            ItemKind::Text { .. } => item.style.text_color = rgba,
            ItemKind::Icon(_) => {
                item.style.fill = rgba;
                item.style.text_color = rgba;
            }
            _ => return Err("only text and icon nodes have `color`; shapes and frames use `fill`".into()),
        }
        tokens(item).color = variable;
    }
    if let Some(radius) = &props.radius {
        let (radius, variable) = number(radius, palette, "radius")?;
        if !crate::corners::takes_corner_radii(&item.kind) {
            return Err("only frames, rectangles and images have a `radius`".into());
        }
        if variable.is_some() && matches!(item.kind, ItemKind::Media { .. }) {
            return Err("an image's radius can't follow a variable".into());
        }
        crate::corners::set_uniform_radius(item, radius.max(0.0))?;
        tokens(item).radius = variable;
    }
    if let Some(update) = &props.corner_radii {
        let radii = update.over(crate::corners::radii_of(item));
        crate::corners::set_radii(item, radii)?;
        // Four corners of their own are not one bound number.
        tokens(item).radius = None;
    }
    if let Some(clip) = props.clip {
        let ItemKind::Frame(data) = &mut item.kind else { return Err("only frames have `clip`".into()) };
        data.clips_content = clip;
    }
    if let Some(mode) = &props.mode {
        let ItemKind::Frame(data) = &mut item.kind else { return Err("only frames have a variable `mode`".into()) };
        let mode = mode.trim();
        if mode.is_empty() {
            data.variable_mode = None;
        } else if palette.all_modes().iter().any(|known| known == mode) {
            data.variable_mode = Some(mode.to_owned());
        } else {
            return Err(format!("no mode `{mode}`; the project's modes are {}", palette.all_modes().join(", ")));
        }
    }
    if item.tokens.as_ref().is_some_and(TokenBindings::is_empty) {
        item.tokens = None;
    }
    Ok(())
}

fn set_layout(item: &mut Item, props: &NodeProps, palette: &Palette) -> Result<()> {
    let has_layout_props = props.layout.is_some()
        || props.gap.is_some()
        || props.padding.is_some()
        || props.align.is_some()
        || props.justify.is_some();
    if !has_layout_props {
        return Ok(());
    }
    let mut bindings = TokenBindings::default();
    let ItemKind::Frame(data) = &mut item.kind else { return Err("only frames have auto layout".into()) };
    if props.layout == Some(LayoutMode::None) {
        data.layout = None;
        return Ok(());
    }
    let layout = data.layout.get_or_insert_with(|| AutoLayout {
        direction: Direction::Horizontal,
        gap: 0.0,
        line_gap: 0.0,
        padding: crate::auto_layout::Padding::default(),
        ..AutoLayout::default()
    });
    if let Some(mode) = props.layout {
        layout.direction = match mode {
            LayoutMode::Horizontal | LayoutMode::None => Direction::Horizontal,
            LayoutMode::Vertical => Direction::Vertical,
            LayoutMode::Wrap => Direction::Wrap,
            LayoutMode::Grid => Direction::Grid,
        };
    }
    if let Some(gap) = &props.gap {
        let (gap, variable) = number(gap, palette, "gap")?;
        layout.gap = gap.clamp(*crate::auto_layout::GAP_RANGE.start(), *crate::auto_layout::GAP_RANGE.end());
        layout.line_gap = layout.gap;
        bindings.gap = variable;
    }
    if let Some(padding) = &props.padding {
        let (sides, variable) = padding.sides()?;
        let sides = match (sides, &variable) {
            (Some(sides), _) => sides,
            (None, Some(name)) => {
                let (all, _) = number(&NumberValue::Variable((*name).to_owned()), palette, "padding")?;
                crate::auto_layout::Padding::uniform(all)
            }
            (None, None) => unreachable!("sides gives one or the other"),
        };
        let range = crate::auto_layout::PADDING_RANGE;
        for side in [sides.top, sides.right, sides.bottom, sides.left] {
            if !range.contains(&side) {
                return Err(format!("padding must be within {}–{}", range.start(), range.end()));
            }
        }
        layout.padding = sides;
        bindings.padding = variable.map(str::to_owned);
    }
    let is_horizontal = layout.direction != Direction::Vertical;
    let place = |align: Align| match align {
        Align::Start | Align::Baseline => Place::Start,
        Align::Center => Place::Center,
        Align::End => Place::End,
    };
    if let Some(align) = props.align {
        // Baseline alignment is a row's; a column keeps its alignment box.
        layout.is_baseline_aligned = align == Align::Baseline && is_horizontal;
        if align != Align::Baseline {
            if is_horizontal { layout.align_y = place(align) } else { layout.align_x = place(align) }
        }
    }
    if let Some(justify) = props.justify {
        let (along, distribution) = match justify {
            Justify::Start => (Place::Start, Distribution::Packed),
            Justify::Center => (Place::Center, Distribution::Packed),
            Justify::End => (Place::End, Distribution::Packed),
            Justify::SpaceBetween => (Place::Start, Distribution::SpaceBetween),
            Justify::SpaceAround => (Place::Start, Distribution::SpaceAround),
            Justify::SpaceEvenly => (Place::Start, Distribution::SpaceEvenly),
        };
        layout.distribution = distribution;
        if is_horizontal { layout.align_x = along } else { layout.align_y = along }
    }
    if props.gap.is_some() {
        tokens(item).gap = bindings.gap;
    }
    if props.padding.is_some() {
        tokens(item).padding = bindings.padding;
    }
    Ok(())
}

/// What a node's settings in its parent's auto layout become.
#[derive(Default)]
struct ChildUpdate {
    width: Option<Sizing>,
    height: Option<Sizing>,
    min_width: Option<f32>,
    max_width: Option<f32>,
    is_absolute: Option<bool>,
    horizontal: Option<Constraint>,
}

impl ChildUpdate {
    fn apply(&self, settings: &mut ChildLayout) {
        if let Some(width) = self.width {
            settings.width = width;
        }
        if let Some(height) = self.height {
            settings.height = height;
        }
        if self.min_width.is_some() {
            settings.min_width = self.min_width;
        }
        if self.max_width.is_some() {
            settings.max_width = self.max_width;
        }
        if let Some(is_absolute) = self.is_absolute {
            settings.is_absolute = is_absolute;
        }
        if let Some(horizontal) = self.horizontal {
            settings.constraints.horizontal = horizontal;
        }
    }
}

/// Sets fixed sizes on the item, hug on a frame's own layout and a text's resizing, and returns what changes in
/// the parent's settings for this child (fill and hug in an auto layout parent, absolute, min and max).
fn set_size(
    item: &mut Item,
    props: &NodeProps,
    is_new: bool,
    parent_has_layout: bool,
    parent_size: Option<V2>,
    origin: V2,
) -> Result<Option<ChildUpdate>> {
    let mut update = ChildUpdate {
        min_width: props.min_width,
        max_width: props.max_width,
        is_absolute: props.absolute,
        ..ChildUpdate::default()
    };
    let is_text = matches!(item.kind, ItemKind::Text { .. });
    let mut size = item.transform.size;
    let mut sizing = [None, None];
    for (axis, dimension) in [props.width, props.height].into_iter().enumerate() {
        let Some(dimension) = dimension else { continue };
        match dimension {
            Dimension::Fixed(value) => {
                let value = finite(value, "size")?;
                if value <= 0.0 {
                    return Err("a size must be positive".into());
                }
                if axis == 0 { size.x = value } else { size.y = value }
                sizing[axis] = Some(Sizing::Fixed);
            }
            Dimension::Mode(SizeMode::Hug) => sizing[axis] = Some(Sizing::Hug),
            Dimension::Mode(SizeMode::Fill) => {
                if !parent_has_layout {
                    // In a frame without auto layout, fill stretches to the parent's far edge and keeps doing so.
                    let Some(parent_size) = parent_size else {
                        return Err("`fill` needs a parent frame".into());
                    };
                    let corner = item.transform.pos - item.transform.size * 0.5 - origin;
                    if axis == 0 {
                        let x = props.x.unwrap_or(corner.x);
                        size.x = (parent_size.x - x).max(1.0);
                        update.horizontal = Some(Constraint::Both);
                    } else {
                        let y = props.y.unwrap_or(corner.y);
                        size.y = (parent_size.y - y).max(1.0);
                    }
                }
                sizing[axis] = Some(Sizing::Fill);
            }
        }
    }
    if size != item.transform.size {
        let corner = item.transform.pos - item.transform.size * 0.5;
        item.transform.size = size;
        item.transform.pos = corner + size * 0.5;
    }
    if parent_has_layout {
        update.width = sizing[0];
        update.height = sizing[1];
    }
    if let ItemKind::Frame(data) = &mut item.kind
        && let Some(layout) = &mut data.layout
    {
        let own = |sizing: Option<Sizing>, current: FrameSizing| match sizing {
            Some(Sizing::Hug) => FrameSizing::Hug,
            Some(Sizing::Fixed | Sizing::Fill) => FrameSizing::Fixed,
            None => current,
        };
        // A new frame with auto layout hugs on the axes it isn't given a size for.
        let default_width = if is_new { FrameSizing::Hug } else { layout.width };
        let default_height = if is_new { FrameSizing::Hug } else { layout.height };
        layout.width = own(sizing[0], default_width);
        layout.height = own(sizing[1], default_height);
    }
    if is_text && props.text_growth.is_none() {
        let resize = match sizing {
            [Some(Sizing::Hug), _] => Some(TextResize::AutoWidth),
            [Some(Sizing::Fixed | Sizing::Fill), Some(Sizing::Fixed | Sizing::Fill)] => Some(TextResize::Fixed),
            [Some(Sizing::Fixed | Sizing::Fill), _] => Some(TextResize::AutoHeight),
            [None, _] if is_new => Some(TextResize::AutoWidth),
            [None, _] => None,
        };
        if let Some(resize) = resize {
            item.typeface.get_or_insert_with(Typeface::default).typography.resize = resize;
        }
    }
    let changes_parent = update.width.is_some()
        || update.height.is_some()
        || update.min_width.is_some()
        || update.max_width.is_some()
        || update.is_absolute.is_some()
        || update.horizontal.is_some();
    Ok(if changes_parent { Some(update) } else { None })
}

fn set_position(item: &mut Item, props: &NodeProps, origin: V2) -> Result<()> {
    if props.x.is_none() && props.y.is_none() {
        return Ok(());
    }
    let corner = item.transform.pos - item.transform.size * 0.5;
    let x = props.x.map(|x| finite(x, "x")).transpose()?.map_or(corner.x, |x| origin.x + x);
    let y = props.y.map(|y| finite(y, "y")).transpose()?.map_or(corner.y, |y| origin.y + y);
    item.transform.pos = v2(x, y) + item.transform.size * 0.5;
    Ok(())
}
