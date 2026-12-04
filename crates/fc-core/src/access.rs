//! Who may do what in a live room (DR10.1): one function, [`allows`], called for every Command that reaches a room,
//! from the app, MCP or the network alike (code-style 8.8).
//!
//! The server's check is the one that counts. The app calls the same function only to hide what the role can't do.
//! Every Command variant is listed in [`kind_of`] with no `_ =>`, so a new Command doesn't compile until someone
//! decides which role may run it.

use crate::command::Command;
use crate::trash::TrashCommand;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A member's role in a room. Ordered from the most to the least access.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Made the room, or was made owner. Edits, and manages members and invite links.
    Owner,
    /// Edits everything on the room's boards.
    Editor,
    /// Reads, comments and reacts.
    Commenter,
    /// Reads only.
    Viewer,
}

impl Role {
    /// Whether this role may invite people, change roles and remove members.
    pub fn manages_members(self) -> bool {
        self == Role::Owner
    }
}

/// What a Command does, as far as roles are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    /// Changes the boards: items, links, boards, project fields, restoring from the trash.
    Edit,
    /// Writes in a comment thread or reacts to an item.
    Comment,
    /// Belongs to one person, not to the room: the quick list and the template library live in the workspace today,
    /// so in a room they would change everyone's. Refused in a room until they move to per-person data.
    Personal,
    /// Would change the room's shape: a room holds one project, so another project can't be made inside it.
    OutsideRoom,
    /// Destroys things for good (empty the trash, delete from it): the owner only.
    OwnerOnly,
    /// Changes who is in the room. Only the room adds people (`Room::add_person`, when someone joins), and renames go
    /// through the server's member admin, so a member can't pass as someone else. Refused for every role.
    RoomOnly,
}

/// Why a Command is refused in a room. The text is shown to the person and to the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

/// Whether `role` may run `cmd` in a room.
pub fn allows(role: Role, cmd: &Command) -> Result<(), Refusal> {
    match kind_of(cmd) {
        CommandKind::OutsideRoom => {
            Err(Refusal("a live room holds one project; make the new project outside it".into()))
        }
        CommandKind::Personal => Err(Refusal("favourites and templates can't be changed in a live room yet".into())),
        CommandKind::RoomOnly => Err(Refusal("the people list is managed by the room; ask the owner".into())),
        CommandKind::OwnerOnly => match role {
            Role::Owner => Ok(()),
            _ => Err(Refusal(format!("only the owner can delete for good; a {} can't", role_name(role)))),
        },
        CommandKind::Edit => match role {
            Role::Owner | Role::Editor => Ok(()),
            Role::Commenter | Role::Viewer => Err(Refusal(format!("a {} can't edit this room", role_name(role)))),
        },
        CommandKind::Comment => match role {
            Role::Owner | Role::Editor | Role::Commenter => Ok(()),
            Role::Viewer => Err(Refusal("a viewer can't comment in this room".into())),
        },
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Editor => "editor",
        Role::Commenter => "commenter",
        Role::Viewer => "viewer",
    }
}

/// The kind of every Command variant.
pub fn kind_of(cmd: &Command) -> CommandKind {
    use Command as C;
    match cmd {
        // A branch is another project in the workspace (`branch.rs`), and a room holds one project.
        C::ProjectCreate(_) | C::Branch(_) => CommandKind::OutsideRoom,
        C::Favourite(_) | C::Template(_) => CommandKind::Personal,
        C::Comment(_) | C::Reaction(_) => CommandKind::Comment,
        C::People(_) => CommandKind::RoomOnly,
        C::Trash(TrashCommand::Delete(_) | TrashCommand::Empty(_)) => CommandKind::OwnerOnly,
        C::Trash(TrashCommand::Restore(_)) => CommandKind::Edit,
        C::BoardCreate(_)
        | C::BoardRename(_)
        | C::BoardDelete(_)
        | C::BoardMove(_)
        | C::ItemCreate(_)
        | C::PathCreate(_)
        | C::ItemUpdate(_)
        | C::ItemTransform(_)
        | C::ItemsMove(_)
        | C::ItemStyle(_)
        | C::ItemsDuplicate(_)
        | C::ItemsDelete(_)
        | C::ItemsReorder(_)
        | C::WallInsert(_)
        | C::WallDetach(_)
        | C::LinkCreate(_)
        | C::LinkUpdate(_)
        | C::LinkDelete(_)
        | C::KeySet(_)
        | C::KeyRemove(_)
        | C::Project(_)
        | C::Board(_)
        | C::Items(_)
        | C::Arrange(_)
        | C::LineCreate(_)
        | C::FrameCreate(_)
        | C::LinkStyle(_)
        | C::ImageStackCreate(_)
        | C::ImageStackSplit(_)
        | C::Page(_)
        | C::Bookmark(_)
        | C::Map(_)
        | C::File(_)
        | C::Swatch(_)
        | C::Font(_)
        | C::Todo(_)
        | C::Table(_)
        | C::Kanban(_)
        | C::Drawing(_)
        | C::Audio(_)
        | C::Link(_)
        | C::Image(_)
        | C::ImageStack(_)
        | C::Place(_)
        | C::RichText(_)
        | C::SwatchCreate(_)
        | C::ItemDescribe(_)
        | C::Label(_)
        | C::Tray(_)
        | C::Task(_)
        | C::Guide(_)
        | C::Frame(_)
        | C::Layer(_)
        | C::FreeWall(_)
        | C::Zone(_)
        | C::TextTypography(_)
        | C::Layout(_)
        | C::RulerGuide(_)
        | C::Group(_)
        | C::Polygon(_)
        | C::Paint(_)
        | C::Vector(_)
        | C::Variables(_)
        | C::Design(_)
        | C::DesignPages(_)
        | C::Motion(_) => CommandKind::Edit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::{PeopleCommand, PersonAdd};

    fn trash(op: &str) -> Command {
        serde_json::from_value(serde_json::json!({"type": "trash", "op": op, "entries": []})).expect("trash parses")
    }

    /// Any Command a plain edit may run.
    fn edit() -> Command {
        trash("restore")
    }

    #[test]
    fn owners_and_editors_edit_and_the_others_do_not() {
        assert!(allows(Role::Owner, &edit()).is_ok());
        assert!(allows(Role::Editor, &edit()).is_ok());
        assert!(allows(Role::Commenter, &edit()).is_err());
        assert!(allows(Role::Viewer, &edit()).is_err());
    }

    #[test]
    fn deleting_from_the_trash_for_good_is_the_owners() {
        for op in ["delete", "empty"] {
            let command = trash(op);
            assert!(allows(Role::Owner, &command).is_ok(), "{op}");
            assert!(allows(Role::Editor, &command).is_err(), "{op}");
        }
        assert!(allows(Role::Editor, &edit()).is_ok(), "restoring stays with editors");
    }

    #[test]
    fn the_people_list_is_the_rooms_for_every_role() {
        let add = Command::People(PeopleCommand::Add(PersonAdd { name: "Ana".into() }));
        for role in [Role::Owner, Role::Editor, Role::Commenter, Role::Viewer] {
            assert!(allows(role, &add).is_err(), "{role:?}");
        }
    }

    #[test]
    fn only_owners_manage_members() {
        assert!(Role::Owner.manages_members());
        assert!(!Role::Editor.manages_members());
    }

    #[test]
    fn roles_read_back_from_snake_case() {
        assert_eq!(serde_json::to_value(Role::Commenter).unwrap(), serde_json::json!("commenter"));
        assert_eq!(serde_json::from_value::<Role>(serde_json::json!("viewer")).unwrap(), Role::Viewer);
    }
}
