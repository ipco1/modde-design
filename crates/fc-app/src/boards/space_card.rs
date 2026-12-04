//! Design space cards on Draft boards (DR5.21): what deleting, duplicating and dropping on them does, and linking
//! an existing space onto another board. The rules and commands are `fc_core::space_card`.
//!
//! - Delete (DR5.21.9): a space's card goes and the space stays. When it was the space's last card, a small window
//!   asks whether to trash the space too (default: keep it). The project tree follows the cards, so a space with no
//!   card is not in it: the Design switcher's list ("No card") and "Link a design space ▸" are the ways back.
//! - Duplicate (DR5.21.13): Ctrl+D on a space's card adds another card of the same space (a shortcut); the card
//!   menu's "Duplicate space" copies the design (`board_duplicate`).
//! - Drop (DR5.21.12): images, image stacks, swatches and fonts dropped on a space's card are copied into the space's
//!   Unsorted tray by reference (`board_copy_items`) and go back where they were on this board.
//! - Link (DR5.21.2): the canvas menu's "Link a design space ▸" puts a card of any design space of the project at the
//!   clicked point (`item_create` with a `BoardShortcut`).

use crate::app::FrankApp;
use crate::canvas::menu::{entry, submenu};
use eframe::egui;
use fc_core::board::BoardCommand;
use fc_core::command::{self, ItemCreate};
use fc_core::space_card::{self, BoardCardRemove, BoardCopyItems};
use fc_core::{BoardId, BoardKind, Command, Id, ItemKind, V2};
use crate::i18n::tr;

/// A space's last card was deleted; the window asks what happens to the space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastCardQuestion {
    /// The board the card was on, and the card.
    board: BoardId,
    card: Id,
    space: BoardId,
}

/// The design space a card on the open board shows, if it is a design space's own card or a shortcut to one.
pub fn space_of_card(app: &FrankApp, card: Id) -> Option<BoardId> {
    let board = match app.doc.item(card)?.kind {
        ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } => board,
        _ => return None,
    };
    let is_design = app.ws.board(board).is_some_and(|found| found.kind == BoardKind::Design);
    if is_design { Some(board) } else { None }
}

/// Deletes design space cards from the open board (Delete on a selection holding them). Returns the items that
/// aren't space cards, for the usual delete.
pub fn delete_space_cards(app: &mut FrankApp, items: Vec<Id>) -> Vec<Id> {
    let (cards, rest): (Vec<Id>, Vec<Id>) = items.into_iter().partition(|id| space_of_card(app, *id).is_some());
    for card in cards {
        let Some(space) = space_of_card(app, card) else { continue };
        let count = app.read_workspace(|ws| space_card::card_count(ws, space));
        if count <= 1 {
            app.boards_ui.last_card = Some(LastCardQuestion { board: app.current, card, space });
            continue;
        }
        let remove = BoardCardRemove { board: app.current, items: vec![card] };
        // A refusal (a locked card) is on the status line.
        let _ = app.dispatch(Command::Board(BoardCommand::CardRemove(remove)));
    }
    rest
}

/// The question after a space's last card was deleted: keep the space (default) or trash it too.
pub fn show_last_card_question(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(question) = app.boards_ui.last_card else { return };
    let name = app.ws.board(question.space).map(|board| board.name.clone()).unwrap_or_default();
    let mut answer: Option<bool> = None;
    let mut is_open = true;
    egui::Window::new("Delete the design space card")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut is_open)
        .show(ctx, |ui| {
            let question = format!("This is the last card of \u{201c}{name}\u{201d}. Move the design space to the trash too?");
            ui.label(question);
            let keeps = concat!(
                "If you keep it, it has no card until you link it again: the Design switcher lists it as ",
                "\u{201c}No card\u{201d}, and a board's menu \u{201c}Link a design space\u{201d} puts a card back."
            );
            ui.label(tr(keeps));
            ui.horizontal(|ui| {
                if ui.button(tr("Keep the space")).clicked() {
                    answer = Some(false);
                }
                if ui.button(tr("Trash the space too")).clicked() {
                    answer = Some(true);
                }
            });
        });
    if !is_open {
        app.boards_ui.last_card = None;
        return;
    }
    let Some(trashes_space) = answer else { return };
    app.boards_ui.last_card = None;
    if app.current != question.board {
        return;
    }
    let cmd = if trashes_space {
        Command::ItemsDelete(command::ItemsDelete { board: question.board, items: vec![question.card] })
    } else {
        Command::Board(BoardCommand::CardRemove(BoardCardRemove { board: question.board, items: vec![question.card] }))
    };
    let _ = app.dispatch(cmd);
}

/// Ctrl+D on design space cards: another card of the same space next to each (a shortcut). Returns the new cards.
pub fn duplicate_space_cards(app: &mut FrankApp, items: &[Id]) -> Vec<Id> {
    let mut created = Vec::new();
    for card in items {
        let Some(space) = space_of_card(app, *card) else { continue };
        let Some(item) = app.doc.item(*card) else { continue };
        let at = item.transform.pos + V2 { x: item.transform.size.x + super::SHORTCUT_GAP, y: 0.0 };
        if let Some(shortcut) = super::create_shortcut(app, space, at) {
            created.push(shortcut);
        }
    }
    created
}

/// Whether these items are what a design space takes by reference: pictures, colours and fonts.
fn are_space_resources(app: &FrankApp, items: &[Id]) -> bool {
    let is_resource = |id: &Id| {
        app.doc.item(*id).is_some_and(|item| {
            matches!(
                item.kind,
                ItemKind::Media { .. } | ItemKind::ImageStack(_) | ItemKind::Swatch(_) | ItemKind::Font(_)
            )
        })
    };
    !items.is_empty() && items.iter().all(is_resource)
}

/// Items dropped on a design space card: pictures, colours and fonts are copied into the space (DR5.21.12) and go
/// back to `origins` on this board. Returns false when the drop isn't that (the caller moves the items instead).
pub fn copy_into_space_card(app: &mut FrankApp, items: &[Id], card: Id, origins: &[(Id, V2)]) -> bool {
    let Some(space) = space_of_card(app, card) else { return false };
    if !are_space_resources(app, items) {
        return false;
    }
    let copy = BoardCopyItems { from: app.current, items: items.to_vec(), to: space };
    if app.dispatch(Command::Board(BoardCommand::CopyItems(copy))).is_err() {
        return false;
    }
    let moves = origins.iter().map(|(item, pos)| command::ItemPos { item: *item, pos: *pos }).collect();
    let back = command::ItemsMove { board: app.current, moves, time: app.time, record: false };
    let _ = app.dispatch(Command::ItemsMove(back));
    let name = app.ws.board(space).map(|board| board.name.clone()).unwrap_or_default();
    app.status = format!("Added to {name}'s Unsorted tray");
    true
}

/// The design spaces a card on `board` can link to: the project's spaces other than `board` itself. A space's other
/// pages are Design boards too, but they have no card of their own, so they are not offered.
fn linkable_spaces(ws: &fc_core::Workspace, board: BoardId) -> Vec<(BoardId, String)> {
    let project = ws.project_of(board);
    ws.boards
        .values()
        .filter(|found| found.id != board && space_card::is_space(ws, found.id) && ws.project_of(found.id) == project)
        .map(|found| (found.id, found.name.clone()))
        .collect()
}

/// The canvas menu's "Link a design space ▸": a card of any design space of this project at `point`.
pub fn link_menu(app: &mut FrankApp, ui: &mut egui::Ui, point: V2) {
    let spaces = linkable_spaces(&app.ws, app.current);
    if spaces.is_empty() {
        return;
    }
    let mut picked = None;
    submenu(ui, "Link a design space", true, |ui| {
        for (space, name) in &spaces {
            if entry(ui, name, "") {
                picked = Some(*space);
            }
        }
    });
    let Some(space) = picked else { return };
    ui.close();
    let create = ItemCreate {
        board: app.current,
        kind: ItemKind::BoardShortcut { board: space },
        pos: Some(point),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    if let Ok(outcome) = app.dispatch(Command::ItemCreate(create))
        && let Some(&card) = outcome.items.first()
    {
        app.sel.set(card);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::author::{Author, Stamp};
    use fc_core::command::BoardCreate;
    use fc_core::design_pages::{CreatePage, PagesCommand};
    use fc_core::{Outcome, Workspace};

    fn apply(ws: &mut Workspace, cmd: Command) -> Outcome {
        command::apply(ws, &cmd, &Stamp::new(Author::User, 1)).unwrap()
    }

    fn create(ws: &mut Workspace, parent: BoardId, name: &str, kind: BoardKind) -> BoardId {
        let create = BoardCreate { parent, name: name.into(), kind, at: None, wall: None, index: None };
        apply(ws, Command::BoardCreate(create)).boards[0]
    }

    #[test]
    fn the_link_menu_offers_the_projects_other_spaces_and_never_their_pages() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Brand");
        let moodboard = create(&mut ws, project, "Mood", BoardKind::Board);
        let logo = create(&mut ws, project, "Logo", BoardKind::Design);
        let site = create(&mut ws, project, "Site", BoardKind::Design);
        let page = apply(&mut ws, Command::DesignPages(PagesCommand::Create(CreatePage { board: site, name: None })));
        let page = page.boards[0];
        let elsewhere = ws.add_project("Elsewhere");
        let other = create(&mut ws, elsewhere, "Other", BoardKind::Design);

        let from_mood = linkable_spaces(&ws, moodboard);
        assert_eq!(from_mood, [(logo, "Logo".to_owned()), (site, "Site".to_owned())], "no page, no other project");
        let from_logo = linkable_spaces(&ws, logo);
        assert_eq!(from_logo, [(site, "Site".to_owned())], "a space doesn't offer itself");
        assert!(!from_mood.iter().any(|(board, _)| *board == page || *board == other));
    }
}
