//! Units: what a branch and its main are compared by (see the module docs of `branch.rs`).
//!
//! [`snapshot`] reads a project into units, each as JSON in *main's* ids (a branch's ids are translated back with
//! the inverse of the branch's id map) with a 64-bit fingerprint that leaves out what is derived or only says who
//! touched it last: stamps, the place of a card inside a wall, id counters.

use crate::history;
use crate::ids::{ColorId, FontId, LabelId};
use crate::model::{Id, Item, ItemKind};
use crate::project_copy::{IdMap, rewrite_references, subtree};
use crate::project_info::ProjectInfo;
use crate::workspace::{BoardId, Workspace};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::str::FromStr;

/// The lists of a project's fields that are units on their own; everything else is the `Fields` unit.
pub(super) const LIST_FIELDS: [&str; 5] = ["colors", "fonts", "labels", "variables", "text_styles"];

/// One thing that changes on its own. Written `item:12:5`, `board:12`, `fields`, `color:7`… in `branch_review` and
/// in the choices of `branch_resolve`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitKey {
    /// A board's own fields: everything but its items, links and project fields. Ids are main's.
    Board(BoardId),
    Item { board: BoardId, item: Id },
    Link { board: BoardId, link: Id },
    /// The project's own fields: description, status, cover, variable modes…
    Fields,
    Color(u64),
    Font(u64),
    Label(u64),
    Variable(String),
    TextStyle(String),
}

impl UnitKey {
    /// The board an item, link or board unit belongs to.
    pub(super) fn board(&self) -> Option<BoardId> {
        match self {
            UnitKey::Board(board) | UnitKey::Item { board, .. } | UnitKey::Link { board, .. } => Some(*board),
            _ => None,
        }
    }

    /// The order units are applied in: boards first, then the project's lists, items, links; boards that go, last.
    pub(super) fn rank(&self) -> u8 {
        match self {
            UnitKey::Board(_) => 0,
            UnitKey::Fields | UnitKey::Color(_) | UnitKey::Font(_) | UnitKey::Label(_) => 1,
            UnitKey::Variable(_) | UnitKey::TextStyle(_) => 1,
            UnitKey::Item { .. } => 2,
            UnitKey::Link { .. } => 3,
        }
    }
}

impl fmt::Display for UnitKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitKey::Board(board) => write!(f, "board:{board}"),
            UnitKey::Item { board, item } => write!(f, "item:{board}:{item}"),
            UnitKey::Link { board, link } => write!(f, "link:{board}:{link}"),
            UnitKey::Fields => f.write_str("fields"),
            UnitKey::Color(id) => write!(f, "color:{id}"),
            UnitKey::Font(id) => write!(f, "font:{id}"),
            UnitKey::Label(id) => write!(f, "label:{id}"),
            UnitKey::Variable(name) => write!(f, "variable:{name}"),
            UnitKey::TextStyle(name) => write!(f, "text_style:{name}"),
        }
    }
}

impl FromStr for UnitKey {
    type Err = String;

    fn from_str(text: &str) -> Result<UnitKey, String> {
        let bad = || format!("`{text}` is not a unit id (see branch_review's rows: item:<board>:<item>, board:<id>, fields…)");
        let number = |part: &str| part.parse::<u64>().map_err(|_| bad());
        let (kind, rest) = text.split_once(':').unwrap_or((text, ""));
        match kind {
            "fields" if rest.is_empty() => Ok(UnitKey::Fields),
            "board" => Ok(UnitKey::Board(number(rest)?)),
            "color" => Ok(UnitKey::Color(number(rest)?)),
            "font" => Ok(UnitKey::Font(number(rest)?)),
            "label" => Ok(UnitKey::Label(number(rest)?)),
            "variable" if !rest.is_empty() => Ok(UnitKey::Variable(rest.to_owned())),
            "text_style" if !rest.is_empty() => Ok(UnitKey::TextStyle(rest.to_owned())),
            "item" | "link" => {
                let (board, id) = rest.split_once(':').ok_or_else(bad)?;
                let (board, id) = (number(board)?, number(id)?);
                Ok(if kind == "item" { UnitKey::Item { board, item: id } } else { UnitKey::Link { board, link: id } })
            }
            _ => Err(bad()),
        }
    }
}

impl Serialize for UnitKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for UnitKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<UnitKey, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// One unit read from a project.
pub(super) struct Extracted {
    /// The unit as JSON in main's ids, with everything it holds (stamps included).
    pub value: Value,
    /// Fingerprint of the unit without what is derived (never 0, which means absent).
    pub hash: u64,
    /// "Note “Buy candles”".
    pub label: String,
    /// Its place in the board's draw order, or in its list.
    pub index: usize,
}

/// A project read into units.
#[derive(Default)]
pub(super) struct Snapshot {
    pub units: BTreeMap<UnitKey, Extracted>,
    /// The comment cards, with the board (main's id) they are on. They are not units: a merge carries them over.
    pub comments: Vec<(BoardId, Item)>,
}

impl Snapshot {
    /// The fingerprint of a unit, 0 when it is absent.
    pub fn hash(&self, key: &UnitKey) -> u64 {
        self.units.get(key).map_or(0, |unit| unit.hash)
    }

    pub fn has_board(&self, board: BoardId) -> bool {
        self.units.contains_key(&UnitKey::Board(board))
    }
}

/// FNV-1a, 64 bits. Written out so a saved fingerprint stays the same in every build. Never 0.
pub(super) fn fingerprint(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash.max(1)
}

/// Rewrites the ids inside `value` that `map` knows: project colours, fonts, labels, synced groups, links to boards
/// in text and board cards.
pub(super) fn into_space(value: &mut Value, map: &IdMap) {
    rewrite_references(value, map);
    rewrite_board_cards(value, &map.boards);
}

/// The boards items name, anywhere in `value` (the shapes `board_refs.rs` lists): `{"BoardRef": {"board": 12}}`,
/// `BoardShortcut`, `{"FramePreview": {"board": 12, ...}}` and a component's `{"linked": {"page": 12, ...}}`.
fn rewrite_board_cards(value: &mut Value, boards: &HashMap<u64, u64>) {
    match value {
        Value::Object(fields) => {
            for (key, child) in fields.iter_mut() {
                let field = match key.as_str() {
                    "BoardRef" | "BoardShortcut" | "FramePreview" => Some("board"),
                    "linked" => Some("page"),
                    _ => None,
                };
                if let Some(field) = field
                    && let Some(board) = child.get_mut(field)
                    && let Some(new) = board.as_u64().and_then(|old| boards.get(&old))
                {
                    *board = Value::from(*new);
                }
                rewrite_board_cards(child, boards);
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|child| rewrite_board_cards(child, boards)),
        _ => {}
    }
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("the model always serializes")
}

/// Reads the project whose top-level board is `root`. `to_main` translates a branch's ids to main's; main itself
/// passes `None`.
pub(super) fn snapshot(ws: &Workspace, root: BoardId, to_main: Option<&IdMap>) -> Snapshot {
    let mut snap = Snapshot::default();
    let map_board = |board: BoardId| to_main.and_then(|map| map.boards.get(&board).copied()).unwrap_or(board);
    for board_id in subtree(ws, root) {
        let Some(board) = ws.board(board_id) else { continue };
        let id = map_board(board_id);
        let is_root = board_id == root;
        let mut meta = history::board_meta(board);
        meta.id = id;
        meta.parent = meta.parent.map(map_board);
        meta.project = None;
        meta.created = None;
        meta.changed = None;
        meta.branch = None;
        meta.doc.next_id = 0;
        if is_root {
            // A branch has a name of its own.
            meta.name.clear();
        }
        let mut value = to_value(&meta);
        translate(&mut value, to_main);
        let hash = fingerprint(&value.to_string());
        let label = format!("Board “{}”", board.name);
        snap.units.insert(UnitKey::Board(id), Extracted { value, hash, label, index: 0 });
        for (index, item) in board.doc.items.iter().enumerate() {
            if matches!(item.kind, ItemKind::Comment(_)) {
                snap.comments.push((id, item.clone()));
                continue;
            }
            let mut value = to_value(item);
            translate(&mut value, to_main);
            let mut plain = history::without_layout(item);
            plain.created = None;
            plain.edited = None;
            let mut plain = to_value(&plain);
            translate(&mut plain, to_main);
            let hash = fingerprint(&plain.to_string());
            let label = crate::trash::item_label(item);
            snap.units.insert(UnitKey::Item { board: id, item: item.id }, Extracted { value, hash, label, index });
        }
        for (index, link) in board.doc.links.iter().enumerate() {
            let mut value = to_value(link);
            translate(&mut value, to_main);
            let hash = fingerprint(&value.to_string());
            let label = format!("Line {}", link.id);
            snap.units.insert(UnitKey::Link { board: id, link: link.id }, Extracted { value, hash, label, index });
        }
        if let Some(info) = board.project.as_ref().filter(|_| is_root) {
            project_units(info, to_main, &mut snap);
        }
    }
    snap
}

fn translate(value: &mut Value, to_main: Option<&IdMap>) {
    if let Some(map) = to_main {
        into_space(value, map);
    }
}

/// The units of a project's fields: the fields, and each colour, font, label, variable and text style.
fn project_units(info: &ProjectInfo, to_main: Option<&IdMap>, snap: &mut Snapshot) {
    let mut fields = to_value(info);
    if let Value::Object(map) = &mut fields {
        for list in LIST_FIELDS {
            map.remove(list);
        }
    }
    let hash = fingerprint(&fields.to_string());
    snap.units.insert(UnitKey::Fields, Extracted { value: fields, hash, label: "Project settings".to_owned(), index: 0 });
    let map_id = |pick: fn(&IdMap) -> &HashMap<u64, u64>, id: u64| {
        to_main.and_then(|map| pick(map).get(&id).copied()).unwrap_or(id)
    };
    let mut add = |key: UnitKey, mut value: Value, label: String, index: usize| {
        translate(&mut value, to_main);
        let hash = fingerprint(&value.to_string());
        snap.units.insert(key, Extracted { value, hash, label, index });
    };
    for (index, color) in info.colors.iter().enumerate() {
        let mut color = color.clone();
        color.id = ColorId(map_id(|map| &map.colors, color.id.0));
        add(UnitKey::Color(color.id.0), to_value(&color), format!("Colour “{}”", color.name), index);
    }
    for (index, font) in info.fonts.iter().enumerate() {
        let mut font = font.clone();
        font.id = FontId(map_id(|map| &map.fonts, font.id.0));
        add(UnitKey::Font(font.id.0), to_value(&font), format!("Font “{}”", font.family), index);
    }
    for (index, label) in info.labels.iter().enumerate() {
        let mut label = label.clone();
        label.id = LabelId(map_id(|map| &map.labels, label.id.0));
        add(UnitKey::Label(label.id.0), to_value(&label), format!("Label “{}”", label.name), index);
    }
    for (index, variable) in info.variables.iter().enumerate() {
        let label = format!("Variable “{}”", variable.name);
        add(UnitKey::Variable(variable.name.clone()), to_value(variable), label, index);
    }
    for (index, style) in info.text_styles.iter().enumerate() {
        let label = format!("Text style “{}”", style.name);
        add(UnitKey::TextStyle(style.name.clone()), to_value(style), label, index);
    }
}
