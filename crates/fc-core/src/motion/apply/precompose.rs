//! `layers_precompose`: selected layers become a composition of their own (MO8.12.2, After Effects' Pre-compose).
//!
//! The nodes move into a new top-level frame that becomes a main component, and an instance of it takes their
//! place, so the frame they left looks the same: in an auto layout the instance sits in the flow where they were and
//! the new frame lays them out with the same direction, gap and cross alignment, hugging them; elsewhere the new
//! frame is their bounding box and the instance sits on it. Their tracks move with them, into one composition of
//! the new frame for each composition of the old one (same name, length, fps and repeat), and in each of the old
//! frame's compositions the instance plays its namesake (`TimeLayer::main_composition`). The instance runs at its
//! host's time (offset 0, the same length), so every composition plays exactly as before.

use super::{LayersPrecompose, MAX_NAME_CHARS, Result, Run};
use crate::auto_layout::{ChildLayout, Direction, Distribution, Place, Sizing};
use crate::components::{self, ComponentRole};
use crate::design_tree::apply::{
    ComponentCreateOp, ComponentSpec, DesignApply, DesignCommand, DesignOp, InsertOp, MoveOp, UpdateOp,
};
use crate::design_tree::spec::{
    Align, ColorValue, Dimension, LayoutMode, NodeProps, NodeSpec, NumberValue, PaddingValue, SizeMode,
};
use crate::design_tree::{self, NodeRef, NodeType};
use crate::math::{Aabb, V2};
use crate::model::{Document, Id, ItemKind};
use crate::motion::composition::Composition;
use crate::motion::markers::Marker;
use crate::motion::target;
use std::collections::HashSet;

/// Name of a precomposed frame without one (After Effects says "Pre-comp 1").
const DEFAULT_NAME: &str = "Precomp";

/// How the nodes sit in the frame they leave, which decides how the new frame holds them.
enum Placement {
    /// In the parent's auto layout flow, one run of siblings from `index`: the new frame flows them the same way.
    Flow { index: usize, direction: Direction, gap: f32, cross: Place },
    /// Placed by position (a parent without auto layout, or children that ignore it), from `index` in the layer
    /// order: the new frame is their box.
    Free { index: usize, bounds: Aabb, is_absolute: bool },
}

impl Run<'_> {
    pub(super) fn layers_precompose(&mut self, precompose: &LayersPrecompose) -> Result<()> {
        let host_index = self.composition(&precompose.composition)?;
        let frame = self.compositions[host_index].frame;
        let nodes = target::nodes(&self.doc, frame, &precompose.nodes)?;
        let name = self.precomp_name(precompose.name.as_deref())?;
        let Checked { parent, nodes, placement } = check(&self.doc, frame, &nodes)?;
        let moved: HashSet<Id> = nodes.iter().flat_map(|node| design_tree::subtree(&self.doc, *node)).collect();

        let laid_out = crate::auto_layout::Before::note(&self.doc);
        let new_frame = self.make_precomp_frame(&name, &placement, &nodes)?;
        // The new frame hugs what moved into it before an instance copies it.
        laid_out.reflow(self.doc.to_mut(), crate::kinds::frame::Adoption::Explicit);
        let dirty = crate::components::watch::all_mains(&self.doc);
        crate::design_tree::apply::sync_components(self.doc.to_mut(), &dirty);
        let instance = self.place_precomp_instance(parent, new_frame, &placement)?;

        self.move_tracks(frame, new_frame, instance, &moved)?;
        self.names.insert(name, instance);
        self.current = Some(host_index);
        Ok(())
    }

    /// `wanted`, or the first free default name, checked against the board's top-level frames.
    fn precomp_name(&self, wanted: Option<&str>) -> Result<String> {
        let is_taken = |name: &str| {
            self.doc.items.iter().any(|item| target::is_top_level_frame(&self.doc, item.id) && item.name == name)
        };
        if let Some(wanted) = wanted {
            let name = wanted.trim();
            if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
                return Err(format!("a precomposed frame's name has 1 to {MAX_NAME_CHARS} characters"));
            }
            if is_taken(name) {
                return Err(format!("the board already has a frame named `{name}`"));
            }
            return Ok(name.to_owned());
        }
        if !is_taken(DEFAULT_NAME) {
            return Ok(DEFAULT_NAME.to_owned());
        }
        let free = (2..).map(|number| format!("{DEFAULT_NAME} {number}")).find(|name| !is_taken(name));
        Ok(free.expect("an unbounded range always finds a free name"))
    }

    /// Makes the top-level frame, moves `nodes` into it (keeping their order) and makes it a main component.
    fn make_precomp_frame(&mut self, name: &str, placement: &Placement, nodes: &[Id]) -> Result<Id> {
        let mut props = NodeProps {
            name: Some(name.to_owned()),
            fill: Some(ColorValue::Text("none".into())),
            clip: Some(false),
            ..NodeProps::default()
        };
        // Where the frame ends up: beside everything on the board, at the size it will have.
        let free_corner = |doc: &Document, size: V2| crate::kinds::frame::free_position(doc, size) - size * 0.5;
        let mut final_corner = None;
        match placement {
            Placement::Flow { direction, gap, cross, .. } => {
                props.layout = Some(match direction {
                    Direction::Vertical => LayoutMode::Vertical,
                    _ => LayoutMode::Horizontal,
                });
                props.gap = Some(NumberValue::Number(*gap));
                props.padding = Some(PaddingValue::All(NumberValue::Number(0.0)));
                props.align = Some(align(*cross));
                props.width = Some(Dimension::Mode(SizeMode::Hug));
                props.height = Some(Dimension::Mode(SizeMode::Hug));
            }
            Placement::Free { bounds, .. } => {
                // Made over the nodes so they keep their places inside it, then moved beside the board's content.
                let size = bounds.max - bounds.min;
                props.x = Some(bounds.min.x);
                props.y = Some(bounds.min.y);
                props.width = Some(Dimension::Fixed(size.x));
                props.height = Some(Dimension::Fixed(size.y));
                final_corner = Some(free_corner(&self.doc, size));
            }
        }
        let node = NodeSpec {
            node_type: NodeType::Frame,
            key: None,
            props,
            children: Vec::new(),
            component: ComponentSpec::default(),
        };
        let inserted = self.design(vec![DesignOp::Insert(InsertOp { parent: None, index: None, node })])?;
        let new_frame = inserted.first().copied().ok_or("the precomposed frame wasn't made")?;
        let mut ops = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            ops.push(DesignOp::Move(MoveOp {
                node: NodeRef::Id(*node),
                parent: Some(Some(NodeRef::Id(new_frame))),
                index: Some(index),
                slot: None,
            }));
        }
        if let Some(corner) = final_corner {
            let props = NodeProps { x: Some(corner.x), y: Some(corner.y), ..NodeProps::default() };
            ops.push(DesignOp::Update(UpdateOp { node: NodeRef::Id(new_frame), props }));
        }
        ops.push(DesignOp::ComponentCreate(ComponentCreateOp {
            node: NodeRef::Id(new_frame),
            variant: Default::default(),
            property_definitions: Vec::new(),
        }));
        self.design(ops)?;
        Ok(new_frame)
    }

    /// Puts an instance of `new_frame` where the nodes were in `parent`. Returns the instance.
    fn place_precomp_instance(&mut self, parent: Id, new_frame: Id, placement: &Placement) -> Result<Id> {
        let (index, props) = match placement {
            Placement::Flow { index, .. } => (*index, NodeProps::default()),
            Placement::Free { index, bounds, is_absolute } => {
                let parent_corner = self.doc.item(parent).map(|item| item.transform.aabb().min).unwrap_or_default();
                let corner = bounds.min - parent_corner;
                let absolute = if *is_absolute { Some(true) } else { None };
                (*index, NodeProps { x: Some(corner.x), y: Some(corner.y), absolute, ..NodeProps::default() })
            }
        };
        let node = NodeSpec {
            node_type: NodeType::Instance,
            key: None,
            props,
            children: Vec::new(),
            component: ComponentSpec { component: Some(NodeRef::Id(new_frame)), ..ComponentSpec::default() },
        };
        let op = InsertOp { parent: Some(NodeRef::Id(parent)), index: Some(index), node };
        let inserted = self.design(vec![DesignOp::Insert(op)])?;
        inserted.first().copied().ok_or_else(|| "the instance wasn't made".to_owned())
    }

    /// Moves the layers of `moved` nodes out of every composition of `frame` into a namesake composition of
    /// `new_frame`, and makes `instance` play that namesake in each.
    fn move_tracks(&mut self, frame: Id, new_frame: Id, instance: Id, moved: &HashSet<Id>) -> Result<()> {
        let hosts: Vec<usize> = (0..self.compositions.len())
            .filter(|index| self.compositions[*index].frame == frame)
            .collect();
        for (position, host) in hosts.into_iter().enumerate() {
            // A frame's first composition is known by the frame's id; the others get ids of their own.
            let id = if position == 0 { None } else { Some(self.new_composition_id(None)?) };
            let source = &mut self.compositions[host];
            let (layers, kept): (Vec<_>, Vec<_>) = source.layers.drain(..).partition(|layer| moved.contains(&layer.node));
            source.layers = kept;
            // Layer markers go with their layers (their times are layer time, so they stay on the same beats).
            let is_moved_marker = |marker: &Marker| marker.layer.is_some_and(|node| moved.contains(&node));
            let (markers, kept): (Vec<_>, Vec<_>) = source.markers.drain(..).partition(is_moved_marker);
            source.markers = kept;
            let mut nested = Composition::new(new_frame, source.name.clone());
            nested.markers = markers;
            nested.id = id;
            nested.duration_ms = source.duration_ms;
            nested.fps = source.fps;
            nested.repeat = source.repeat;
            nested.layers = layers;
            if let Some(id) = id {
                source.layer_mut(instance).main_composition = Some(id);
            }
            self.compositions.push(nested);
        }
        Ok(())
    }

    /// Runs Design operations on the board copy; returns the nodes they made.
    fn design(&mut self, ops: Vec<DesignOp>) -> Result<Vec<Id>> {
        let command = DesignCommand::Apply(DesignApply { board: self.board, ops });
        let outcome = crate::design_tree::apply::apply(self.doc.to_mut(), &command, self.palette)
            .map_err(|error| error.0)?;
        Ok(outcome.items)
    }
}

/// Why `nodes` of `frame` can't be precomposed as they are, or `None` when they can (the name aside). The app's
/// Precompose dialog asks before it is confirmed, so a refusal shows with the button disabled.
pub fn precompose_refusal(doc: &Document, frame: Id, nodes: &[Id]) -> Option<String> {
    check(doc, frame, nodes).err()
}

/// What a precompose of some nodes works with, once they are known to be precomposable.
struct Checked {
    /// The frame they sit in.
    parent: Id,
    /// The nodes in layer order.
    nodes: Vec<Id>,
    placement: Placement,
}

/// The checks of a precompose that don't depend on the new frame's name.
fn check(doc: &Document, frame: Id, nodes: &[Id]) -> Result<Checked> {
    if nodes.contains(&frame) {
        return Err("the composition's own frame can't be precomposed; name nodes inside it".into());
    }
    let parent = shared_parent(doc, nodes)?;
    let siblings = siblings_in_order(doc, parent);
    let nodes: Vec<Id> = siblings.iter().copied().filter(|id| nodes.contains(id)).collect();
    let placement = placement(doc, parent, &siblings, &nodes)?;
    Ok(Checked { parent, nodes, placement })
}

/// The one frame every node sits directly in; refused for groups, instances and nodes in different places.
fn shared_parent(doc: &Document, nodes: &[Id]) -> Result<Id> {
    let mut parents = nodes.iter().map(|node| doc.item(*node).and_then(design_tree::tree_parent));
    let first = parents.next().flatten().ok_or("name at least one node inside the frame")?;
    if parents.any(|parent| parent != Some(first)) {
        return Err("precompose sibling nodes (in the same frame); these sit in different places".into());
    }
    let Some(parent) = doc.item(first) else { return Err(format!("node {first} is gone")) };
    // ponytail: groups hold nodes by position with their own box; precompose the group itself until a scene needs
    // its members.
    if !matches!(parent.kind, ItemKind::Frame(_)) {
        return Err("these nodes are in a group; precompose the group, or nodes directly in a frame".into());
    }
    let is_in_instance = matches!(components::role(parent), Some(ComponentRole::Instance(_) | ComponentRole::Part(_)));
    if is_in_instance {
        return Err("nodes inside an instance mirror their main; precompose them in the main component".into());
    }
    Ok(first)
}

/// The nodes directly in `parent`, in layer order (first in auto layout first).
fn siblings_in_order(doc: &Document, parent: Id) -> Vec<Id> {
    doc.items
        .iter()
        .filter(|item| item.parent.is_none() && design_tree::tree_parent(item) == Some(parent))
        .map(|item| item.id)
        .collect()
}

/// How `nodes` (in layer order) sit in `parent`, or why they can't be precomposed as they are.
fn placement(doc: &Document, parent: Id, siblings: &[Id], nodes: &[Id]) -> Result<Placement> {
    let Some(ItemKind::Frame(data)) = doc.item(parent).map(|item| &item.kind) else {
        return Err(format!("node {parent} is not a frame"));
    };
    let child = |id: Id| data.children.get(&id).cloned().unwrap_or_default();
    let index = siblings.iter().position(|id| *id == nodes[0]).unwrap_or(siblings.len());
    let absolute_count = nodes.iter().filter(|node| child(**node).is_absolute).count();
    let Some(layout) = data.layout.as_ref().filter(|_| absolute_count < nodes.len()) else {
        let boxes = nodes.iter().filter_map(|node| doc.item(*node)).map(|item| item.transform.aabb());
        let bounds = boxes.reduce(|all, bounds| Aabb { min: all.min.min(bounds.min), max: all.max.max(bounds.max) });
        let bounds = bounds.ok_or("the nodes are gone")?;
        return Ok(Placement::Free { index, bounds, is_absolute: data.layout.is_some() });
    };
    if absolute_count > 0 {
        return Err("precompose either nodes in the auto layout flow or nodes that ignore it, not both".into());
    }
    match (layout.direction, layout.distribution) {
        (Direction::Wrap | Direction::Grid, _) => {
            // ponytail: a wrap or grid places each child by its own cell; precompose there when a scene needs it.
            return Err("precompose in a wrap or grid layout isn't supported yet".into());
        }
        (_, Distribution::SpaceBetween | Distribution::SpaceAround | Distribution::SpaceEvenly) => {
            return Err("a layout that spreads its children (space between, around or evenly) leaves no fixed place \
                for one instance"
                .into());
        }
        _ => {}
    }
    if nodes.iter().any(|node| is_filling(&child(*node))) {
        return Err("a node fills its frame; give it a fixed or hug size before precomposing".into());
    }
    let flow: Vec<Id> = siblings.iter().copied().filter(|id| !child(*id).is_absolute).collect();
    let start = flow.iter().position(|id| *id == nodes[0]).unwrap_or(0);
    if flow.get(start..start + nodes.len()) != Some(nodes) {
        return Err("precompose nodes next to each other in the auto layout (a run of siblings)".into());
    }
    let cross = match layout.direction {
        Direction::Vertical => layout.align_x,
        _ => layout.align_y,
    };
    Ok(Placement::Flow { index, direction: layout.direction, gap: layout.gap, cross })
}

fn is_filling(child: &ChildLayout) -> bool {
    child.width == Sizing::Fill || child.height == Sizing::Fill
}

fn align(place: Place) -> Align {
    match place {
        Place::Start => Align::Start,
        Place::Center => Align::Center,
        Place::End => Align::End,
    }
}
