//! Components from another page (Design: Assets, a component that lives on another page of the space).
//!
//! Instances follow a main of their own board, so a component of another page is first copied here as a hidden,
//! read-only main (or set, with its variants): a **linked copy** (`crate::components::Linked`). `design_apply`'s
//! `component_link` makes one (before the other operations run, because it needs the other page) and gives it a key;
//! instances are then made from it like from any main. After every command on the source's page
//! ([`propagate_links`]) the copies on the other pages are rebuilt from their source and their instances follow. One
//! command changes both boards, so one undo takes both back.
//!
//! Nested instances inside a copied main are copied too: their mains become linked copies as well.

use super::super::{DesignApply, DesignCommand, DesignOp, Result, Run};
use super::sync::{remap_children, sources};
use crate::command::{Command, CommandError};
use crate::components::{self, ComponentRole, Instance, ItemIndex, Linked, PropertyKind, PropertyValue, Tree};
use crate::components::watch::Dirty;
use crate::design_pages;
use crate::model::{Document, Id, Item, ItemKind, Transform};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Id that no node has (ids start at 1): where a copied instance's main was lost with its page's node.
const NO_NODE: Id = 0;
/// Most components one pass copies, so a loop of mains that nest each other can't run away.
const MAX_COPIED_UNITS: usize = 500;

/// Makes a component of another page of the same Design space available on this page (Design: Assets, a component
/// from another page). It gives `key` to the hidden, read-only copy kept here, so a later operation can make an
/// instance of it: `{"type": "instance", "component": "@key"}`. The copy follows the source after every change to
/// its page. Linking a component again reuses the copy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentLinkOp {
    /// The page the component lives on (`design_pages_read`).
    pub page: BoardId,
    /// The main component or component set on that page. A variant links its whole set; the key names the variant.
    pub node: Id,
    /// A local name for the copy, used as `"@key"` by later operations.
    #[serde(default)]
    pub key: Option<String>,
}

impl Run<'_> {
    /// Gives the key to the copy `prepare_links` made before the operations ran.
    pub(in super::super) fn component_link(&mut self, op: &ComponentLinkOp) -> Result<()> {
        let copy =
            self.doc.items.iter().find(|item| {
                components::linked(item).is_some_and(|link| link.page == op.page && link.source == op.node)
            });
        let Some(copy) = copy.map(|item| item.id) else {
            return Err(format!("component {} of page {} was not linked", op.node, op.page));
        };
        match &op.key {
            Some(key) => self.register(key, copy),
            None => Ok(()),
        }
    }
}

/// Makes the linked copies the command's `component_link` operations ask for. Returns the board as it was, to put
/// back if the command fails later (the operations run on a copy of the board, but these copies are made on it).
pub(crate) fn prepare_links(ws: &mut Workspace, cmd: &Command) -> std::result::Result<Option<Document>, CommandError> {
    let Command::Design(DesignCommand::Apply(DesignApply { board, ops })) = cmd else { return Ok(None) };
    let links: Vec<(usize, &ComponentLinkOp)> = ops
        .iter()
        .enumerate()
        .filter_map(|(index, op)| match op {
            DesignOp::ComponentLink(link) => Some((index, link)),
            _ => None,
        })
        .collect();
    if links.is_empty() {
        return Ok(None);
    }
    let Some(backup) = ws.board(*board).map(|found| found.doc.clone()) else {
        return Err(CommandError(format!("board {board} does not exist")));
    };
    for (index, link) in links {
        if let Err(error) = link_component(ws, *board, link) {
            if let Some(found) = ws.board_mut(*board) {
                found.doc = backup;
            }
            return Err(CommandError(format!("op {index} (component_link {}): {error}", link.node)));
        }
    }
    Ok(Some(backup))
}

fn link_component(ws: &mut Workspace, board: BoardId, link: &ComponentLinkOp) -> Result<()> {
    if link.page == board {
        return Err("that component is on this page: use it directly".into());
    }
    let space = design_pages::space_of(ws, board).ok_or("this board is not a design page")?;
    if design_pages::space_of(ws, link.page) != Some(space) {
        return Err(format!("page {} is not a page of this Design space", link.page));
    }
    let source = &ws.board(link.page).ok_or("the page does not exist")?.doc;
    let node = source.item(link.node).ok_or_else(|| format!("page {} has no node {}", link.page, link.node))?;
    let unit = match node.component.as_ref() {
        Some(ComponentRole::Set(_)) => node.id,
        Some(ComponentRole::Main(_)) => unit_of(source, node.id),
        _ => return Err(format!("node {} is not a main component or a component set", link.node)),
    };
    let mut target = std::mem::take(&mut ws.board_mut(board).ok_or("the board does not exist")?.doc);
    let source = &ws.board(link.page).ok_or("the page does not exist")?.doc;
    let mut mirror = Mirror::new(source, link.page);
    mirror.unit(&mut target, unit, None);
    ws.board_mut(board).ok_or("the board does not exist")?.doc = target;
    Ok(())
}

/// Rebuilds the linked copies of `changed`'s components on the other pages of its space, and what follows them.
/// Called after every board command; nothing to do on a board that has no component.
pub(crate) fn propagate_links(ws: &mut Workspace, changed: BoardId) {
    let has_components = |doc: &Document| {
        doc.items.iter().any(|item| matches!(item.component, Some(ComponentRole::Main(_) | ComponentRole::Set(_))))
    };
    if design_pages::space_of(ws, changed).is_none()
        || !ws.board(changed).is_some_and(|found| has_components(&found.doc))
    {
        return;
    }
    let mut seen: HashSet<BoardId> = HashSet::from([changed]);
    let mut queue = vec![changed];
    while let Some(page) = queue.pop() {
        let others: Vec<BoardId> =
            design_pages::read(ws, page).into_iter().flatten().map(|other| other.board).collect();
        for other in others.into_iter().filter(|other| *other != page) {
            let follows = ws.board(other).is_some_and(|found| {
                found.doc.items.iter().any(|item| components::linked(item).is_some_and(|link| link.page == page))
            });
            if follows {
                refresh_page(ws, other, page);
                if seen.insert(other) {
                    queue.push(other);
                }
            }
        }
    }
}

/// Rebuilds the copies on `board` that mirror components of `page`, then settles the board like a command would.
fn refresh_page(ws: &mut Workspace, board: BoardId, page: BoardId) {
    let palette = crate::variables::Palette::of(ws, board);
    let Some(mut target) = ws.board_mut(board).map(|found| std::mem::take(&mut found.doc)) else { return };
    let laid_out = crate::auto_layout::Before::note(&target);
    let is_changed = match ws.board(page) {
        Some(source) => refresh_copies(&source.doc, page, &mut target),
        None => false,
    };
    if is_changed {
        crate::variables::resolve(&mut target, &palette);
        let mains = target.items.iter().filter(|item| components::linked(item).is_some() && components::is_main(item));
        let dirty = Dirty { mains: mains.map(|item| item.id).collect(), instances: Vec::new() };
        super::sync::sync(&mut target, &dirty);
        laid_out.reflow(&mut target, crate::kinds::frame::Adoption::Explicit);
        super::sync::place_parts(&mut target);
        crate::variables::resolve(&mut target, &palette);
    }
    if let Some(found) = ws.board_mut(board) {
        found.doc = target;
    }
}

/// Rebuilds every linked copy in `target` of a component of `page` (`source`). Whether anything changed.
fn refresh_copies(source: &Document, page: BoardId, target: &mut Document) -> bool {
    // Only the outermost copies: variants are rebuilt with their set, and nested ones with the main that holds them.
    let tree = Tree::of(target);
    let roots: Vec<Id> = target
        .items
        .iter()
        .filter(|item| components::linked(item).is_some_and(|link| link.page == page))
        .filter(|item| !tree.parent.get(&item.id).is_some_and(|parent| is_linked_set(target, *parent)))
        .filter_map(|item| components::linked(item).map(|link| link.source))
        .collect();
    let before = target.items.clone();
    let mut mirror = Mirror::new(source, page);
    for unit in roots {
        mirror.unit(target, unit, None);
    }
    target.items != before
}

fn is_linked_set(doc: &Document, id: Id) -> bool {
    doc.item(id).is_some_and(|item| matches!(&item.component, Some(ComponentRole::Set(set)) if set.linked.is_some()))
}

/// The set a main is a variant of, else the main itself: what is copied to link it.
fn unit_of(source: &Document, main: Id) -> Id {
    let set = source.item(main).and_then(|item| item.frame).and_then(|frame| source.item(frame));
    match set {
        Some(set) if matches!(set.component, Some(ComponentRole::Set(_))) => set.id,
        _ => main,
    }
}

/// Copies components of one page into another document.
struct Mirror<'a> {
    source: &'a Document,
    tree: Tree,
    index: ItemIndex,
    page: BoardId,
    /// Components already copied in this pass (a component nested in two mains is copied once; a loop stops).
    done: HashSet<Id>,
}

impl<'a> Mirror<'a> {
    fn new(source: &'a Document, page: BoardId) -> Mirror<'a> {
        Mirror { source, tree: Tree::of(source), index: ItemIndex::of(source), page, done: HashSet::new() }
    }

    /// The copy of the main or set `source_id` in `target`, made or rebuilt, inside `frame` (a copied set; `None`:
    /// on the page). `None` when it isn't a component or nests too deep.
    fn unit(&mut self, target: &mut Document, source_id: Id, frame: Option<Id>) -> Option<Id> {
        let existing = copy_of(target, self.page, source_id);
        if !self.done.insert(source_id) || self.done.len() > MAX_COPIED_UNITS {
            return existing;
        }
        let source = self.source.item(source_id)?.clone();
        let is_set = match &source.component {
            Some(ComponentRole::Set(_)) => true,
            Some(ComponentRole::Main(_)) => false,
            _ => return None,
        };
        let old_ids = existing
            .and_then(|id| target.item(id))
            .and_then(components::linked)
            .map(|link| link.ids.clone())
            .unwrap_or_default();
        let local = existing.unwrap_or_else(|| target.alloc_id());
        let mut ids = BTreeMap::new();
        let mut block: Vec<Item> = Vec::new();
        if is_set {
            if existing.is_none() {
                // The set first, so its variants come after it in the layer order.
                let root = self.root_copy(target, &source, local, frame, &ids);
                place(target, root, Vec::new());
            }
            for variant in self.tree.children_of(source_id).to_vec() {
                if let Some(copy) = self.unit(target, variant, Some(local)) {
                    ids.insert(variant, copy);
                }
            }
            let kept: HashSet<Id> = ids.values().copied().collect();
            let stale: Vec<Id> = old_ids.values().copied().filter(|old| !kept.contains(old)).collect();
            remove_with_content(target, &stale);
        } else {
            block = self.copy_nodes(target, source_id, local, &old_ids, &mut ids);
            remove_with_content(target, &old_content(target, local));
        }
        let root = self.root_copy(target, &source, local, frame, &ids);
        place(target, root, block);
        Some(local)
    }

    /// The nodes of main `main` as items of `target`, with the ids they had before when known.
    fn copy_nodes(
        &mut self,
        target: &mut Document,
        main: Id,
        local_main: Id,
        old_ids: &BTreeMap<Id, Id>,
        ids: &mut BTreeMap<Id, Id>,
    ) -> Vec<Item> {
        let document = self.source;
        let nodes = sources(document, &self.tree, &self.index, main);
        for node in &nodes {
            let id = old_ids.get(node).copied().unwrap_or_else(|| target.alloc_id());
            ids.insert(*node, id);
        }
        let mirror_of: HashMap<Id, Id> = ids.iter().map(|(from, to)| (*from, *to)).collect();
        let remap = |parent: Option<Id>| -> Option<Id> {
            let parent = parent?;
            if parent == main { Some(local_main) } else { mirror_of.get(&parent).copied() }
        };
        let mut block = Vec::with_capacity(nodes.len());
        for node in nodes {
            let Some(source) = document.item(node) else { continue };
            let mut item = source.clone();
            item.id = ids[&node];
            item.frame = remap(source.frame);
            item.group = remap(source.group);
            item.parent = None;
            item.created = None;
            item.edited = None;
            item.synced = None;
            remap_children(&mut item.kind, &mirror_of, main, local_main);
            if let Some(ComponentRole::Instance(inner)) = &source.component {
                let inner = self.nested(target, inner);
                item.component = Some(ComponentRole::Instance(Box::new(inner)));
            } else {
                item.component = None;
            }
            block.push(item);
        }
        block
    }

    /// A nested instance as it stands in a copy: its main (and the mains of its values) are linked copies.
    fn nested(&mut self, target: &mut Document, inner: &Instance) -> Instance {
        let mut copy = inner.clone();
        copy.source = None;
        // ponytail: what the source main changed inside this nested instance's parts is not copied (a linked copy
        // starts from the nested component's own look); carry the parts with their sources remapped when needed.
        copy.overridden.clear();
        copy.needs_placing = false;
        copy.main = self.main_copy(target, inner.main);
        for value in copy.properties.values_mut() {
            self.remap_value(target, value);
        }
        copy
    }

    fn remap_value(&mut self, target: &mut Document, value: &mut PropertyValue) {
        if let PropertyValue::Component(main) = value {
            *main = self.main_copy(target, *main);
        }
    }

    /// The linked copy of a main of the page (its set is copied with it), or [`NO_NODE`] when it isn't one.
    fn main_copy(&mut self, target: &mut Document, main: Id) -> Id {
        self.unit(target, unit_of(self.source, main), None);
        copy_of(target, self.page, main).unwrap_or(NO_NODE)
    }

    /// The copy's own item: what the source looks like, hidden when it stands on the page by itself.
    fn root_copy(
        &mut self,
        target: &mut Document,
        source: &Item,
        local: Id,
        frame: Option<Id>,
        ids: &BTreeMap<Id, Id>,
    ) -> Item {
        let mut root = match target.item(local) {
            Some(existing) => existing.clone(),
            None => Item::new(
                local,
                source.name.clone(),
                source.kind.clone(),
                Transform::new(source.transform.pos, source.transform.size),
            ),
        };
        let mirror_of: HashMap<Id, Id> = ids.iter().map(|(from, to)| (*from, *to)).collect();
        root.name = source.name.clone();
        root.key = source.key.clone();
        root.kind = source.kind.clone();
        remap_children(&mut root.kind, &mirror_of, source.id, local);
        if let ItemKind::Frame(data) = &mut root.kind {
            data.is_cover = false;
        }
        root.style = source.style.clone();
        root.tokens = source.tokens.clone();
        root.paint = source.paint.clone();
        root.typeface = source.typeface.clone();
        root.transform.pos = source.transform.pos;
        root.transform.size = source.transform.size;
        root.transform.opacity = source.transform.opacity;
        root.frame = frame;
        root.group = None;
        root.is_hidden = frame.is_none() || source.is_hidden;
        root.component = Some(self.role_copy(target, source, ids));
        root
    }

    fn role_copy(&mut self, target: &mut Document, source: &Item, ids: &BTreeMap<Id, Id>) -> ComponentRole {
        let link = Linked { page: self.page, source: source.id, ids: ids.clone() };
        match source.component.as_ref() {
            Some(ComponentRole::Set(set)) => {
                let mut set = set.clone();
                self.remap_definitions(target, &mut set.properties);
                set.linked = Some(link);
                ComponentRole::Set(set)
            }
            Some(ComponentRole::Main(main)) => {
                let mut main = main.clone();
                self.remap_definitions(target, &mut main.properties);
                main.linked = Some(link);
                ComponentRole::Main(main)
            }
            _ => unreachable!("only mains and sets are copied"),
        }
    }

    fn remap_definitions(&mut self, target: &mut Document, definitions: &mut [components::ComponentProperty]) {
        for definition in definitions.iter_mut().filter(|definition| definition.kind == PropertyKind::InstanceSwap) {
            self.remap_value(target, &mut definition.default);
        }
    }
}

/// Puts the rebuilt copy in `target`: its root in the old one's place (else last), then its nodes right after it.
fn place(target: &mut Document, root: Item, block: Vec<Item>) {
    let id = root.id;
    let Some(index) = target.items.iter().position(|item| item.id == id) else {
        target.items.push(root);
        target.items.extend(block);
        return;
    };
    target.items[index] = root;
    let tail = target.items.split_off(index + 1);
    target.items.extend(block);
    target.items.extend(tail);
}

/// What is below a copied main now: its mirrored nodes and the parts its nested instances were rebuilt with.
fn old_content(target: &Document, root: Id) -> Vec<Id> {
    if target.item(root).is_none() {
        return Vec::new();
    }
    Tree::of(target).descendants(root)
}

/// Removes the nodes and everything below them.
fn remove_with_content(target: &mut Document, roots: &[Id]) {
    if roots.is_empty() {
        return;
    }
    let tree = Tree::of(target);
    let mut gone: HashSet<Id> = roots.iter().copied().collect();
    for root in roots {
        gone.extend(tree.descendants(*root));
    }
    target.items.retain(|item| !gone.contains(&item.id));
}

/// The copy of the component `source` of `page` in `doc`.
fn copy_of(doc: &Document, page: BoardId, source: Id) -> Option<Id> {
    doc.items
        .iter()
        .find(|item| components::linked(item).is_some_and(|link| link.page == page && link.source == source))
        .map(|item| item.id)
}
