//! Frames (Design mode, B3): titled artboards with a fill. A frame clips what is inside it when it is drawn, and
//! what is inside it moves with it.
//!
//! **The parent is stored** on the child as `Item::frame` (Design's explicit parent): [`parents`] reads that field,
//! so nothing is guessed from geometry. Group members carry their group's frame. Inside a frame, the order of its
//! children in `Document::items` is their stacking order, and [`settle`] keeps every child drawn after its frame
//! (a frame's subtree is contiguous in the item list), drops pointers at items that are not frames and breaks
//! cycles.
//!
//! **Geometry is only the default for gestures.** After a board command that isn't an explicit Design edit,
//! [`settle`] puts an item the command created, or moved on its own, into the topmost frame that holds its centre
//! (and takes it out when it lands outside every frame), as dropping a layer onto a frame does in Figma. Explicit
//! edits (`design_apply`, `design_move`) set the field themselves and are never second-guessed. A new frame never
//! takes in the items that were already under it. [`geometric_parents`] is the rule files from before version 5
//! were read with; the migration writes its answer once (`migrate.rs`).
//!
//! Moving a frame moves its content: [`Contents::before`] notes where everything was before a board command, and
//! [`Contents::follow`] then moves every item the command left in place by the delta of its nearest frame that
//! moved. A frame that changed size (a resize, even one that moves its centre) doesn't drag its content: its
//! children follow their constraints instead (`crate::auto_layout`, pinned to the left and top by default, as in
//! Figma). Items the command moved itself (a selection holding a frame and its content) move only once.
//!
//! The frame's title is the item's `name`, its fill the item's `style.fill`. [`FrameCommand`] is wrapped by
//! `Command::Frame` (`frame_update`). A frame is created with [`FrameCreate`] (`frame_create`: a preset or a size, a
//! name, a fill), with `item_create` and kind `{"Frame": {}}`, or as a node of `design_apply`.

use super::{kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use crate::auto_layout::{AutoLayout, ChildLayout};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A frame's own data. Its title, fill and size are the item's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Frame {
    #[serde(default, skip_serializing_if = "FrameRole::is_artboard")]
    pub role: FrameRole,
    /// Hide the parts of the items inside that fall outside the frame (Figma's "Clip content"). Default on.
    #[serde(default = "is_on")]
    pub clips_content: bool,
    /// Auto layout (`layout_set`); `None` places children freely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<AutoLayout>,
    /// Each child's sizing in the auto layout and its constraints (`layout_child`), by item id. Who the children
    /// are is `Item::frame`; an entry for an item that left keeps no meaning and is dropped on the next layout edit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "crate::int_keys::btree")]
    pub children: BTreeMap<Id, ChildLayout>,
    /// Corner radius (world units), drawn and used as the clip shape.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub radius: f32,
    /// The variable mode this frame and what is inside it use, such as `dark` (`variables.rs`). `None`: its
    /// parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable_mode: Option<String>,
    /// Layout guides drawn over the frame (columns, rows, grid; `layout_guides.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<crate::layout_guides::LayoutGuide>,
    /// The design space's cover (DR5.21.4): its cards on Draft show this frame instead of the whole space, and
    /// opening the space goes straight to it. At most one frame of a board is the cover (`frame_update`).
    #[serde(default, skip_serializing_if = "is_off")]
    pub is_cover: bool,
    /// A slot of a main component (`DesignOp::Slot`): an empty frame whose content each instance chooses. The
    /// instances' copies of it carry the flag too; the model is `components::slot_of`.
    #[serde(default, skip_serializing_if = "is_off")]
    pub slot: bool,
    /// The files this frame exports to (`frame_exports`, the panel's Export section).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exports: Vec<crate::export::preset::ExportPreset>,
}

fn is_off(value: &bool) -> bool {
    !*value
}

impl Default for Frame {
    fn default() -> Self {
        Frame {
            role: FrameRole::Artboard,
            clips_content: true,
            layout: None,
            children: BTreeMap::new(),
            radius: 0.0,
            variable_mode: None,
            guides: Vec::new(),
            is_cover: false,
            slot: false,
            exports: Vec::new(),
        }
    }
}

impl Frame {
    pub fn section() -> Self {
        // ponytail: sections reuse frame parent links for free placement and subtree transforms.
        Self { role: FrameRole::Section, clips_content: false, ..Self::default() }
    }

    pub fn slice() -> Self {
        Self { role: FrameRole::Slice, clips_content: false, ..Self::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FrameRole {
    #[default]
    Artboard,
    Section,
    Slice,
}

impl FrameRole {
    pub fn is_artboard(&self) -> bool {
        *self == Self::Artboard
    }
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn is_on() -> bool {
    true
}

/// A frame size offered by the Frame tool and the empty design space (kit G-01).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePreset {
    pub name: &'static str,
    /// World units, which are CSS pixels in Design.
    pub size: V2,
}

/// The frame sizes of the kit's G-01 screen.
pub const FRAME_PRESETS: &[FramePreset] = &[
    FramePreset { name: "Desktop", size: v2(1440.0, 1024.0) },
    FramePreset { name: "Tablet", size: v2(768.0, 1024.0) },
    FramePreset { name: "Phone", size: v2(390.0, 844.0) },
];

/// The size of a frame created without one: the first preset (Desktop).
pub const DEFAULT_SIZE: V2 = FRAME_PRESETS[0].size;

/// Space between the board's content and a frame placed without a position (world units).
pub const FREE_POSITION_GAP: f32 = 80.0;

/// Adds a frame (Design: the Frame tool, or a size preset in the empty space and the Frame tool's menu).
/// Without `pos` it goes `FREE_POSITION_GAP` right of the board's content, top-aligned with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrameCreate {
    pub board: BoardId,
    /// A size preset: "Desktop" (1440×1024), "Tablet" (768×1024) or "Phone" (390×844), any case. Ignored when
    /// `size` is given. Default: Desktop.
    #[serde(default)]
    pub preset: Option<String>,
    /// Width and height in pixels (world units). Overrides `preset`.
    #[serde(default)]
    pub size: Option<V2>,
    /// Centre of the frame. Default: right of the board's content.
    #[serde(default)]
    pub pos: Option<V2>,
    /// The frame's title. Default: the preset's name, or "Frame N" for a custom size.
    #[serde(default)]
    pub name: Option<String>,
    /// Fill colour as `[r, g, b, a]`. Default: white.
    #[serde(default)]
    pub fill: Option<Rgba>,
    /// Hide what falls outside the frame. Default: on.
    #[serde(default)]
    pub clips_content: Option<bool>,
}

/// The preset named `name`, ignoring case.
pub fn preset_named(name: &str) -> Option<&'static FramePreset> {
    FRAME_PRESETS.iter().find(|preset| preset.name.eq_ignore_ascii_case(name.trim()))
}

/// Where a frame of `size` goes when no position is given: its top edge level with the content's,
/// `FREE_POSITION_GAP` right of it; on an empty board its top-left corner at the origin, as Figma's first frame.
/// Returns the frame's centre.
pub fn free_position(doc: &Document, size: V2) -> V2 {
    let bounds = doc.items.iter().map(|item| item.transform.aabb()).reduce(|all, bounds| Aabb {
        min: all.min.min(bounds.min),
        max: all.max.max(bounds.max),
    });
    match bounds {
        Some(bounds) => v2(bounds.max.x + FREE_POSITION_GAP + size.x * 0.5, bounds.min.y + size.y * 0.5),
        None => size * 0.5,
    }
}

pub(crate) fn create(doc: &mut Document, create: &FrameCreate) -> Result<Outcome, CommandError> {
    let preset = match create.preset.as_deref() {
        Some(name) => match preset_named(name) {
            Some(preset) => Some(preset),
            None => return super::error(format!("no frame preset `{name}`; use Desktop, Tablet or Phone")),
        },
        None => None,
    };
    let size = create.size.or(preset.map(|preset| preset.size)).unwrap_or(DEFAULT_SIZE);
    if size.x <= 0.0 || size.y <= 0.0 || !size.x.is_finite() || !size.y.is_finite() {
        return super::error("size must be positive");
    }
    let pos = create.pos.unwrap_or_else(|| free_position(doc, size));
    let frame = Frame { clips_content: create.clips_content.unwrap_or(true), ..Frame::default() };
    let id = doc.add_item(ItemKind::Frame(frame), pos, size);
    let given_name = create.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
    let preset_name = if create.size.is_none() { preset.map(|preset| preset.name) } else { None };
    let item = doc.item_mut(id).expect("the frame was just added");
    if let Some(name) = given_name.or(preset_name) {
        item.name = name.to_owned();
    }
    if let Some(fill) = create.fill {
        item.style.fill = fill;
    }
    Ok(Outcome { items: vec![id], ..Default::default() })
}

kind_command!(
    /// Edits a frame.
    FrameCommand { Update(FrameUpdate), Exports(FrameExports) }
);

/// Changes a frame's own settings (Design properties panel, Frame section). Rename it with `item_update`
/// (`name`), change its fill with `item_style` and its size with `item_transform`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrameUpdate {
    pub board: BoardId,
    pub item: Id,
    /// Hide what falls outside the frame (on) or let it show (off).
    #[serde(default)]
    pub clips_content: Option<bool>,
    /// Make this frame the design space's cover (on), which its cards on Draft show and where opening the space
    /// lands; the board's other frames stop being the cover. Off: the cards show the whole space again. In the
    /// app: right-click a frame, "Set as cover" / "Remove as cover".
    #[serde(default)]
    pub is_cover: Option<bool>,
}

/// Sets the files a frame exports to (the Export section of the Design panel: "+", format, scale). The list
/// replaces the old one whole; `[]` clears it. A frame, a section or a slice takes presets. `frame_export_files` writes
/// them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrameExports {
    pub board: BoardId,
    pub item: Id,
    /// At most 8, each a different file name.
    pub presets: Vec<crate::export::preset::ExportPreset>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &FrameCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    if let FrameCommand::Exports(exports) = cmd {
        crate::export::preset::check(&exports.presets)?;
        match kind_mut(doc, item)? {
            ItemKind::Frame(frame) => frame.exports = exports.presets.clone(),
            other => return Err(wrong_kind(item, "frame, section or slice", other)),
        }
        return Ok(Outcome::default());
    }
    let kind = kind_mut(doc, item)?;
    if !is_artboard(kind) {
        return Err(wrong_kind(item, "frame", kind));
    }
    match cmd {
        FrameCommand::Exports(_) => {}
        FrameCommand::Update(update) => {
            if update.is_cover == Some(true) {
                clear_cover(doc);
            }
            let ItemKind::Frame(frame) = kind_mut(doc, item)? else { return Ok(Outcome::default()) };
            if let Some(clips_content) = update.clips_content {
                frame.clips_content = clips_content;
            }
            if let Some(is_cover) = update.is_cover {
                frame.is_cover = is_cover;
            }
        }
    }
    Ok(Outcome::default())
}

/// Takes the cover mark off every frame of the board.
fn clear_cover(doc: &mut Document) {
    for item in &mut doc.items {
        if let ItemKind::Frame(frame) = &mut item.kind {
            frame.is_cover = false;
        }
    }
}

/// The board's cover frame (`Frame::is_cover`), if one is set and shown. Copies and new frames never carry the
/// mark (`Clip::paste`, `prepare_new`), so `frame_update` keeps one per board.
pub fn cover(doc: &Document) -> Option<Id> {
    doc.items.iter().find_map(|item| match &item.kind {
        ItemKind::Frame(Frame { is_cover: true, .. }) if !item.is_hidden => Some(item.id),
        _ => None,
    })
}

/// Whether the item is a frame.
pub fn is_frame(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Frame(frame) if frame.role != FrameRole::Slice)
}

pub fn is_artboard(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Frame(frame) if frame.role.is_artboard())
}

/// Sections organize artboards without making them nested artwork.
pub fn is_top_artboard(doc: &Document, item: &crate::Item) -> bool {
    if item.parent.is_some() || !is_artboard(&item.kind) {
        return false;
    }
    let mut parent = crate::design_tree::tree_parent(item);
    for _ in 0..MAX_DEPTH {
        let Some(id) = parent else { return true };
        let Some(container) = doc.item(id) else { return false };
        if !matches!(&container.kind, ItemKind::Frame(frame) if frame.role == FrameRole::Section) {
            return false;
        }
        parent = crate::design_tree::tree_parent(container);
    }
    false
}

/// The frame each item is directly inside (`Item::frame`), for every item inside one. Empty when the board has no
/// frame. Pointers at items that aren't frames are ignored ([`settle`] clears them).
pub fn parents(doc: &Document) -> HashMap<Id, Id> {
    let frames: HashSet<Id> = doc.items.iter().filter(|item| is_frame(&item.kind)).map(|item| item.id).collect();
    if frames.is_empty() {
        return HashMap::new();
    }
    doc.items
        .iter()
        .filter(|item| item.parent.is_none())
        .filter_map(|item| {
            let frame = item.frame?;
            if frame != item.id && frames.contains(&frame) { Some((item.id, frame)) } else { None }
        })
        .collect()
}

/// The containment files before version 5 were read with: an item is inside the frame drawn below it whose box
/// holds its centre (the topmost such frame), and a frame with auto layout keeps the members it names. Only the
/// migration and tests use it now.
pub fn geometric_parents(doc: &Document) -> HashMap<Id, Id> {
    let mut parents = HashMap::new();
    if !doc.items.iter().any(|item| is_frame(&item.kind)) {
        return parents;
    }
    // Children named by frames with auto layout, which win over geometry.
    let members: HashMap<Id, Id> = doc
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Frame(Frame { layout: Some(_), children, .. }) => Some((item.id, children)),
            _ => None,
        })
        .flat_map(|(frame, children)| children.keys().map(move |child| (*child, frame)))
        .collect();
    // Frames seen so far, back to front, with their bounds.
    let mut frames_below: Vec<(Id, Aabb)> = Vec::new();
    for item in &doc.items {
        let bounds = item.transform.aabb();
        if item.parent.is_none() {
            let named_by = members.get(&item.id).filter(|frame| frames_below.iter().any(|(id, _)| id == *frame));
            let center = (bounds.min + bounds.max) * 0.5;
            let holder = frames_below.iter().rev().find(|(_, frame_bounds)| frame_bounds.contains(center));
            if let Some(frame) = named_by.or(holder.map(|(frame, _)| frame)) {
                parents.insert(item.id, *frame);
            }
        }
        if is_frame(&item.kind) {
            frames_below.push((item.id, bounds));
        }
    }
    parents
}

/// Writes [`geometric_parents`] into `Item::frame` (the version 5 migration), then [`settle`]s the board.
pub(crate) fn write_geometric_parents(doc: &mut Document) {
    let parents = geometric_parents(doc);
    for item in doc.items.iter_mut() {
        item.frame = parents.get(&item.id).copied();
    }
    settle(doc, &HashMap::new(), Adoption::Explicit);
}

/// Most nesting levels a walk up the tree follows, so a cycle in a hand-edited file can't hang a walk.
pub const MAX_DEPTH: usize = 512;

/// The frames around `item`, innermost first.
pub fn ancestors(parents: &HashMap<Id, Id>, item: Id) -> impl Iterator<Item = Id> + '_ {
    let mut current = item;
    std::iter::from_fn(move || {
        let parent = *parents.get(&current)?;
        current = parent;
        Some(parent)
    })
    .take(MAX_DEPTH)
}

/// Whether `item` is a component set.
fn is_component_set(item: &Item) -> bool {
    matches!(crate::components::role(item), Some(crate::components::ComponentRole::Set(_)))
}

/// The topmost visible frame whose box holds `point`, leaving out `excluded` (an item and what is inside it).
pub fn frame_at(doc: &Document, point: V2, excluded: &HashSet<Id>) -> Option<Id> {
    doc.items
        .iter()
        .rev()
        .filter(|item| is_frame(&item.kind) && !item.is_hidden && item.parent.is_none())
        .filter(|item| !excluded.contains(&item.id))
        .find(|item| item.transform.aabb().contains(point))
        .map(|item| item.id)
}

/// Whether [`settle`] may put items into frames by where they are (gestures) or only checks the stored parents
/// (explicit Design edits, migration).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Adoption {
    ByGeometry,
    Explicit,
}

/// Keeps `Item::frame` true after a board command (see the module doc). `was` holds every item's centre before the
/// command; items missing from it are new. With [`Adoption::ByGeometry`], new items and items moved on their own go
/// into the frame that holds their centre. Then group members take their group's frame, pointers at non-frames and
/// cycles are dropped, and every frame's children are put right after it in the stacking order.
pub(crate) fn settle(doc: &mut Document, was: &HashMap<Id, V2>, adoption: Adoption) {
    let frames: HashSet<Id> = doc.items.iter().filter(|item| is_frame(&item.kind)).map(|item| item.id).collect();
    for item in doc.items.iter_mut() {
        let is_valid = item.parent.is_none() && item.frame.is_some_and(|frame| frame != item.id && frames.contains(&frame));
        if !is_valid {
            item.frame = None;
        }
    }
    if frames.is_empty() {
        return;
    }
    if adoption == Adoption::ByGeometry {
        adopt_by_geometry(doc, was);
    }
    give_members_their_groups_frame(doc);
    order_by_tree(doc);
}

/// New items and items moved on their own go into the frame under their centre (see [`settle`]).
fn adopt_by_geometry(doc: &mut Document, was: &HashMap<Id, V2>) {
    let parents = parents(doc);
    let delta_of = |doc: &Document, id: Id| -> V2 {
        match (doc.item(id), was.get(&id)) {
            (Some(item), Some(before)) => item.transform.pos - *before,
            _ => V2::ZERO,
        }
    };
    let sets: HashSet<Id> = doc.items.iter().filter(|item| is_component_set(item)).map(|item| item.id).collect();
    let mut changes: Vec<(Id, Option<Id>)> = Vec::new();
    for item in &doc.items {
        // A pin thread is tied to its frame by its anchor (`comment::pin`), never by being a child: a child would be
        // laid out and counted in the frame's size.
        let is_pin = matches!(&item.kind, ItemKind::Comment(thread) if thread.is_pin());
        if item.parent.is_some()
            || item.group.is_some()
            || is_pin
            || matches!(&item.kind, ItemKind::Frame(frame) if frame.role == FrameRole::Slice)
        {
            continue;
        }
        // A variant stays in its component set wherever it is dragged (the set's auto layout puts it back).
        if item.frame.is_some_and(|frame| sets.contains(&frame)) {
            continue;
        }
        let is_new = !was.contains_key(&item.id);
        let delta = delta_of(doc, item.id);
        let frame_delta = item.frame.map_or(V2::ZERO, |frame| delta_of(doc, frame));
        let was_moved_alone = !is_new && delta != V2::ZERO && delta != frame_delta;
        if !(is_new && item.frame.is_none()) && !was_moved_alone {
            continue;
        }
        // A frame can't go into itself or a frame inside it.
        let mut excluded: HashSet<Id> = HashSet::from([item.id]);
        if is_frame(&item.kind) {
            excluded.extend(descendants(doc, &parents, item.id));
        }
        // Only a main component can land in a component set.
        if !crate::components::is_main(item) {
            excluded.extend(sets.iter().copied());
        }
        let bounds = item.transform.aabb();
        let holder = frame_at(doc, (bounds.min + bounds.max) * 0.5, &excluded);
        if holder != item.frame {
            changes.push((item.id, holder));
        }
    }
    for (id, frame) in changes {
        if let Some(item) = doc.item_mut(id) {
            item.frame = frame;
        }
    }
}

/// A group member's frame is its outermost group's frame, so a group and its members move between frames as one.
fn give_members_their_groups_frame(doc: &mut Document) {
    if !doc.items.iter().any(|item| item.group.is_some()) {
        return;
    }
    let groups: HashMap<Id, (Option<Id>, Option<Id>)> =
        doc.items.iter().map(|item| (item.id, (item.group, item.frame))).collect();
    for item in doc.items.iter_mut() {
        let Some(mut group) = item.group else { continue };
        for _ in 0..MAX_DEPTH {
            match groups.get(&group) {
                Some((Some(outer), _)) => group = *outer,
                _ => break,
            }
        }
        item.frame = groups.get(&group).and_then(|(_, frame)| *frame);
    }
}

/// Puts every frame's children right after it, keeping their order, so a frame's subtree is contiguous and drawn
/// over it. Items in a cycle of frames come out on the board. Leaves the list alone when it is in order already.
fn order_by_tree(doc: &mut Document) {
    let mut children: HashMap<Id, Vec<usize>> = HashMap::new();
    let mut roots = Vec::new();
    for (index, item) in doc.items.iter().enumerate() {
        match item.frame {
            Some(frame) => children.entry(frame).or_default().push(index),
            None => roots.push(index),
        }
    }
    let mut order = Vec::with_capacity(doc.items.len());
    let mut is_placed = vec![false; doc.items.len()];
    let mut stack: Vec<usize> = roots.into_iter().rev().collect();
    while let Some(index) = stack.pop() {
        if is_placed[index] {
            continue;
        }
        is_placed[index] = true;
        order.push(index);
        if let Some(inside) = children.get(&doc.items[index].id) {
            stack.extend(inside.iter().rev());
        }
    }
    // Whatever wasn't reached hangs off a cycle: it goes back on the board, in its old order.
    for index in 0..doc.items.len() {
        if !is_placed[index] {
            doc.items[index].frame = None;
            order.push(index);
        }
    }
    if order.iter().enumerate().all(|(slot, index)| slot == *index) {
        return;
    }
    let mut taken: Vec<Option<crate::model::Item>> = doc.items.drain(..).map(Some).collect();
    doc.items = order.into_iter().filter_map(|index| taken[index].take()).collect();
}

/// Every item inside a hidden frame, at any depth. Empty (and only one scan) when no frame is hidden.
pub fn hidden_content(doc: &Document) -> std::collections::HashSet<Id> {
    let mut hidden = std::collections::HashSet::new();
    if !doc.items.iter().any(|item| item.is_hidden && is_frame(&item.kind)) {
        return hidden;
    }
    let parents = parents(doc);
    for item in &doc.items {
        if ancestors(&parents, item.id).any(|parent| doc.item(parent).is_some_and(|frame| frame.is_hidden)) {
            hidden.insert(item.id);
        }
    }
    hidden
}

/// Whether `item` is inside `frame`, directly or through frames nested in it.
pub fn is_inside(parents: &HashMap<Id, Id>, item: Id, frame: Id) -> bool {
    ancestors(parents, item).any(|parent| parent == frame)
}

/// Everything inside `frame`, nested frames' content included, in draw order (back to front).
pub fn descendants(doc: &Document, parents: &HashMap<Id, Id>, frame: Id) -> Vec<Id> {
    doc.items.iter().map(|item| item.id).filter(|id| is_inside(parents, *id, frame)).collect()
}

/// Where everything was before a board command, so the content of a moved frame can follow it.
pub(crate) struct Contents {
    parents: HashMap<Id, Id>,
    /// Centre and size of every item before the command.
    before: HashMap<Id, (V2, V2)>,
}

impl Contents {
    /// Notes the board before a command. `None` when it has no frame, so boards without frames pay one scan.
    pub(crate) fn before(doc: &Document) -> Option<Contents> {
        let parents = parents(doc);
        if parents.is_empty() {
            return None;
        }
        let before = doc.items.iter().map(|item| (item.id, (item.transform.pos, item.transform.size))).collect();
        Some(Contents { parents, before })
    }

    /// Moves what the command left in place by the delta of its nearest frame that moved (see the module doc).
    pub(crate) fn follow(self, doc: &mut Document, fitted: &crate::design_tree::apply::FittedFrames) {
        let moved_frames: HashMap<Id, V2> = doc
            .items
            .iter()
            .filter(|item| is_frame(&item.kind))
            .filter_map(|item| {
                let (pos, size) = *fitted.get(&item.id).or_else(|| self.before.get(&item.id))?;
                let delta = item.transform.pos - pos;
                let is_moved_not_resized = delta != V2::ZERO && item.transform.size == size;
                if is_moved_not_resized { Some((item.id, delta)) } else { None }
            })
            .collect();
        if moved_frames.is_empty() {
            return;
        }
        for item in doc.items.iter_mut() {
            let Some((pos, _)) = self.before.get(&item.id) else { continue };
            if item.transform.pos != *pos {
                continue;
            }
            if let Some(delta) = nearest_moved_frame(&self.parents, &moved_frames, item.id) {
                item.transform.pos = item.transform.pos + delta;
            }
        }
    }
}

/// The delta of the nearest frame around `item` that moved, walking out from its own frame.
fn nearest_moved_frame(parents: &HashMap<Id, Id>, moved_frames: &HashMap<Id, V2>, item: Id) -> Option<V2> {
    ancestors(parents, item).find_map(|parent| moved_frames.get(&parent).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_create(board: BoardId) -> FrameCreate {
        FrameCreate { board, ..Default::default() }
    }

    #[test]
    fn frame_create_takes_a_preset_by_name_and_names_the_frame_after_it() {
        let mut doc = Document::default();
        let create = FrameCreate { preset: Some("phone".into()), ..frame_create(1) };
        let outcome = create_frame_in(&mut doc, &create).unwrap();
        let item = doc.item(outcome.items[0]).unwrap();
        assert!(is_frame(&item.kind));
        assert_eq!(item.transform.size, v2(390.0, 844.0));
        assert_eq!(item.name, "Phone");
    }

    #[test]
    fn frame_create_with_a_size_overrides_the_preset_and_keeps_the_fill() {
        let mut doc = Document::default();
        let fill = Rgba([10, 20, 30, 255]);
        let create = FrameCreate {
            preset: Some("Desktop".into()),
            size: Some(v2(300.0, 200.0)),
            fill: Some(fill),
            name: Some("Card".into()),
            ..frame_create(1)
        };
        let outcome = create_frame_in(&mut doc, &create).unwrap();
        let item = doc.item(outcome.items[0]).unwrap();
        assert_eq!(item.transform.size, v2(300.0, 200.0));
        assert_eq!(item.style.fill, fill);
        assert_eq!(item.name, "Card");
    }

    #[test]
    fn frame_create_without_a_position_goes_right_of_the_content() {
        let mut doc = Document::default();
        let first = create_frame_in(&mut doc, &FrameCreate { size: Some(v2(100.0, 100.0)), ..frame_create(1) });
        let second = create_frame_in(&mut doc, &FrameCreate { size: Some(v2(100.0, 100.0)), ..frame_create(1) });
        let first = doc.item(first.unwrap().items[0]).unwrap().transform.aabb();
        let second = doc.item(second.unwrap().items[0]).unwrap().transform.aabb();
        assert_eq!(second.min.x, first.max.x + FREE_POSITION_GAP);
        assert_eq!(second.min.y, first.min.y);
    }

    #[test]
    fn frame_create_refuses_an_unknown_preset_and_a_zero_size() {
        let mut doc = Document::default();
        assert!(create_frame_in(&mut doc, &FrameCreate { preset: Some("Watch".into()), ..frame_create(1) }).is_err());
        assert!(create_frame_in(&mut doc, &FrameCreate { size: Some(v2(0.0, 10.0)), ..frame_create(1) }).is_err());
        assert!(doc.items.is_empty());
    }

    fn create_frame_in(doc: &mut Document, args: &FrameCreate) -> Result<Outcome, CommandError> {
        super::create(doc, args)
    }
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate, ItemTransform, ItemsMove, ItemPos};
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, size: V2) -> Id {
        let create = ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
        command::apply(ws, &Command::ItemCreate(create), &stamp()).unwrap().items[0]
    }

    fn frame_with_a_rect() -> (Workspace, BoardId, Id, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let frame = create(&mut workspace, board, ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
        let rect = create(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(50.0, 50.0), v2(40.0, 40.0));
        (workspace, board, frame, rect)
    }

    fn pos(workspace: &Workspace, board: BoardId, item: Id) -> V2 {
        workspace.board(board).unwrap().doc.item(item).unwrap().transform.pos
    }

    #[test]
    fn an_item_drawn_over_a_frame_with_its_centre_inside_is_inside_it() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        let outside = create(&mut workspace, board, ItemKind::Ellipse, v2(900.0, 0.0), v2(40.0, 40.0));
        let doc = &workspace.board(board).unwrap().doc;
        let parents = parents(doc);
        assert_eq!(parents.get(&rect), Some(&frame));
        assert_eq!(parents.get(&outside), None);
        assert_eq!(descendants(doc, &parents, frame), vec![rect]);
    }

    #[test]
    fn an_item_drawn_below_a_frame_is_not_inside_it() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let rect = create(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(40.0, 40.0));
        create(&mut workspace, board, ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
        assert!(!parents(&workspace.board(board).unwrap().doc).contains_key(&rect));
    }

    #[test]
    fn nested_frames_give_their_content_to_the_innermost() {
        let (mut workspace, board, outer, _) = frame_with_a_rect();
        let inner = create(&mut workspace, board, ItemKind::Frame(Frame::default()), v2(-100.0, 0.0), v2(100.0, 100.0));
        let dot = create(&mut workspace, board, ItemKind::Ellipse, v2(-100.0, 0.0), v2(10.0, 10.0));
        let doc = &workspace.board(board).unwrap().doc;
        let parents = parents(doc);
        assert_eq!(parents.get(&inner), Some(&outer));
        assert_eq!(parents.get(&dot), Some(&inner));
        assert!(is_inside(&parents, dot, outer));
    }

    #[test]
    fn moving_a_frame_moves_what_is_inside_it() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        let moves = vec![ItemPos { item: frame, pos: v2(100.0, 20.0) }];
        let cmd = Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false });
        command::apply(&mut workspace, &cmd, &stamp()).unwrap();
        assert_eq!(pos(&workspace, board, rect), v2(150.0, 70.0));
    }

    #[test]
    fn a_frame_moved_with_its_content_moves_the_content_once() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        let moves = vec![ItemPos { item: frame, pos: v2(10.0, 0.0) }, ItemPos { item: rect, pos: v2(60.0, 50.0) }];
        let cmd = Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false });
        command::apply(&mut workspace, &cmd, &stamp()).unwrap();
        assert_eq!(pos(&workspace, board, rect), v2(60.0, 50.0));
    }

    #[test]
    fn resizing_a_frame_from_its_right_edge_leaves_content_pinned_left_in_place() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        let resize = ItemTransform {
            board,
            item: frame,
            pos: Some(v2(50.0, 0.0)),
            size: Some(v2(500.0, 300.0)),
            ..Default::default()
        };
        command::apply(&mut workspace, &Command::ItemTransform(resize), &stamp()).unwrap();
        assert_eq!(pos(&workspace, board, rect), v2(50.0, 50.0));
    }

    #[test]
    fn resizing_a_frame_from_its_left_edge_moves_content_pinned_left_with_that_edge() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        let resize = ItemTransform {
            board,
            item: frame,
            pos: Some(v2(-50.0, 0.0)),
            size: Some(v2(500.0, 300.0)),
            ..Default::default()
        };
        command::apply(&mut workspace, &Command::ItemTransform(resize), &stamp()).unwrap();
        assert_eq!(pos(&workspace, board, rect), v2(-50.0, 50.0));
    }

    #[test]
    fn frame_update_turns_clipping_off_and_refuses_other_kinds() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        let update = FrameUpdate { board, item: frame, clips_content: Some(false), is_cover: None };
        let cmd = Command::Frame(FrameCommand::Update(update));
        command::apply(&mut workspace, &cmd, &stamp()).unwrap();
        let kind = &workspace.board(board).unwrap().doc.item(frame).unwrap().kind;
        assert_eq!(kind, &ItemKind::Frame(Frame { clips_content: false, ..Frame::default() }));
        let wrong = FrameUpdate { board, item: rect, clips_content: Some(true), is_cover: None };
        let wrong = Command::Frame(FrameCommand::Update(wrong));
        assert!(command::apply(&mut workspace, &wrong, &stamp()).is_err());
    }

    #[test]
    fn a_board_has_one_cover_frame_at_most_and_it_can_be_removed() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let add_frame = |workspace: &mut Workspace| {
            let create = FrameCreate { board, preset: Some("Phone".into()), ..Default::default() };
            command::apply(workspace, &Command::FrameCreate(create), &stamp()).unwrap().items[0]
        };
        let first = add_frame(&mut workspace);
        let second = add_frame(&mut workspace);
        let set_cover = |workspace: &mut Workspace, item: Id, is_cover: bool| {
            let update = FrameUpdate { board, item, is_cover: Some(is_cover), ..Default::default() };
            command::apply(workspace, &Command::Frame(FrameCommand::Update(update)), &stamp()).unwrap();
        };
        let doc = |workspace: &Workspace| workspace.board(board).unwrap().doc.clone();
        assert_eq!(cover(&doc(&workspace)), None, "no cover until one is chosen");
        set_cover(&mut workspace, first, true);
        assert_eq!(cover(&doc(&workspace)), Some(first));
        set_cover(&mut workspace, second, true);
        assert_eq!(cover(&doc(&workspace)), Some(second), "choosing another frame moves the cover");
        let covers = doc(&workspace)
            .items
            .iter()
            .filter(|item| matches!(item.kind, ItemKind::Frame(Frame { is_cover: true, .. })))
            .count();
        assert_eq!(covers, 1);
        set_cover(&mut workspace, second, false);
        assert_eq!(cover(&doc(&workspace)), None);
    }

    #[test]
    fn a_copy_of_the_cover_frame_is_a_plain_frame() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let create = FrameCreate { board, preset: Some("Phone".into()), ..Default::default() };
        let frame = command::apply(&mut workspace, &Command::FrameCreate(create), &stamp()).unwrap().items[0];
        let update = FrameUpdate { board, item: frame, is_cover: Some(true), ..Default::default() };
        command::apply(&mut workspace, &Command::Frame(FrameCommand::Update(update)), &stamp()).unwrap();
        let duplicate = command::ItemsDuplicate { board, items: vec![frame], offset: None };
        let copy =
            command::apply(&mut workspace, &Command::ItemsDuplicate(duplicate), &stamp()).unwrap().items[0];
        let doc = &workspace.board(board).unwrap().doc;
        let is_cover = |id: Id| matches!(doc.item(id).unwrap().kind, ItemKind::Frame(Frame { is_cover: true, .. }));
        assert!(is_cover(frame), "the original keeps the mark");
        assert!(!is_cover(copy), "the copy is a plain frame");

        let kind = ItemKind::Frame(Frame { is_cover: true, ..Frame::default() });
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let created = command::apply(&mut workspace, &Command::ItemCreate(create), &stamp()).unwrap().items[0];
        let doc = &workspace.board(board).unwrap().doc;
        assert!(!matches!(doc.item(created).unwrap().kind, ItemKind::Frame(Frame { is_cover: true, .. })));
        assert_eq!(cover(doc), Some(frame), "still one cover");
    }

    #[test]
    fn a_frame_without_a_size_gets_the_desktop_preset() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let kind = ItemKind::Frame(Frame::default());
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let frame = command::apply(&mut workspace, &Command::ItemCreate(create), &stamp()).unwrap().items[0];
        let size = workspace.board(board).unwrap().doc.item(frame).unwrap().transform.size;
        assert_eq!(size, DEFAULT_SIZE);
    }

    fn frame_of(workspace: &Workspace, board: BoardId, item: Id) -> Option<Id> {
        workspace.board(board).unwrap().doc.item(item).unwrap().frame
    }

    #[test]
    fn an_item_moved_out_of_its_frame_leaves_it_and_one_dropped_in_joins() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        assert_eq!(frame_of(&workspace, board, rect), Some(frame));
        let moves = vec![ItemPos { item: rect, pos: v2(900.0, 0.0) }];
        command::apply(&mut workspace, &Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }), &stamp())
            .unwrap();
        assert_eq!(frame_of(&workspace, board, rect), None);
        let moves = vec![ItemPos { item: rect, pos: v2(10.0, 10.0) }];
        command::apply(&mut workspace, &Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }), &stamp())
            .unwrap();
        assert_eq!(frame_of(&workspace, board, rect), Some(frame));
    }

    #[test]
    fn a_stored_parent_is_kept_wherever_the_child_is_drawn() {
        let (mut workspace, board, frame, rect) = frame_with_a_rect();
        let doc = &mut workspace.board_mut(board).unwrap().doc;
        // Moved past the edge by something that isn't a gesture (a layout, a constraint): still the frame's child.
        doc.item_mut(rect).unwrap().transform.pos = v2(5_000.0, 0.0);
        assert_eq!(parents(doc).get(&rect), Some(&frame));
    }

    #[test]
    fn settle_puts_children_after_their_frame_and_breaks_cycles() {
        let mut doc = Document::default();
        let child = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
        let outer = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(100.0, 100.0));
        let looped_a = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(10.0, 10.0));
        let looped_b = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(child).unwrap().frame = Some(outer);
        doc.item_mut(looped_a).unwrap().frame = Some(looped_b);
        doc.item_mut(looped_b).unwrap().frame = Some(looped_a);
        settle(&mut doc, &HashMap::new(), Adoption::Explicit);
        let order: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
        assert_eq!(order[..2], [outer, child]);
        assert_eq!(doc.item(looped_a).unwrap().frame, None);
        assert_eq!(doc.item(looped_b).unwrap().frame, None);
    }
}
