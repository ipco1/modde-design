//! Applying an import (`PagesCommand::Import`): one Design page per file page, built with `design_apply`.
//!
//! The pages are made first (an empty target page takes the first one), then each page's nodes go in with
//! `Command::Design`, in batches that respect the limits of one call. Pages that hold components go first, so a
//! later page's instances can link to them (`component_link`); an instance whose main isn't anywhere in the file
//! becomes an empty frame. Then the fixups run: rectangles standing for pen paths become the paths, and rotated
//! layers are turned. If a batch is refused, its layers are tried one at a time, and a layer that still fails is
//! tried again with its components and instances turned into plain frames, then dropped and counted. If anything
//! fails past that, the pages made so far are deleted and the target page is put back, so nothing is half imported.

use super::build::{Notes, page_name};
use super::{DesignImport, Fixup, ImportedPage, MAX_NODES, MAX_PAGES};
use crate::author::Stamp;
use crate::command::{self, Command, CommandError, Outcome};
use crate::components::ComponentRole;
use crate::design_pages::{self, CreatePage, PagesCommand, RenamePage};
use crate::design_tree::apply::{ComponentLinkOp, ComponentSpec, InsertOp, MAX_NEW_NODES, MAX_OPS};
use crate::design_tree::spec::ColorValue;
use crate::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef, NodeSpec, NodeType};
use crate::model::{Id, ItemKind, Rgba};
use crate::workspace::{BoardId, Workspace};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Most top-level layers in one `design_apply` call, leaving room for the component links the call also carries.
const MAX_BATCH_LAYERS: usize = MAX_OPS / 2;

/// Where a component made by this import lives: its key to the page and the node.
type Registry = HashMap<String, (BoardId, Id)>;

/// Applies `import`; see the module docs. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, import: &DesignImport, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let space = design_pages::space_of(ws, import.board)
        .ok_or_else(|| CommandError(format!("board {} is not a design page", import.board)))?;
    check_size(import)?;
    // An empty page takes the first page of the file, instead of staying empty beside it.
    let reuses_target = ws.board(import.board).is_some_and(|board| board.doc.items.is_empty());
    let backup = if reuses_target { ws.board(import.board).cloned() } else { None };
    let mut created = Vec::new();
    let result = place_all(ws, import, space, reuses_target, stamp, &mut created);
    if result.is_err() {
        for board in created.iter().rev() {
            ws.delete(*board);
        }
        if let Some(board) = backup {
            ws.boards.insert(import.board, board);
        }
    }
    result
}

fn check_size(import: &DesignImport) -> Result<(), CommandError> {
    if import.pages.is_empty() {
        return Err(CommandError("the import has no pages".into()));
    }
    if import.pages.len() > MAX_PAGES {
        return Err(CommandError(format!("an import makes at most {MAX_PAGES} pages")));
    }
    let nodes: usize = import.pages.iter().map(|page| count_nodes(&page.nodes)).sum();
    if nodes > MAX_NODES {
        return Err(CommandError(format!("an import makes at most {MAX_NODES} layers")));
    }
    Ok(())
}

fn place_all(
    ws: &mut Workspace, import: &DesignImport, space: BoardId, reuses_target: bool, stamp: &Stamp,
    created: &mut Vec<BoardId>,
) -> Result<Outcome, CommandError> {
    let mut boards = Vec::with_capacity(import.pages.len());
    for (index, page) in import.pages.iter().enumerate() {
        let name = page_name(&page.name, index);
        if index == 0 && reuses_target {
            design_pages::apply(ws, &PagesCommand::Rename(RenamePage { board: import.board, name }))?;
            boards.push(import.board);
            continue;
        }
        let made = design_pages::apply(ws, &PagesCommand::Create(CreatePage { board: space, name: Some(name) }))?;
        let board = made.boards.first().copied().ok_or_else(|| CommandError("a page was not made".into()))?;
        created.push(board);
        boards.push(board);
    }
    // Pages with components first, so the instances of the others can link to them.
    let mut order: Vec<usize> = (0..import.pages.len()).collect();
    order.sort_by_key(|index| !holds_component(&import.pages[*index].nodes));
    let mut registry = Registry::new();
    let mut notes = Notes::default();
    for index in order {
        place_page(ws, stamp, boards[index], &import.pages[index], &mut registry, &mut notes);
    }
    let layers: usize = import.pages.iter().map(|page| count_nodes(&page.nodes)).sum();
    let mut lines =
        vec![format!("imported {} pages and {layers} layers from a {} file", boards.len(), import.format.label())];
    lines.extend(import.dropped.iter().cloned());
    lines.extend(notes.lines());
    Ok(Outcome { boards, notes: lines, ..Outcome::default() })
}

fn place_page(
    ws: &mut Workspace, stamp: &Stamp, board: BoardId, page: &ImportedPage, registry: &mut Registry,
    notes: &mut Notes,
) {
    let mut layers = page.nodes.clone();
    // Components first, for the instances after them in the same call.
    layers.sort_by_key(|layer| !holds_component(std::slice::from_ref(layer)));
    for batch in batches(layers) {
        if try_place(ws, stamp, board, &batch, page, registry, notes).is_ok() {
            continue;
        }
        for layer in &batch {
            place_alone(ws, stamp, board, layer, page, registry, notes);
        }
    }
}

/// One layer by itself, after its batch was refused: as it is, then with components and instances as plain
/// frames, then dropped and counted.
fn place_alone(
    ws: &mut Workspace, stamp: &Stamp, board: BoardId, layer: &NodeSpec, page: &ImportedPage,
    registry: &mut Registry, notes: &mut Notes,
) {
    let one = std::slice::from_ref(layer);
    let Err(first) = try_place(ws, stamp, board, one, page, registry, notes) else { return };
    let mut plain = layer.clone();
    demote_components(&mut plain);
    match try_place(ws, stamp, board, std::slice::from_ref(&plain), page, registry, notes) {
        Ok(()) => notes.add(&format!("components that could not be made, kept as plain frames ({})", first.0)),
        Err(error) => notes.add(&format!("layers refused by Design ({})", error.0)),
    }
}

/// Splits layers into batches that fit one `design_apply` call.
fn batches(layers: Vec<NodeSpec>) -> Vec<Vec<NodeSpec>> {
    let mut batches = Vec::new();
    let mut current: Vec<NodeSpec> = Vec::new();
    let mut nodes = 0usize;
    for layer in layers {
        let size = count_nodes(std::slice::from_ref(&layer));
        if !current.is_empty() && (nodes + size > MAX_NEW_NODES || current.len() >= MAX_BATCH_LAYERS) {
            batches.push(std::mem::take(&mut current));
            nodes = 0;
        }
        nodes += size;
        current.push(layer);
    }
    if !current.is_empty() {
        batches.push(current);
    }
    batches
}

/// Builds `layers` on `board` in one `design_apply` call and runs their fixups. On error the board is as it was.
fn try_place(
    ws: &mut Workspace, stamp: &Stamp, board: BoardId, layers: &[NodeSpec], page: &ImportedPage,
    registry: &mut Registry, notes: &mut Notes,
) -> Result<(), CommandError> {
    let mut layers = layers.to_vec();
    let defined = component_keys(&layers);
    let mut links = BTreeMap::new();
    let mut emptied = 0usize;
    for layer in &mut layers {
        emptied += resolve_instances(layer, board, registry, &defined, &mut links);
    }
    let mut ops: Vec<DesignOp> = links
        .iter()
        .map(|(key, (source, node))| {
            DesignOp::ComponentLink(ComponentLinkOp { page: *source, node: *node, key: Some(key.clone()) })
        })
        .collect();
    ops.extend(
        layers
            .into_iter()
            .map(|node| DesignOp::Insert(InsertOp { parent: None, index: None, node })),
    );
    let command = Command::Design(DesignCommand::Apply(DesignApply { board, ops }));
    let names = command::apply(ws, &command, stamp)?.names;
    notes.add_many("instances of components that are not in the file (empty frames)", emptied);
    for (key, id) in &names {
        if defined.contains(key) {
            registry.insert(key.clone(), (board, *id));
        }
    }
    let fixes: Vec<(Id, &Fixup)> = names
        .iter()
        .filter_map(|(key, id)| {
            // Keys inside a component are scoped with the component's key: `sym-1/fx-3`.
            let local = key.rsplit('/').next().unwrap_or(key);
            page.fixups.get(local).map(|fixup| (*id, fixup))
        })
        .collect();
    apply_fixups(ws, board, &fixes);
    Ok(())
}

/// Points the instances in `layer` at their mains: by id when the main is on this page already, by a link when it
/// is on another, by key when the same call makes it. An instance with no main anywhere becomes an empty frame.
/// Returns how many did.
fn resolve_instances(
    layer: &mut NodeSpec, board: BoardId, registry: &Registry, defined: &HashSet<String>,
    links: &mut BTreeMap<String, (BoardId, Id)>,
) -> usize {
    let mut emptied = 0;
    if layer.node_type == NodeType::Instance {
        let key = match &layer.component.component {
            Some(NodeRef::Key(key)) => Some(key.trim_start_matches('@').to_owned()),
            Some(NodeRef::Id(_)) | None => None,
        };
        // `design_apply` reads a key made in the same call as `@key` (a bare word is a path of layer names).
        if let Some(key) = &key
            && defined.contains(key)
        {
            layer.component.component = Some(NodeRef::Key(format!("@{key}")));
        }
        if let Some(key) = key.filter(|key| !defined.contains(key)) {
            match registry.get(&key) {
                Some((source, node)) if *source == board => layer.component.component = Some(NodeRef::Id(*node)),
                Some((source, node)) => {
                    layer.component.component = Some(NodeRef::Key(format!("@{key}")));
                    links.insert(key, (*source, *node));
                }
                None => {
                    make_frame(layer);
                    emptied += 1;
                }
            }
        }
    }
    for child in &mut layer.children {
        emptied += resolve_instances(child, board, registry, defined, links);
    }
    emptied
}

/// An instance as an empty, unfilled frame of its size.
fn make_frame(layer: &mut NodeSpec) {
    layer.node_type = NodeType::Frame;
    layer.component = ComponentSpec::default();
    if layer.props.fill.is_none() {
        layer.props.fill = Some(ColorValue::Rgba(Rgba::TRANSPARENT.0));
    }
}

/// Components, component sets and instances as plain frames, everywhere in `layer`.
fn demote_components(layer: &mut NodeSpec) {
    match layer.node_type {
        NodeType::Instance => make_frame(layer),
        NodeType::Component | NodeType::ComponentSet => {
            layer.node_type = NodeType::Frame;
            layer.component = ComponentSpec::default();
            layer.key = None;
        }
        NodeType::Frame
        | NodeType::Section
        | NodeType::Slice
        | NodeType::Text
        | NodeType::Rect
        | NodeType::Ellipse
        | NodeType::Polygon
        | NodeType::Path
        | NodeType::Image
        | NodeType::Icon
        | NodeType::Group
        | NodeType::Other => {}
    }
    for child in &mut layer.children {
        demote_components(child);
    }
}

/// The paths and angles `design_apply` can't insert, done to the nodes it made.
fn apply_fixups(ws: &mut Workspace, board: BoardId, fixes: &[(Id, &Fixup)]) {
    let Some(target) = ws.board_mut(board) else { return };
    let doc = &mut target.doc;
    let mut changed: HashMap<Id, (ItemKind, f32)> = HashMap::new();
    for (id, fixup) in fixes {
        let Some(item) = doc.item_mut(*id) else { continue };
        // The key only named the node for this call.
        item.key = None;
        if let Some(path) = &fixup.path {
            item.kind = ItemKind::Path { points: path.points.clone(), closed: path.closed };
        }
        if let Some(degrees) = fixup.rotation_degrees {
            item.transform.rotation = degrees.to_radians();
        }
        changed.insert(*id, (item.kind.clone(), item.transform.rotation));
    }
    // An instance made in the same call already holds copies of its main's parts as they were.
    for item in &mut doc.items {
        let source = match &item.component {
            Some(ComponentRole::Part(part)) => Some(part.source),
            _ => None,
        };
        let Some((kind, rotation)) = source.and_then(|source| changed.get(&source)) else { continue };
        item.kind = kind.clone();
        item.transform.rotation = *rotation;
        item.key = None;
    }
}

fn count_nodes(layers: &[NodeSpec]) -> usize {
    layers.iter().map(|layer| 1 + count_nodes(&layer.children)).sum()
}

/// Whether any of `layers` is, or holds, a component.
fn holds_component(layers: &[NodeSpec]) -> bool {
    layers.iter().any(|layer| {
        matches!(layer.node_type, NodeType::Component | NodeType::ComponentSet) || holds_component(&layer.children)
    })
}

/// The keys of the components in `layers`, at any depth.
fn component_keys(layers: &[NodeSpec]) -> HashSet<String> {
    let mut keys = HashSet::new();
    collect_component_keys(layers, &mut keys);
    keys
}

fn collect_component_keys(layers: &[NodeSpec], keys: &mut HashSet<String>) {
    for layer in layers {
        if layer.node_type == NodeType::Component
            && let Some(key) = &layer.key
        {
            keys.insert(key.clone());
        }
        collect_component_keys(&layer.children, keys);
    }
}
