//! Free walls (DR7.1): titled areas of a Draft board that group what is placed inside them and move it as one.
//! Inside, items sit wherever the user puts them, unlike our stacking `Wall` (the spec's Column, DR7.2).
//!
//! **Naming:** the spec calls this a Wall and calls our stacking wall a Column. Renaming `ItemKind::Wall` would
//! touch every file, so the free one is `ItemKind::FreeWall` and the stacking one keeps its name until the owner
//! settles the naming decision in `docs/TODO.md`.
//!
//! **Containment is geometric**, as for Design frames (`kinds/frame.rs`), so no other command keeps a parent field
//! up to date: an item belongs to the smallest expanded free wall whose box holds the item's centre. A free wall
//! belongs to the smallest bigger one that holds its centre, which is how walls nest (DR7.1.2). Cards stacked in a
//! column belong to their column; the column itself can sit in a free wall.
//!
//! **Draw order:** free walls and zone frames (`kinds/zone.rs`) are areas, so they always sit at the back of the
//! board, the biggest first. [`settle_order`] restores that after every board command, so a wall created on top or
//! grown past its neighbour goes back behind the cards.
//!
//! **Collapse** (DR7.1.3) shrinks the wall to its header, hides what it holds (`is_hidden`) and lists those items in
//! [`Collapsed::items`], which is the wall's content while it is collapsed. Expanding brings back the height and
//! shows the listed items. Items hidden before the collapse (a hidden drawing) stay hidden.
//!
//! Moving a free wall moves its content: [`Contents::before`] notes where everything was before a board command and
//! [`Contents::follow`] moves what the command left in place by the delta of its nearest wall that moved. A wall
//! that changed size doesn't drag its content. Items the command moved itself move once.

use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Height of a free wall's header row: the title and its highlight (world units). A collapsed wall is this tall.
pub const HEADER: f32 = 48.0;
/// Room left around a selection wrapped in a new free wall, below the header and on the other sides (world units).
pub const WRAP_MARGIN: f32 = 24.0;
/// Size of an empty free wall created without one (world units).
pub const DEFAULT_SIZE: V2 = v2(640.0, 480.0);
/// The fill of a free wall with no theme. The app paints it in the theme's wall colour, as for columns.
pub const DEFAULT_FILL: Rgba = Rgba::rgb(244, 244, 245);
/// The fill a note gets back when a theme is reset (the note's default white).
const NOTE_DEFAULT_FILL: Rgba = Rgba::rgb(255, 255, 255);

/// A free wall's own data. Its size, fill and position are the item's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FreeWall {
    #[serde(default)]
    pub title: String,
    /// How the header is highlighted (DR7.1.5).
    #[serde(default)]
    pub header: HeaderStyle,
    /// The header's colour, set by a theme. `None`: the app's accent for the bar, the wall's own fill otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_color: Option<Rgba>,
    /// Set while the wall is collapsed to its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed: Option<Collapsed>,
}

/// What a collapsed wall needs to expand again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Collapsed {
    /// The wall's height before it collapsed (world units).
    pub height: f32,
    /// The items the collapse hid, at any depth: the wall's content while it is collapsed.
    pub items: Vec<Id>,
}

/// How a free wall's header is highlighted (DR7.1.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HeaderStyle {
    /// A short vertical bar before the title (Storyflow's walls).
    #[default]
    Bar,
    /// A line under the whole header.
    Underline,
    /// The whole header row filled with the header colour.
    Filled,
    /// The title alone.
    Plain,
}

/// A set of colours for a wall, its header and the notes inside it at once (DR7.1.4).
// ponytail: six invented themes (colours picked by the agent, Halloween in the content); the owner may swap them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WallTheme {
    Pumpkin,
    Moss,
    Midnight,
    Bone,
    Blood,
    Fog,
}

/// The three colours of a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeColors {
    pub background: Rgba,
    pub header: Rgba,
    pub note: Rgba,
}

impl WallTheme {
    /// Every theme, in the order the app offers them.
    pub const ALL: [WallTheme; 6] =
        [WallTheme::Pumpkin, WallTheme::Moss, WallTheme::Midnight, WallTheme::Bone, WallTheme::Blood, WallTheme::Fog];

    pub fn label(self) -> &'static str {
        match self {
            WallTheme::Pumpkin => "Pumpkin",
            WallTheme::Moss => "Moss",
            WallTheme::Midnight => "Midnight",
            WallTheme::Bone => "Bone",
            WallTheme::Blood => "Blood",
            WallTheme::Fog => "Fog",
        }
    }

    pub fn colors(self) -> ThemeColors {
        let (background, header, note) = match self {
            WallTheme::Pumpkin => (Rgba::rgb(255, 237, 213), Rgba::rgb(234, 88, 12), Rgba::rgb(255, 247, 237)),
            WallTheme::Moss => (Rgba::rgb(220, 252, 231), Rgba::rgb(22, 163, 74), Rgba::rgb(240, 253, 244)),
            WallTheme::Midnight => (Rgba::rgb(224, 231, 255), Rgba::rgb(67, 56, 202), Rgba::rgb(238, 242, 255)),
            WallTheme::Bone => (Rgba::rgb(245, 245, 220), Rgba::rgb(120, 113, 108), Rgba::rgb(250, 250, 240)),
            WallTheme::Blood => (Rgba::rgb(254, 226, 226), Rgba::rgb(185, 28, 28), Rgba::rgb(254, 242, 242)),
            WallTheme::Fog => (Rgba::rgb(241, 245, 249), Rgba::rgb(100, 116, 139), Rgba::rgb(248, 250, 252)),
        };
        ThemeColors { background, header, note }
    }
}

/// Edits free walls. Serialized as `{"type": "free_wall", "op": "create", ...}`; the MCP tool is `free_wall_<op>`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FreeWallCommand {
    Create(FreeWallCreate),
    Collapse(FreeWallCollapse),
    Update(FreeWallUpdate),
    Theme(FreeWallThemeApply),
}

impl FreeWallCommand {
    pub fn board(&self) -> BoardId {
        match self {
            FreeWallCommand::Create(create) => create.board,
            FreeWallCommand::Collapse(collapse) => collapse.board,
            FreeWallCommand::Update(update) => update.board,
            FreeWallCommand::Theme(theme) => theme.board,
        }
    }

    /// The items whose look or place the command changes (stamped `edited`).
    pub fn edited_items(&self) -> Vec<Id> {
        match self {
            FreeWallCommand::Create(_) => Vec::new(),
            FreeWallCommand::Collapse(collapse) => vec![collapse.item],
            FreeWallCommand::Update(update) => vec![update.item],
            FreeWallCommand::Theme(theme) => theme.walls.clone(),
        }
    }
}

/// Creates a free wall (toolbar More › Free wall, canvas menu "Free wall", item menu "Group in a free wall"): empty
/// at `pos` with `size`, or around `items` with a margin, so they are inside it. Returns the new wall.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FreeWallCreate {
    pub board: BoardId,
    #[serde(default)]
    pub title: Option<String>,
    /// Wrap these items. Cards stacked in a column bring their column. Empty: an empty wall at `pos`.
    #[serde(default)]
    pub items: Vec<Id>,
    /// Centre of an empty wall. Default: right of the existing content.
    #[serde(default)]
    pub pos: Option<V2>,
    /// Size of an empty wall. Default 640×480.
    #[serde(default)]
    pub size: Option<V2>,
}

/// Collapses a free wall to its title, hiding what it holds, or expands it again (the chevron in its header).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FreeWallCollapse {
    pub board: BoardId,
    pub item: Id,
    pub is_collapsed: bool,
}

/// Changes a free wall's header highlight (item menu Free wall › Header). Rename it with `item_update` `title`,
/// recolour it with `free_wall_theme` or `item_style`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FreeWallUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub header: Option<HeaderStyle>,
}

/// Applies a colour theme to free walls at once: the wall's background, its header and the notes inside it
/// (item menu Free wall › Theme). `theme: null` resets them to the default look.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FreeWallThemeApply {
    pub board: BoardId,
    /// One or more free walls.
    pub walls: Vec<Id>,
    /// `null` resets the walls (and their notes) to the default colours.
    #[serde(default)]
    pub theme: Option<WallTheme>,
    /// Recolour only the notes inside, leaving the walls as they are.
    #[serde(default)]
    pub recolors_only_notes: bool,
}

/// Whether the item is a free wall.
pub fn is_free_wall(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::FreeWall(_))
}

/// Whether the item is an area that lives at the back of the board: a free wall or a zone frame.
pub fn is_area(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::FreeWall(_) | ItemKind::Zone(_))
}

pub(crate) fn apply(doc: &mut Document, cmd: &FreeWallCommand) -> Result<Outcome, CommandError> {
    match cmd {
        FreeWallCommand::Create(create) => self::create(doc, create),
        FreeWallCommand::Collapse(collapse) => set_collapsed(doc, collapse.item, collapse.is_collapsed),
        FreeWallCommand::Update(update) => {
            let wall = free_wall_mut(doc, update.item)?;
            crate::patch::set(&mut wall.header, &update.header);
            Ok(Outcome::default())
        }
        FreeWallCommand::Theme(theme) => apply_theme(doc, theme),
    }
}

fn free_wall_mut(doc: &mut Document, item: Id) -> Result<&mut FreeWall, CommandError> {
    match super::kind_mut(doc, item)? {
        ItemKind::FreeWall(wall) => Ok(wall),
        other => Err(super::wrong_kind(item, "free wall", other)),
    }
}

fn create(doc: &mut Document, create: &FreeWallCreate) -> Result<Outcome, CommandError> {
    let (pos, size) = if create.items.is_empty() {
        let size = create.size.unwrap_or(DEFAULT_SIZE);
        if !(size.x > 0.0 && size.y > 0.0 && size.x.is_finite() && size.y.is_finite()) {
            return Err(CommandError("size must be positive".into()));
        }
        let pos = create.pos.unwrap_or_else(|| crate::command::free_spot(doc) + size * 0.5);
        if !(pos.x.is_finite() && pos.y.is_finite()) {
            return Err(CommandError("pos must be finite".into()));
        }
        (pos, size)
    } else {
        let bounds = wrapped_bounds(doc, &create.items)?;
        let min = bounds.min - v2(WRAP_MARGIN, WRAP_MARGIN + HEADER);
        let max = bounds.max + v2(WRAP_MARGIN, WRAP_MARGIN);
        ((min + max) * 0.5, max - min)
    };
    let title = create.title.clone().unwrap_or_default();
    let kind = ItemKind::FreeWall(FreeWall { title, ..FreeWall::default() });
    let id = doc.add_item(kind, pos, size);
    settle_order(doc);
    Ok(Outcome { items: vec![id], ..Default::default() })
}

/// The bounds of the items to wrap; a card in a column counts as its column.
fn wrapped_bounds(doc: &Document, items: &[Id]) -> Result<Aabb, CommandError> {
    let mut bounds: Option<Aabb> = None;
    for id in items {
        let Some(item) = doc.item(*id) else {
            return Err(CommandError(format!("item {id} does not exist on this board")));
        };
        let outer = item.parent.and_then(|column| doc.item(column)).unwrap_or(item);
        let item_bounds = outer.transform.aabb();
        bounds = Some(match bounds {
            Some(total) => Aabb { min: total.min.min(item_bounds.min), max: total.max.max(item_bounds.max) },
            None => item_bounds,
        });
    }
    bounds.ok_or_else(|| CommandError("nothing to wrap".into()))
}

fn set_collapsed(doc: &mut Document, wall_id: Id, is_collapsed: bool) -> Result<Outcome, CommandError> {
    let is_now_collapsed = free_wall_mut(doc, wall_id)?.collapsed.is_some();
    if is_now_collapsed == is_collapsed {
        return Ok(Outcome::default());
    }
    if is_collapsed {
        let parents = parents(doc);
        let hidden: Vec<Id> = descendants(doc, &parents, wall_id)
            .into_iter()
            .filter(|id| doc.item(*id).is_some_and(|item| !item.is_hidden))
            .collect();
        for id in &hidden {
            if let Some(item) = doc.item_mut(*id) {
                item.is_hidden = true;
            }
        }
        let wall = doc.item_mut(wall_id).expect("checked above");
        let height = wall.transform.size.y;
        let top = wall.transform.pos.y - height * 0.5;
        wall.transform.size.y = HEADER;
        wall.transform.pos.y = top + HEADER * 0.5;
        if let ItemKind::FreeWall(data) = &mut wall.kind {
            data.collapsed = Some(Collapsed { height, items: hidden });
        }
    } else {
        let wall = doc.item_mut(wall_id).expect("checked above");
        let ItemKind::FreeWall(data) = &mut wall.kind else { unreachable!("checked above") };
        let Some(collapsed) = data.collapsed.take() else { return Ok(Outcome::default()) };
        let top = wall.transform.pos.y - wall.transform.size.y * 0.5;
        let height = collapsed.height.max(HEADER);
        wall.transform.size.y = height;
        wall.transform.pos.y = top + height * 0.5;
        for id in &collapsed.items {
            if let Some(item) = doc.item_mut(*id) {
                item.is_hidden = false;
            }
        }
    }
    Ok(Outcome::default())
}

/// Expands the collapsed free walls among `items`, so deleting or moving them doesn't leave their content hidden.
pub(crate) fn expand_all(doc: &mut Document, items: &[Id]) {
    for id in items {
        let is_collapsed_wall = |item: &Item| matches!(&item.kind, ItemKind::FreeWall(wall) if wall.collapsed.is_some());
        let is_collapsed = doc.item(*id).is_some_and(is_collapsed_wall);
        if is_collapsed {
            // The wall exists and is a free wall, so this can't fail.
            let _ = set_collapsed(doc, *id, false);
        }
    }
}

fn apply_theme(doc: &mut Document, apply: &FreeWallThemeApply) -> Result<Outcome, CommandError> {
    for id in &apply.walls {
        free_wall_mut(doc, *id)?;
    }
    let colors = apply.theme.map(WallTheme::colors);
    let parents = parents(doc);
    let mut notes: HashSet<Id> = HashSet::new();
    for wall in &apply.walls {
        for id in descendants(doc, &parents, *wall) {
            if doc.item(id).is_some_and(|item| matches!(item.kind, ItemKind::Note { .. })) {
                notes.insert(id);
            }
        }
    }
    for item in doc.items.iter_mut() {
        if notes.contains(&item.id) {
            item.style.fill = colors.map_or(NOTE_DEFAULT_FILL, |colors| colors.note);
        }
        if apply.recolors_only_notes || !apply.walls.contains(&item.id) {
            continue;
        }
        item.style.fill = colors.map_or(DEFAULT_FILL, |colors| colors.background);
        if let ItemKind::FreeWall(wall) = &mut item.kind {
            wall.header_color = colors.map(|colors| colors.header);
        }
    }
    Ok(Outcome::default())
}

/// The free wall each item is directly inside (see the module doc), for every item inside one. Empty when the
/// board has no free wall. Costs one pass over the items per free wall.
pub fn parents(doc: &Document) -> HashMap<Id, Id> {
    let mut parents = HashMap::new();
    let walls: Vec<(Id, Aabb, f32, Option<&Collapsed>)> = doc
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::FreeWall(wall) => {
                let bounds = item.transform.aabb();
                Some((item.id, bounds, area(&bounds), wall.collapsed.as_ref()))
            }
            _ => None,
        })
        .collect();
    if walls.is_empty() {
        return parents;
    }
    let mut held_by_collapse: HashSet<Id> = HashSet::new();
    for (wall, _, _, collapsed) in &walls {
        for id in collapsed.iter().flat_map(|collapsed| &collapsed.items) {
            parents.insert(*id, *wall);
            held_by_collapse.insert(*id);
        }
    }
    for item in &doc.items {
        if item.parent.is_some() || held_by_collapse.contains(&item.id) {
            continue;
        }
        let bounds = item.transform.aabb();
        let center = (bounds.min + bounds.max) * 0.5;
        let own_area = if is_free_wall(&item.kind) { Some(area(&bounds)) } else { None };
        let holder = walls
            .iter()
            .filter(|(wall, wall_bounds, wall_area, collapsed)| {
                let is_bigger = own_area.is_none_or(|own| *wall_area > own);
                *wall != item.id && collapsed.is_none() && is_bigger && wall_bounds.contains(center)
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((wall, ..)) = holder {
            parents.insert(item.id, *wall);
        }
    }
    parents
}

fn area(bounds: &Aabb) -> f32 {
    (bounds.max.x - bounds.min.x) * (bounds.max.y - bounds.min.y)
}

/// Whether `item` is inside `wall`, directly or through walls nested in it.
pub fn is_inside(parents: &HashMap<Id, Id>, item: Id, wall: Id) -> bool {
    let mut current = item;
    // A corrupt file could make a loop; a chain is never longer than the map.
    for _ in 0..=parents.len() {
        let Some(parent) = parents.get(&current) else { return false };
        if *parent == wall {
            return true;
        }
        current = *parent;
    }
    false
}

/// Everything inside `wall`, nested walls' content included, in draw order (back to front).
pub fn descendants(doc: &Document, parents: &HashMap<Id, Id>, wall: Id) -> Vec<Id> {
    doc.items.iter().map(|item| item.id).filter(|id| is_inside(parents, *id, wall)).collect()
}

/// After any command on a board: new zones get a slide key after the others, and free walls and zones go back
/// behind the cards ([`settle_order`]). Boards without areas pay one scan.
pub(crate) fn after_apply(ws: &mut crate::workspace::Workspace, cmd: &crate::command::Command, outcome: &Outcome) {
    let Some(board) = cmd.board() else { return };
    let Some(doc) = ws.board_mut(board).map(|board| &mut board.doc) else { return };
    if !doc.items.iter().any(|item| is_area(&item.kind)) {
        return;
    }
    super::zone::order_new(doc, &outcome.items);
    expand_copies(doc, &outcome.items);
    settle_order(doc);
}

/// A new free wall that arrives collapsed (a duplicate, a paste) lists items it doesn't hold, so it comes in
/// expanded, with its full height and nothing hidden.
fn expand_copies(doc: &mut Document, created: &[Id]) {
    for item in doc.items.iter_mut().filter(|item| created.contains(&item.id)) {
        let ItemKind::FreeWall(wall) = &mut item.kind else { continue };
        let Some(collapsed) = wall.collapsed.take() else { continue };
        let top = item.transform.pos.y - item.transform.size.y * 0.5;
        let height = collapsed.height.max(HEADER);
        item.transform.size.y = height;
        item.transform.pos.y = top + height * 0.5;
    }
}

/// Puts free walls and zone frames at the back of the draw order, the biggest first, keeping the order of
/// everything else. Does nothing when they already are.
pub(crate) fn settle_order(doc: &mut Document) {
    let mut areas: Vec<(usize, f32)> = doc
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| is_area(&item.kind))
        .map(|(index, item)| (index, area(&item.transform.aabb())))
        .collect();
    if areas.is_empty() {
        return;
    }
    let is_settled = areas.iter().enumerate().all(|(slot, (index, _))| slot == *index)
        && areas.windows(2).all(|pair| pair[0].1 >= pair[1].1);
    if is_settled {
        return;
    }
    // Stable: equal areas keep their order.
    areas.sort_by(|a, b| b.1.total_cmp(&a.1));
    let is_moved: HashSet<usize> = areas.iter().map(|(index, _)| *index).collect();
    let mut old: Vec<Option<Item>> = std::mem::take(&mut doc.items).into_iter().map(Some).collect();
    let mut items = Vec::with_capacity(old.len());
    for (index, _) in &areas {
        items.extend(old[*index].take());
    }
    for (index, slot) in old.iter_mut().enumerate() {
        if !is_moved.contains(&index) {
            items.extend(slot.take());
        }
    }
    doc.items = items;
}

/// Where everything was before a board command, so the content of a moved free wall can follow it.
pub(crate) struct Contents {
    parents: HashMap<Id, Id>,
    /// Centre and size of every item before the command.
    before: HashMap<Id, (V2, V2)>,
}

impl Contents {
    /// Notes the board before a command. `None` when it has no free wall, so other boards pay one scan.
    pub(crate) fn before(doc: &Document) -> Option<Contents> {
        if !doc.items.iter().any(|item| is_free_wall(&item.kind)) {
            return None;
        }
        let parents = parents(doc);
        let before = doc.items.iter().map(|item| (item.id, (item.transform.pos, item.transform.size))).collect();
        Some(Contents { parents, before })
    }

    /// Moves what the command left in place by the delta of its nearest free wall that moved (see the module doc).
    pub(crate) fn follow(self, doc: &mut Document) {
        let moved_walls: HashMap<Id, V2> = doc
            .items
            .iter()
            .filter(|item| is_free_wall(&item.kind))
            .filter_map(|item| {
                let (pos, size) = *self.before.get(&item.id)?;
                let delta = item.transform.pos - pos;
                let is_moved_not_resized = delta != V2::ZERO && item.transform.size == size;
                if is_moved_not_resized { Some((item.id, delta)) } else { None }
            })
            .collect();
        if moved_walls.is_empty() {
            return;
        }
        for item in doc.items.iter_mut() {
            let Some((pos, _)) = self.before.get(&item.id) else { continue };
            if item.transform.pos != *pos {
                continue;
            }
            if let Some(delta) = nearest_moved_wall(&self.parents, &moved_walls, item.id) {
                item.transform.pos = item.transform.pos + delta;
            }
        }
    }
}

fn nearest_moved_wall(parents: &HashMap<Id, Id>, moved_walls: &HashMap<Id, V2>, item: Id) -> Option<V2> {
    let mut current = item;
    for _ in 0..=parents.len() {
        let parent = parents.get(&current)?;
        if let Some(delta) = moved_walls.get(parent) {
            return Some(*delta);
        }
        current = *parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate, ItemPos, ItemsMove};
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn run(workspace: &mut Workspace, cmd: Command) -> Outcome {
        command::apply(workspace, &cmd, &stamp()).unwrap()
    }

    fn note(workspace: &mut Workspace, board: BoardId, pos: V2) -> Id {
        let create = ItemCreate {
            board,
            kind: ItemKind::Note { text: "hi".into() },
            pos: Some(pos),
            size: Some(v2(100.0, 60.0)),
            name: None,
            wall: None,
            index: None,
        };
        run(workspace, Command::ItemCreate(create)).items[0]
    }

    fn wall_around(workspace: &mut Workspace, board: BoardId, items: Vec<Id>) -> Id {
        let create = FreeWallCreate { board, items, ..Default::default() };
        run(workspace, Command::FreeWall(FreeWallCommand::Create(create))).items[0]
    }

    fn doc(workspace: &Workspace, board: BoardId) -> &Document {
        &workspace.board(board).unwrap().doc
    }

    fn pos(workspace: &Workspace, board: BoardId, item: Id) -> V2 {
        doc(workspace, board).item(item).unwrap().transform.pos
    }

    fn move_to(workspace: &mut Workspace, board: BoardId, item: Id, pos: V2) {
        let moves = vec![ItemPos { item, pos }];
        run(workspace, Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }));
    }

    #[test]
    fn a_wall_made_around_a_selection_holds_it_and_sits_behind_it() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let first = note(&mut workspace, board, v2(0.0, 0.0));
        let second = note(&mut workspace, board, v2(300.0, 100.0));
        let wall = wall_around(&mut workspace, board, vec![first, second]);
        let doc = doc(&workspace, board);
        assert_eq!(doc.items[0].id, wall, "the wall is drawn first, behind the notes");
        let bounds = doc.item(wall).unwrap().transform.aabb();
        assert!(bounds.min.y <= -30.0 - HEADER - WRAP_MARGIN + 0.01);
        let parents = parents(doc);
        assert_eq!(descendants(doc, &parents, wall), vec![first, second]);
    }

    #[test]
    fn moving_a_wall_moves_what_is_inside_it_and_nested_walls() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let inner_note = note(&mut workspace, board, v2(0.0, 0.0));
        let inner = wall_around(&mut workspace, board, vec![inner_note]);
        let outer = wall_around(&mut workspace, board, vec![inner]);
        let outside = note(&mut workspace, board, v2(2000.0, 0.0));
        let before = pos(&workspace, board, outer);
        move_to(&mut workspace, board, outer, before + v2(100.0, 50.0));
        assert_eq!(pos(&workspace, board, inner_note), v2(100.0, 50.0));
        assert_eq!(pos(&workspace, board, outside), v2(2000.0, 0.0));
        let order: Vec<Id> = doc(&workspace, board).items.iter().map(|item| item.id).collect();
        assert_eq!(&order[..2], &[outer, inner], "the bigger wall is drawn first");
    }

    #[test]
    fn collapsing_hides_the_content_keeps_it_moving_and_expanding_brings_it_back() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let inside = note(&mut workspace, board, v2(0.0, 0.0));
        let wall = wall_around(&mut workspace, board, vec![inside]);
        let height = doc(&workspace, board).item(wall).unwrap().transform.size.y;
        let collapse = FreeWallCollapse { board, item: wall, is_collapsed: true };
        run(&mut workspace, Command::FreeWall(FreeWallCommand::Collapse(collapse.clone())));
        assert!(doc(&workspace, board).item(inside).unwrap().is_hidden);
        assert_eq!(doc(&workspace, board).item(wall).unwrap().transform.size.y, HEADER);
        let wall_pos = pos(&workspace, board, wall);
        move_to(&mut workspace, board, wall, wall_pos + v2(10.0, 0.0));
        assert_eq!(pos(&workspace, board, inside), v2(10.0, 0.0), "the hidden content follows");
        let expand = FreeWallCollapse { is_collapsed: false, ..collapse };
        run(&mut workspace, Command::FreeWall(FreeWallCommand::Collapse(expand)));
        assert!(!doc(&workspace, board).item(inside).unwrap().is_hidden);
        assert_eq!(doc(&workspace, board).item(wall).unwrap().transform.size.y, height);
    }

    #[test]
    fn a_theme_colours_the_wall_its_header_and_its_notes_and_reset_brings_the_defaults_back() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let inside = note(&mut workspace, board, v2(0.0, 0.0));
        let wall = wall_around(&mut workspace, board, vec![inside]);
        let theme = Some(WallTheme::Moss);
        let apply = FreeWallThemeApply { board, walls: vec![wall], theme, recolors_only_notes: false };
        run(&mut workspace, Command::FreeWall(FreeWallCommand::Theme(apply.clone())));
        let colors = WallTheme::Moss.colors();
        let wall_item = doc(&workspace, board).item(wall).unwrap();
        assert_eq!(wall_item.style.fill, colors.background);
        assert!(matches!(&wall_item.kind, ItemKind::FreeWall(data) if data.header_color == Some(colors.header)));
        assert_eq!(doc(&workspace, board).item(inside).unwrap().style.fill, colors.note);
        let reset = FreeWallThemeApply { theme: None, ..apply };
        run(&mut workspace, Command::FreeWall(FreeWallCommand::Theme(reset)));
        assert_eq!(doc(&workspace, board).item(wall).unwrap().style.fill, DEFAULT_FILL);
        assert_eq!(doc(&workspace, board).item(inside).unwrap().style.fill, NOTE_DEFAULT_FILL);
    }

    #[test]
    fn notes_only_leaves_the_wall_colour_alone() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let inside = note(&mut workspace, board, v2(0.0, 0.0));
        let wall = wall_around(&mut workspace, board, vec![inside]);
        let theme = Some(WallTheme::Blood);
        let apply = FreeWallThemeApply { board, walls: vec![wall], theme, recolors_only_notes: true };
        run(&mut workspace, Command::FreeWall(FreeWallCommand::Theme(apply)));
        assert_eq!(doc(&workspace, board).item(wall).unwrap().style.fill, DEFAULT_FILL);
        assert_eq!(doc(&workspace, board).item(inside).unwrap().style.fill, WallTheme::Blood.colors().note);
    }

    #[test]
    fn deleting_a_collapsed_wall_shows_its_content_again() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let inside = note(&mut workspace, board, v2(0.0, 0.0));
        let wall = wall_around(&mut workspace, board, vec![inside]);
        let collapse = FreeWallCollapse { board, item: wall, is_collapsed: true };
        run(&mut workspace, Command::FreeWall(FreeWallCommand::Collapse(collapse)));
        run(&mut workspace, Command::ItemsDelete(command::ItemsDelete { board, items: vec![wall] }));
        assert!(!doc(&workspace, board).item(inside).unwrap().is_hidden);
    }

    #[test]
    fn walls_in_sequence_come_from_place_next() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let create = FreeWallCreate { board, title: Some("Act 1".into()), ..Default::default() };
        let wall = run(&mut workspace, Command::FreeWall(FreeWallCommand::Create(create))).items[0];
        let next = crate::place::PlaceNext { board, item: wall, direction: Default::default(), connect: false };
        let created = run(&mut workspace, Command::Place(crate::place::PlaceCommand::Next(next))).items[0];
        let doc = doc(&workspace, board);
        assert!(matches!(doc.item(created).unwrap().kind, ItemKind::FreeWall(_)));
        assert!(doc.item(created).unwrap().transform.pos.x > doc.item(wall).unwrap().transform.pos.x);
    }

    #[test]
    fn hostile_sizes_are_refused() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Board");
        let create = FreeWallCreate { board, size: Some(v2(f32::NAN, 10.0)), ..Default::default() };
        assert!(command::apply(&mut workspace, &Command::FreeWall(FreeWallCommand::Create(create)), &stamp()).is_err());
    }
}
