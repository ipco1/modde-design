//! Groups and masks in a design space (B3.5, B11.2; core rules in `fc_core::kinds::group`): Ctrl+G groups the
//! selection, Ctrl+Alt+M makes a mask group, Ctrl+Shift+G ungroups. Which member a click picks is `pick.rs`: a
//! group is a layer like a frame, so a click picks the group and a double-click goes into it.
//!
//! The paint loop asks [`MaskCache`] which items are masks (not drawn) and which mask clips each member.
//! ponytail: a mask clips to its box on screen (egui clips to rectangles), exact for an unrotated rectangle; the
//! SVG export clips to the mask's real outline.
//!
//! The shape keys that act on the selection live here too: Ctrl+E flattens, Ctrl+Alt+O outlines the stroke.

use super::is_design_board;
use crate::app::FrankApp;
use crate::canvas;
use crate::shortcuts::{Binding, Group, Keys, Scope, command, command_shift};
use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::design_tree::apply::{FitFrameOp, FrameSelectionOp, UngroupFrameOp};
use fc_core::kinds::GroupCommand;
use fc_core::kinds::group::{self, GroupCreate, GroupUngroup};
use fc_core::vector::{BooleanOp, VectorBoolean, VectorCommand, VectorFlatten, VectorOutline};
use fc_core::{BoardId, Command, Document, Id, ItemKind};
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;

/// Design's selection keys. Each does nothing outside a design space.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.frame_selection",
        name: "Frame selection",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::G)]),
        scope: Scope::Canvas,
        run: frame_selection,
    },
    Binding {
        id: "design.group",
        name: "Group",
        group: Group::Design,
        keys: Keys::Consume(&[command(Key::G)]),
        scope: Scope::Canvas,
        run: |app| group_selection(app, false),
    },
    Binding {
        id: "design.mask",
        name: "Use as mask",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::M)]),
        scope: Scope::Canvas,
        run: |app| group_selection(app, true),
    },
    Binding {
        id: "design.ungroup",
        name: "Ungroup",
        group: Group::Design,
        keys: Keys::Consume(&[command_shift(Key::G)]),
        scope: Scope::Canvas,
        run: ungroup_selection,
    },
    Binding {
        id: "design.flatten",
        name: "Flatten",
        group: Group::Design,
        keys: Keys::Consume(&[command(Key::E)]),
        scope: Scope::Canvas,
        run: flatten_selection,
    },
    Binding {
        id: "design.outline_stroke",
        name: "Outline stroke",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::O)]),
        scope: Scope::Canvas,
        run: outline_selection,
    },
];

/// Wraps the selected siblings and selects their new frame.
pub fn frame_selection(app: &mut FrankApp) {
    if !is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    let nodes = app.sel.items.iter().copied().map(NodeRef::Id).collect();
    let op = DesignOp::FrameSelection(FrameSelectionOp { nodes, key: None });
    let cmd = Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops: vec![op] }));
    if let Ok(outcome) = app.dispatch(cmd)
        && let Some(&id) = outcome.items.first()
    {
        app.sel.set(id);
    }
}

/// Adds the framing actions to the Design layer context menu, without changing the Draft menu.
pub(crate) fn frame_menu_section(app: &mut FrankApp, ui: &mut eframe::egui::Ui) -> ControlFlow<()> {
    if !is_design_board(app) {
        return ControlFlow::Continue(());
    }
    if crate::canvas::menu::entry(ui, "Frame selection", "Ctrl+Alt+G") {
        frame_selection(app);
        ui.close();
        return ControlFlow::Break(());
    }
    fit_frame_menu(app, ui);
    if frames_can_ungroup(app) && crate::canvas::menu::entry(ui, "Ungroup frame", "Ctrl+Shift+G") {
        ungroup_frames(app);
        ui.close();
        return ControlFlow::Break(());
    }
    ControlFlow::Continue(())
}

fn fit_frame_menu(app: &mut FrankApp, ui: &mut eframe::egui::Ui) {
    let [id] = app.sel.items.as_slice() else { return };
    let Some(item) = app.doc.item(*id) else { return };
    if item.is_locked
        || !matches!(&item.kind, ItemKind::Frame(frame) if frame.role.is_artboard() && frame.layout.is_none())
        || item.transform.rotation != 0.0
        || item.transform.scale != 1.0
        || !app.doc.items.iter().any(|child| child.frame == Some(*id))
    {
        return;
    }
    if crate::canvas::menu::entry(ui, "Resize to fit", "") {
        let op = DesignOp::FitFrame(FitFrameOp { node: NodeRef::Id(*id) });
        let cmd = Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops: vec![op] }));
        canvas::emit(app, cmd);
        ui.close();
    }
}

/// Groups the selection (or makes a mask group of it) and selects the group.
pub fn group_selection(app: &mut FrankApp, is_mask: bool) {
    if !is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    let create = GroupCreate { board: app.current, items: app.sel.items.clone(), name: None, is_mask };
    let Ok(outcome) = app.dispatch(Command::Group(GroupCommand::Create(create))) else { return };
    if let Some(&group) = outcome.items.first() {
        app.sel.set(group);
    }
}

/// Ungroups groups or free frames in the selection and selects their members.
pub fn ungroup_selection(app: &mut FrankApp) {
    if !is_design_board(app) {
        return;
    }
    let groups: Vec<Id> = app.sel.items.iter().copied().filter(|id| is_group(&app.doc, *id)).collect();
    if groups.is_empty() {
        if frames_can_ungroup(app) {
            ungroup_frames(app);
        }
        return;
    }
    let ungroup = GroupUngroup { board: app.current, groups };
    let Ok(outcome) = app.dispatch(Command::Group(GroupCommand::Ungroup(ungroup))) else { return };
    app.sel.items = outcome.items;
}

fn frames_can_ungroup(app: &FrankApp) -> bool {
    !app.sel.items.is_empty() && app.sel.items.iter().all(|id| app.doc.item(*id).is_some_and(|item| {
        item.component.is_none() && !item.is_locked
            && matches!(&item.kind, ItemKind::Frame(frame) if frame.role.is_artboard() && frame.layout.is_none())
    }))
}

fn ungroup_frames(app: &mut FrankApp) {
    let roots: HashSet<_> = app.sel.items.iter().copied().collect();
    let children: Vec<_> = app.doc.items.iter()
        .filter(|item| fc_core::design_tree::tree_parent(item).is_some_and(|parent| roots.contains(&parent)))
        .map(|child| child.id)
        .collect();
    let ops = app.sel.items.iter().map(|&id| DesignOp::UngroupFrame(UngroupFrameOp { node: NodeRef::Id(id) })).collect();
    if app.dispatch(Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops }))).is_ok() {
        app.sel.items = children.into_iter().filter(|id| !roots.contains(id)).collect();
    }
}

/// Turns the selected shapes into paths (Ctrl+E).
pub fn flatten_selection(app: &mut FrankApp) {
    if !is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    let flatten = VectorFlatten { board: app.current, items: app.sel.items.clone() };
    canvas::emit(app, Command::Vector(VectorCommand::Flatten(flatten)));
}

/// Turns the selection's strokes into shapes (Ctrl+Alt+O) and selects them.
pub fn outline_selection(app: &mut FrankApp) {
    if !is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    let outline = VectorOutline { board: app.current, items: app.sel.items.clone() };
    if let Ok(outcome) = app.dispatch(Command::Vector(VectorCommand::Outline(outline)))
        && !outcome.items.is_empty()
    {
        app.sel.items = outcome.items;
    }
}

/// Combines the selected shapes and selects the result.
pub fn combine_selection(app: &mut FrankApp, op: BooleanOp) {
    let boolean = VectorBoolean { board: app.current, items: app.sel.items.clone(), op };
    let Ok(outcome) = app.dispatch(Command::Vector(VectorCommand::Boolean(boolean))) else { return };
    if let Some(&result) = outcome.items.first() {
        app.sel.set(result);
    }
}

fn is_group(doc: &Document, id: Id) -> bool {
    doc.item(id).is_some_and(|item| group::is_group(&item.kind))
}

/// Masks of one board revision, for the paint loop.
#[derive(Default)]
pub struct MaskCache {
    key: Option<(BoardId, u64)>,
    /// Items used as a mask: not drawn.
    masks: HashSet<Id>,
    /// For each member of a mask group other than its mask, the mask.
    clipped_by: HashMap<Id, Id>,
}

impl MaskCache {
    /// Recomputes the cache when the board or its revision changed since the last call.
    pub fn refresh(&mut self, doc: &Document, board: BoardId, revision: u64) -> &MaskCache {
        if self.key == Some((board, revision)) {
            return self;
        }
        self.key = Some((board, revision));
        self.masks.clear();
        self.clipped_by.clear();
        let mask_groups: Vec<Id> = doc
            .items
            .iter()
            .filter(|item| matches!(&item.kind, ItemKind::Group(data) if data.is_mask))
            .map(|item| item.id)
            .collect();
        for mask_group in mask_groups {
            let members = group::descendants(doc, mask_group);
            let direct = group::members(doc, mask_group);
            let Some(&mask) = direct.first() else { continue };
            self.masks.insert(mask);
            for member in members.into_iter().filter(|member| *member != mask) {
                self.clipped_by.insert(member, mask);
            }
        }
        self
    }

    /// Every item used as a mask.
    pub fn masks(&self) -> impl Iterator<Item = Id> + '_ {
        self.masks.iter().copied()
    }

    pub fn is_mask(&self, item: Id) -> bool {
        self.masks.contains(&item)
    }

    /// The mask that clips `item`, if it is in a mask group.
    pub fn mask_of(&self, item: Id) -> Option<Id> {
        self.clipped_by.get(&item).copied()
    }
}
