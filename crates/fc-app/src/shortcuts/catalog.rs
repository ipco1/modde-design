//! Every keyboard shortcut the user can see and change, in the order Settings › Keyboard shortcuts lists them: the
//! tool keys (`tool::TOOLS`), the clipboard keys egui handles itself, and every area's [`Binding`] (the board's
//! lists in `AREAS` and Motion's in `MOTION_AREAS`).
//!
//! An entry's **id** is stable: `prefs.json` and `prefs_set` name shortcuts by it, so an id is never renamed or
//! reused. Ids are `<area>.<action>` in snake case (`edit.duplicate`, `tool.note`, `motion.play_pause`). The name
//! and the group are what the list shows and may change freely.

use super::{AREAS, Binding, Group, Keys, MOTION_AREAS};
use crate::tool::{TOOLS, Tool, ToolInfo};
use eframe::egui::{Key, KeyboardShortcut, ModifierNames, Modifiers};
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
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(build)
}

/// The entry with `id`.
pub fn entry(id: &str) -> Option<&'static Entry> {
    entries().iter().find(|entry| entry.id == id)
}

fn build() -> Vec<Entry> {
    let board_only = Maps { board: true, motion: false };
    let mut entries: Vec<Entry> = TOOLS.iter().map(tool_entry).collect();
    for &(id, name, key) in FIXED {
        let defaults = vec![KeyboardShortcut::new(Modifiers::COMMAND, key)];
        entries.push(Entry { id, name, group: Group::Edit, defaults, kind: EntryKind::Fixed, maps: board_only });
    }
    let board = AREAS.iter().flat_map(|area| area.iter());
    let motion = MOTION_AREAS.iter().flat_map(|area| area.iter());
    for binding in board.chain(motion) {
        if entries.iter().any(|entry| entry.id == binding.id) {
            continue;
        }
        entries.push(Entry {
            id: binding.id,
            name: binding.name,
            group: binding.group,
            defaults: default_chords(binding.keys),
            kind: EntryKind::Binding,
            maps: maps_of(binding.id),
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
    }
}

/// How the first preferences file named a shortcut it turned off (`disabled_shortcuts`): by its keys, as the old
/// shortcuts window wrote them ("Ctrl+D", "Delete / Backspace", "Shift+1", "N"). Read only to move old files to
/// ids ([`super::user_set::migrate_legacy`]).
pub fn legacy_labels(entry: &Entry) -> Vec<String> {
    let shortcut = |shortcut: &KeyboardShortcut| shortcut.format(&ModifierNames::NAMES, false);
    match entry.kind {
        EntryKind::Tool(tool) => vec![tool.info().key.symbol_or_name().to_owned()],
        EntryKind::Fixed => Vec::new(),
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
            }
        }
    }
}

/// The binding with `id`, from any list.
fn binding(id: &str) -> Option<&'static Binding> {
    AREAS.iter().chain(MOTION_AREAS).flat_map(|area| area.iter()).find(|binding| binding.id == id)
}
