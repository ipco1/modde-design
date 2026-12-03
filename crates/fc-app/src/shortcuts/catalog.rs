//! Every keyboard shortcut the user can see and change, in the order Settings › Keyboard shortcuts lists them: the
//! tool keys (`tool::TOOLS`), the clipboard keys egui handles itself, and every area's [`Binding`] (the board's
//! lists in `AREAS` and Motion's in `MOTION_AREAS`).
//!
//! An entry's **id** is stable: `prefs.json` and `prefs_set` name shortcuts by it, so an id is never renamed or
//! reused. Ids are `<area>.<action>` in snake case (`edit.duplicate`, `tool.note`, `motion.play_pause`). The name
//! and the group are what the list shows and may change freely.

use super::{AREAS, Binding, Group, Keys, MOTION_AREAS};
use crate::motion::focus::MotionPanel;
use crate::tool::{TOOLS, Tool, ToolInfo};
use eframe::egui::{Key, KeyboardShortcut, ModifierNames, Modifiers};
use std::collections::HashMap;
use std::sync::OnceLock;

/// What fires an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// A [`Binding`] of some area.
    Binding,
    /// A tool's one key.
    Tool(Tool),
    /// Keys the app reads as clipboard events (Copy, Cut, Paste). Listed so a new shortcut can't take them; they
    /// can't be changed or turned off.
    // ponytail: egui turns Ctrl+C, Ctrl+X and Ctrl+V into clipboard events before the shortcuts see them; making
    // them changeable needs `clipboard/mod.rs` to read its keys from here.
    Fixed,
    /// Keys read while they are down (the Hand while Space is held), not a press that runs something. It can be
    /// rebound like any shortcut, and it shares keys with a binding without conflicting (Space plays on a tap).
    Held,
}

/// The level a shortcut works at (MO27.1.3). The most specific level that has the focus wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// In every mode and every panel (undo, save, the shortcut editor).
    App,
    /// In one mode's own map, whichever panel has the focus (Motion's playback, compositions, the board's keys).
    Mode,
    /// Only while one of these Motion panels has the focus.
    Panel(&'static [MotionPanel]),
}

const IN_VIEWER: &[MotionPanel] = &[MotionPanel::Viewer];
const IN_TIMELINE: &[MotionPanel] = &[MotionPanel::Timeline];
// ponytail: layer and property keys also work from the viewer, where a layer is picked; After Effects does the same
// from its Composition panel. Spec Appendix A scopes them to "Tiempo" only.
const IN_TIMELINE_OR_VIEWER: &[MotionPanel] = &[MotionPanel::Timeline, MotionPanel::Viewer];

impl Level {
    /// "app", "mode" or "panel", as `prefs_set`'s list says it.
    pub fn name(self) -> &'static str {
        match self {
            Level::App => "app",
            Level::Mode => "mode",
            Level::Panel(_) => "panel",
        }
    }

    /// The panels a panel-level shortcut works in; empty for the other levels.
    pub fn panels(self) -> &'static [MotionPanel] {
        match self {
            Level::Panel(panels) => panels,
            Level::App | Level::Mode => &[],
        }
    }
}

/// Which keyboard map an entry lives in. Draft and Design share one; Motion has its own (MO27.1.3), and the app's
/// own keys (save, undo, quit) are in both. Two entries can only conflict when they share a map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Maps {
    pub board: bool,
    pub motion: bool,
}

impl Maps {
    pub fn overlap(self, other: Maps) -> bool {
        (self.board && other.board) || (self.motion && other.motion)
    }
}

/// One shortcut as the user sees it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub group: Group,
    /// The keys of the default set, as the list draws them.
    pub defaults: Vec<KeyboardShortcut>,
    pub kind: EntryKind,
    pub maps: Maps,
    pub level: Level,
    /// The character that fires it while it has its default keys (`*`), for a shortcut that is a typed character
    /// ([`Keys::Typed`]). `defaults` then holds the nearest key combination.
    pub typed: Option<&'static str>,
}

impl Entry {
    /// Whether the user may give it other keys or turn it off.
    pub fn can_change(&self) -> bool {
        self.kind != EntryKind::Fixed
    }
}

/// The clipboard keys egui turns into events (`EntryKind::Fixed`).
const FIXED: &[(&str, &str, Key)] =
    &[("edit.copy", "Copy", Key::C), ("edit.cut", "Cut", Key::X), ("edit.paste", "Paste", Key::V)];

/// Every entry, grouped in [`Group`] order and in each group in the order of the lists. Built once.
pub fn entries() -> &'static [Entry] {
    catalog().entries.as_slice()
}

/// The entry with `id`.
pub fn entry(id: &str) -> Option<&'static Entry> {
    let catalog = catalog();
    catalog.by_id.get(id).map(|index| &catalog.entries[*index])
}

/// The entries and where each id is, built once.
struct Catalog {
    entries: Vec<Entry>,
    by_id: HashMap<&'static str, usize>,
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let entries = build();
        let by_id = entries.iter().enumerate().map(|(index, entry)| (entry.id, index)).collect();
        Catalog { entries, by_id }
    })
}

/// Whether `entry` and `other` can't both be on the same keys: they share a map and neither is a held key, and
/// their levels don't keep them apart. Two panels' shortcuts only conflict when some panel is in both; a panel's
/// shortcut over an app or mode one is a warning ([`shadows`]), not a conflict.
pub fn conflicts(entry: &Entry, other: &Entry) -> bool {
    if entry.id == other.id || !other.maps.overlap(entry.maps) {
        return false;
    }
    if (entry.kind == EntryKind::Held) != (other.kind == EntryKind::Held) {
        return false;
    }
    match (entry.level, other.level) {
        (Level::Panel(first), Level::Panel(second)) => first.iter().any(|panel| second.contains(panel)),
        (Level::Panel(_), _) | (_, Level::Panel(_)) => false,
        (Level::App | Level::Mode, Level::App | Level::Mode) => true,
    }
}

/// Whether `entry`, a panel's shortcut, covers `other`, an app or mode one, while its panel has the focus.
pub fn shadows(entry: &Entry, other: &Entry) -> bool {
    entry.id != other.id
        && other.maps.overlap(entry.maps)
        && entry.kind != EntryKind::Held
        && other.kind != EntryKind::Held
        && matches!(entry.level, Level::Panel(_))
        && matches!(other.level, Level::App | Level::Mode)
}

fn build() -> Vec<Entry> {
    let board_only = Maps { board: true, motion: false };
    let mut entries: Vec<Entry> = TOOLS.iter().map(tool_entry).collect();
    for &(id, name, key) in FIXED {
        let defaults = vec![KeyboardShortcut::new(Modifiers::COMMAND, key)];
        let level = Level::Mode;
        let typed = None;
        entries.push(Entry {
            id,
            name,
            group: Group::Edit,
            defaults,
            kind: EntryKind::Fixed,
            maps: board_only,
            level,
            typed,
        });
    }
    let board = AREAS.iter().flat_map(|area| area.iter());
    let motion = MOTION_AREAS.iter().flat_map(|area| area.iter());
    for binding in board.chain(motion) {
        if entries.iter().any(|entry| entry.id == binding.id) {
            continue;
        }
        let maps = maps_of(binding.id);
        let kind = if matches!(binding.keys, Keys::Held(_)) { EntryKind::Held } else { EntryKind::Binding };
        entries.push(Entry {
            id: binding.id,
            name: binding.name,
            group: binding.group,
            defaults: default_chords(binding.keys),
            kind,
            maps,
            level: level_of(binding.group, maps),
            typed: match binding.keys {
                Keys::Typed(text, _) => Some(text),
                _ => None,
            },
        });
    }
    // Stable, so each group keeps the order of the lists.
    entries.sort_by_key(|entry| entry.group);
    entries
}

fn tool_entry(info: &ToolInfo) -> Entry {
    let (id, name) = tool_id_and_name(info.tool);
    Entry {
        id,
        name,
        group: Group::Tools,
        defaults: vec![info.shortcut()],
        kind: EntryKind::Tool(info.tool),
        maps: Maps { board: true, motion: false },
        level: Level::Mode,
        typed: None,
    }
}

/// The level of a binding: the app's when it is in both maps, a Motion panel's by its group, the mode's otherwise.
fn level_of(group: Group, maps: Maps) -> Level {
    if maps.board && maps.motion {
        return Level::App;
    }
    match group {
        Group::MotionTools | Group::MotionViewer => Level::Panel(IN_VIEWER),
        Group::MotionTimeline | Group::MotionKeyframes => Level::Panel(IN_TIMELINE),
        Group::MotionProperties | Group::MotionLayers => Level::Panel(IN_TIMELINE_OR_VIEWER),
        Group::Tools
        | Group::Edit
        | Group::View
        | Group::Boards
        | Group::App
        | Group::Draft
        | Group::Design
        | Group::MotionPlayback
        | Group::MotionAnimation
        | Group::MotionCompositions => Level::Mode,
    }
}

/// A tool's id and the name the list gives it. Every tool is named here, so a new one won't compile until it is.
pub fn tool_id_and_name(tool: Tool) -> (&'static str, &'static str) {
    match tool {
        Tool::Select => ("tool.select", "Select"),
        Tool::Hand => ("tool.hand", "Hand"),
        Tool::Scale => ("tool.scale", "Scale"),
        Tool::Note => ("tool.note", "Note"),
        Tool::Wall => ("tool.wall", "Wall"),
        Tool::Board => ("tool.board", "Board"),
        // ponytail: `tool::TOOLS` calls both line tools "Line"; the list tells them apart.
        Tool::Connect => ("tool.connect", "Line between cards"),
        Tool::Draw => ("tool.draw", "Draw"),
        // The pen's list says "Text" for T (`tool::TOOLS` says "Heading").
        Tool::Text => ("tool.text", "Text"),
        Tool::Scene => ("tool.scene", "Scene"),
        Tool::Rect => ("tool.rect", "Rectangle"),
        Tool::Ellipse => ("tool.ellipse", "Ellipse"),
        Tool::Pen => ("tool.pen", "Pen"),
        Tool::Frame => ("tool.frame", "Frame"),
        Tool::Section => ("tool.section", "Section"),
        Tool::Slice => ("tool.slice", "Slice"),
        Tool::Line => ("tool.line", "Line"),
        Tool::Arrow => ("tool.arrow", "Arrow"),
        Tool::Polygon => ("tool.polygon", "Polygon"),
        Tool::Star => ("tool.star", "Star"),
    }
}

/// The maps a binding id is in: the board's lists, Motion's, or both.
fn maps_of(id: &str) -> Maps {
    let is_in = |areas: &[&[Binding]]| areas.iter().flat_map(|area| area.iter()).any(|binding| binding.id == id);
    Maps { board: is_in(AREAS), motion: is_in(MOTION_AREAS) }
}

/// The chords a binding's default keys stand for, as the list draws them.
pub fn default_chords(keys: Keys) -> Vec<KeyboardShortcut> {
    match keys {
        Keys::Consume(shortcuts) | Keys::Exact(shortcuts) => shortcuts.to_vec(),
        Keys::Pressed(keys) => keys.iter().map(|key| KeyboardShortcut::new(Modifiers::NONE, *key)).collect(),
        Keys::Shift(keys) => keys.iter().map(|key| KeyboardShortcut::new(Modifiers::SHIFT, *key)).collect(),
        Keys::Plain(key) => vec![KeyboardShortcut::new(Modifiers::NONE, key)],
        Keys::Typed(_, shown) => vec![shown],
        Keys::Held(shortcuts) => shortcuts.to_vec(),
    }
}

/// How the first preferences file named a shortcut it turned off (`disabled_shortcuts`): by its keys, as the old
/// shortcuts window wrote them ("Ctrl+D", "Delete / Backspace", "Shift+1", "N"). Read only to move old files to
/// ids ([`super::user_set::migrate_legacy`]).
pub fn legacy_labels(entry: &Entry) -> Vec<String> {
    let shortcut = |shortcut: &KeyboardShortcut| shortcut.format(&ModifierNames::NAMES, false);
    match entry.kind {
        EntryKind::Tool(tool) => vec![tool.info().key.symbol_or_name().to_owned()],
        EntryKind::Fixed | EntryKind::Held => Vec::new(),
        EntryKind::Binding => {
            let Some(binding) = binding(entry.id) else { return Vec::new() };
            match binding.keys {
                Keys::Consume(shortcuts) | Keys::Exact(shortcuts) => {
                    vec![shortcuts.iter().map(shortcut).collect::<Vec<_>>().join(" / ")]
                }
                Keys::Pressed(keys) => {
                    vec![keys.iter().map(|key| key.symbol_or_name()).collect::<Vec<_>>().join(" / ")]
                }
                // The old lists had one binding per key here (Shift+1 and Shift+! both fit the board).
                Keys::Shift(keys) => keys.iter().map(|key| format!("Shift+{}", key.symbol_or_name())).collect(),
                Keys::Plain(key) => vec![key.symbol_or_name().to_owned()],
                Keys::Typed(text, _) => vec![(*text).to_owned()],
                Keys::Held(_) => Vec::new(),
            }
        }
    }
}

/// The binding with `id`, from any list.
fn binding(id: &str) -> Option<&'static Binding> {
    AREAS.iter().chain(MOTION_AREAS).flat_map(|area| area.iter()).find(|binding| binding.id == id)
}
