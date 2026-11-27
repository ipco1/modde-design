//! Frames (Design mode, B3): titled artboards with a fill. A frame clips what is inside it when it is drawn, and
//! what is inside it moves with it.
//!
//! **Containment is geometric**, so no other command has to keep a parent field up to date: an item is inside the
//! frame that is drawn below it (earlier in `Document::items`) and whose box (axis-aligned bounds) holds the
//! item's centre. When several frames qualify, the topmost wins, which is also the innermost one when frames nest.
//! Cards stacked in a wall belong to their wall, never to a frame. [`parents`] computes the whole map.
//!
//! Moving a frame moves its content: [`Contents::before`] notes where everything was before a board command, and
//! [`Contents::follow`] then moves every item the command left in place by the delta of its nearest frame that
//! moved. A frame that changed size (a resize, even one that moves its centre) doesn't drag its content: its
//! children follow their constraints instead (`crate::auto_layout`, pinned to the left and top by default, as in
//! Figma). Items the command moved itself (a selection holding a frame and its content) move only once.
//!
//! A frame with auto layout (`crate::auto_layout`) also names its children: they stay inside it wherever the
//! layout puts them, ahead of the geometric rule.
//!
//! The frame's title is the item's `name`, its fill the item's `style.fill`. [`FrameCommand`] is wrapped by
//! `Command::Frame` (`frame_update`). A frame is created with [`FrameCreate`] (`frame_create`: a preset or a size, a
//! name, a fill), or with `item_create` and kind `{"Frame": {}}`.

use super::{kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, ItemKind, Rgba};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use crate::auto_layout::{AutoLayout, ChildLayout};
use std::collections::{BTreeMap, HashMap};

/// A frame's own data. Its title, fill and size are the item's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Frame {
    /// Hide the parts of the items inside that fall outside the frame (Figma's "Clip content"). Default on.
    #[serde(default = "is_on")]
    pub clips_content: bool,
    /// Auto layout (`layout_set`); `None` places children freely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<AutoLayout>,
    /// Each child's sizing in the auto layout and its constraints (`layout_child`), by item id. With auto layout
    /// on, the keys are the frame's children.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub children: BTreeMap<Id, ChildLayout>,
}

impl Default for Frame {
    fn default() -> Self {
        Frame { clips_content: true, layout: None, children: BTreeMap::new() }
    }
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
/// `FREE_POSITION_GAP` right of it; the origin on an empty board. Returns the frame's centre.
pub fn free_position(doc: &Document, size: V2) -> V2 {
    let bounds = doc.items.iter().map(|item| item.transform.aabb()).reduce(|all, bounds| Aabb {
        min: all.min.min(bounds.min),
        max: all.max.max(bounds.max),
    });
    match bounds {
        Some(bounds) => v2(bounds.max.x + FREE_POSITION_GAP + size.x * 0.5, bounds.min.y + size.y * 0.5),
        None => V2::ZERO,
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
    FrameCommand { Update(FrameUpdate) }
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
}

pub(crate) fn apply(doc: &mut Document, cmd: &FrameCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let frame = match kind_mut(doc, item)? {
        ItemKind::Frame(frame) => frame,
        other => return Err(wrong_kind(item, "frame", other)),
    };
    match cmd {
        FrameCommand::Update(update) => {
            if let Some(clips_content) = update.clips_content {
                frame.clips_content = clips_content;
            }
        }
    }
    Ok(Outcome::default())
}

/// Whether the item is a frame.
pub fn is_frame(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Frame(_))
}

/// The frame each item is directly inside (see the module doc), for every item inside one. Empty when the board
/// has no frame. Costs one pass over the items per frame below them.
pub fn parents(doc: &Document) -> HashMap<Id, Id> {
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

/// Every item inside a hidden frame, at any depth. Empty (and only one scan) when no frame is hidden.
pub fn hidden_content(doc: &Document) -> std::collections::HashSet<Id> {
    let mut hidden = std::collections::HashSet::new();
    if !doc.items.iter().any(|item| item.is_hidden && is_frame(&item.kind)) {
        return hidden;
    }
    let parents = parents(doc);
    for item in &doc.items {
        let mut current = item.id;
        while let Some(parent) = parents.get(&current) {
            if doc.item(*parent).is_some_and(|frame| frame.is_hidden) {
                hidden.insert(item.id);
                break;
            }
            current = *parent;
        }
    }
    hidden
}

/// Whether `item` is inside `frame`, directly or through frames nested in it.
pub fn is_inside(parents: &HashMap<Id, Id>, item: Id, frame: Id) -> bool {
    let mut current = item;
    while let Some(parent) = parents.get(&current) {
        if *parent == frame {
            return true;
        }
        current = *parent;
    }
    false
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
    pub(crate) fn follow(self, doc: &mut Document) {
        let moved_frames: HashMap<Id, V2> = doc
            .items
            .iter()
            .filter(|item| is_frame(&item.kind))
            .filter_map(|item| {
                let (pos, size) = *self.before.get(&item.id)?;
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
    let mut current = item;
    while let Some(parent) = parents.get(&current) {
        if let Some(delta) = moved_frames.get(parent) {
            return Some(*delta);
        }
        current = *parent;
    }
    None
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
        let update = FrameUpdate { board, item: frame, clips_content: Some(false) };
        let cmd = Command::Frame(FrameCommand::Update(update));
        command::apply(&mut workspace, &cmd, &stamp()).unwrap();
        let kind = &workspace.board(board).unwrap().doc.item(frame).unwrap().kind;
        assert_eq!(kind, &ItemKind::Frame(Frame { clips_content: false, ..Frame::default() }));
        let wrong = FrameUpdate { board, item: rect, clips_content: Some(true) };
        let wrong = Command::Frame(FrameCommand::Update(wrong));
        assert!(command::apply(&mut workspace, &wrong, &stamp()).is_err());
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
}
