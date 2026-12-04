//! Flat Design pages backed by separate board documents.

use crate::command::{CommandError, Outcome};
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const FIRST_PAGE: &str = "Page 1";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageSettings {
    pub(crate) index: usize,
    pub(crate) is_child: bool,
    pub(crate) name: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    separator_before: bool,
}

impl PageSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignPage {
    pub board: BoardId,
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub separator_before: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PagesCommand {
    Create(CreatePage),
    Rename(RenamePage),
    Move(MovePage),
    SetSeparator(SetPageSeparator),
    /// A Sketch or Figma file's pages (`design_import_file`); applied by `design_import::apply`.
    Import(crate::design_import::DesignImport),
}

/// Adds a blank page at the end of the Design space's page list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CreatePage {
    /// Any page of the design space.
    pub board: BoardId,
    /// Default: first unused “Page n”.
    pub name: Option<String>,
}

/// Renames a page without renaming its Design space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenamePage {
    pub board: BoardId,
    pub name: String,
}

/// Moves a page in the Design sidebar without changing its artwork or ID.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MovePage {
    pub board: BoardId,
    /// A page of the same space. Omit to move to the end.
    pub before: Option<BoardId>,
}

/// Adds or removes the rule immediately before a page in the Design sidebar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SetPageSeparator {
    pub board: BoardId,
    pub separator_before: bool,
}

impl PagesCommand {
    pub fn board(&self) -> BoardId {
        match self {
            Self::Create(request) => request.board,
            Self::Rename(request) => request.board,
            Self::Move(request) => request.board,
            Self::SetSeparator(request) => request.board,
            Self::Import(request) => request.board,
        }
    }
}

pub fn space_of(workspace: &Workspace, board: BoardId) -> Option<BoardId> {
    let page = workspace.board(board).filter(|page| page.kind == BoardKind::Design)?;
    if page.settings.page.is_child {
        let parent = workspace.board(page.parent?)?;
        (parent.kind == BoardKind::Design && !parent.settings.page.is_child).then_some(parent.id)
    } else {
        Some(board)
    }
}

pub fn page_name(workspace: &Workspace, board: BoardId) -> Option<&str> {
    let space = space_of(workspace, board)?;
    let page = workspace.board(board)?;
    // ponytail: the legacy space canvas also serves as its first page, retaining existing links and artwork.
    Some(if board == space {
        page.settings.page.name.as_deref().unwrap_or(FIRST_PAGE)
    } else {
        &page.name
    })
}

pub fn read(workspace: &Workspace, board: BoardId) -> Option<Vec<DesignPage>> {
    let space = space_of(workspace, board)?;
    let mut pages = workspace
        .children(space)
        .into_iter()
        .filter_map(|id| workspace.board(id))
        .filter(|child| child.settings.page.is_child)
        .chain(workspace.board(space))
        .collect::<Vec<_>>();
    pages.sort_unstable_by_key(|page| (page.settings.page.index, page.id));
    Some(pages.into_iter().map(|page| DesignPage {
        board: page.id,
        name: page_name(workspace, page.id).expect("validated page").to_owned(),
        separator_before: page.settings.page.separator_before,
    }).collect())
}

pub(crate) fn apply(workspace: &mut Workspace, command: &PagesCommand) -> Result<Outcome, CommandError> {
    let board = command.board();
    let space = space_of(workspace, board).ok_or_else(|| CommandError(format!("board {board} is not a design page")))?;
    let mut pages = read(workspace, space).expect("validated design space");
    match command {
        PagesCommand::Create(request) => {
            let name = match &request.name {
                Some(name) => valid_name(name)?.to_owned(),
                None => (1..=pages.len() + 1)
                    .map(|number| format!("Page {number}"))
                    .find(|name| pages.iter().all(|page| page.name != *name))
                    .expect("one more candidate than existing pages"),
            };
            let id = workspace.add_design_page(space, &name);
            pages.push(DesignPage { board: id, name, separator_before: false });
            set_order(workspace, &pages);
            return Ok(Outcome { boards: vec![id], ..Outcome::default() });
        }
        PagesCommand::Rename(request) => {
            let name = valid_name(&request.name)?;
            if board == space {
                workspace.boards.get_mut(&space).expect("validated design space").settings.page.name = Some(name.to_owned());
            } else {
                workspace.rename(board, name);
            }
        }
        PagesCommand::Move(request) => {
            if request.before == Some(board) {
                return Ok(Outcome::default());
            }
            let source = pages.iter().position(|page| page.board == board).expect("validated page");
            let page = pages.remove(source);
            let target = match request.before {
                Some(before) => pages.iter().position(|page| page.board == before)
                    .ok_or_else(|| CommandError(format!("board {before} is not a page of design space {space}")))?,
                None => pages.len(),
            };
            pages.insert(target, page);
            set_order(workspace, &pages);
        }
        PagesCommand::Import(_) => {
            let reason = "a file import is applied by design_import::apply, with the command's stamp";
            return Err(CommandError(reason.into()));
        }
        PagesCommand::SetSeparator(request) => {
            // ponytail: the line travels with its following page instead of becoming a canvas or a separate row ID.
            workspace.boards.get_mut(&board).expect("validated page").settings.page.separator_before =
                request.separator_before;
        }
    }
    Ok(Outcome::default())
}

fn valid_name(name: &str) -> Result<&str, CommandError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CommandError("page name cannot be empty".into()));
    }
    Ok(name)
}

fn set_order(workspace: &mut Workspace, pages: &[DesignPage]) {
    for (index, page) in pages.iter().enumerate() {
        workspace.boards.get_mut(&page.board).expect("validated page").settings.page.index = index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Command, ItemKind, Stamp, V2, command};

    #[test]
    fn design_pages_are_cardless_and_order_survives_reload() {
        let mut workspace = Workspace::default();
        let project = workspace.add_project("Recipe app");
        let space = workspace.add_child(project, "Design", BoardKind::Design, V2::ZERO).unwrap();
        let stamp = Stamp::now(Author::User);
        let mut run = |cmd| command::apply(&mut workspace, &Command::DesignPages(cmd), &stamp);
        let page = run(PagesCommand::Create(CreatePage { board: space, name: None })).unwrap().boards[0];
        run(PagesCommand::Rename(RenamePage { board: space, name: "Screens".into() })).unwrap();
        run(PagesCommand::SetSeparator(SetPageSeparator { board: page, separator_before: true })).unwrap();
        run(PagesCommand::Move(MovePage { board: page, before: Some(space) })).unwrap();
        assert!(run(PagesCommand::Move(MovePage { board: page, before: Some(project) })).is_err());
        assert!(run(PagesCommand::Rename(RenamePage { board: page, name: " ".into() })).is_err());
        assert!(run(PagesCommand::Create(CreatePage { board: project, name: None })).is_err());
        let mut workspace = Workspace::from_json(&workspace.to_json()).unwrap();
        assert_eq!(read(&workspace, page).unwrap(), [
            DesignPage { board: page, name: "Page 2".into(), separator_before: true },
            DesignPage { board: space, name: "Screens".into(), separator_before: false },
        ]);
        assert_eq!(workspace.board(space).unwrap().name, "Design");
        assert_eq!(page_name(&workspace, space), Some("Screens"));
        assert_eq!(page_name(&workspace, page), Some("Page 2"));
        assert!(!workspace.board(space).unwrap().doc.items.iter().any(|item| matches!(item.kind, ItemKind::BoardRef { .. })));
        workspace.delete(space);
        assert!(workspace.board(page).is_none());
    }
}
