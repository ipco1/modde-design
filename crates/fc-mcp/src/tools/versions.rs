//! Tools for the version history (DR11.3): list, save, compare, restore and delete versions of the project folder.
//! Versions live in `<project>/.history/`; the app also takes automatic ones (hourly while editing, before an
//! agent's big turn, before a restore). Restoring isn't a `Command` (the version is on disk), like `history_undo`.

use super::{Desc, NoArgs, Tool, parse, to_json};
use fc_core::remote::Request;
use fc_core::versions::{self, VersionCompare, VersionDelete, VersionRestore, VersionSave};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "version_list",
            desc: Desc::Hand(
                "Lists the saved versions of the project folder, newest first, like the History window's Versions tab: \
                 named ones and automatic ones (hourly while editing, before an agent's big turn, before a restore), \
                 with who saved each, when, its size and the projects it holds.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: |server, args| {
                parse::<NoArgs>(args)?;
                to_json(versions::list(server.root())?)
            },
        },
        Tool {
            name: "version_save",
            desc: Desc::Schema("Saves the project folder as a named version."),
            schema: || schemars::schema_for!(VersionSave),
            run: |server, args| {
                let save = parse::<VersionSave>(args)?;
                server.version_save(&save.name)
            },
        },
        Tool {
            name: "version_compare",
            desc: Desc::Schema("Compares a version with now."),
            schema: || schemars::schema_for!(VersionCompare),
            run: |server, args| {
                let compare = parse::<VersionCompare>(args)?;
                let root = server.root().to_owned();
                let request = Request::VersionCompare { args: compare.clone() };
                server.query(&request, |now| {
                    let version = versions::load(&root, compare.version)?;
                    to_json(versions::compare(&version, now, compare.project))
                })
            },
        },
        Tool {
            name: "version_restore",
            desc: Desc::Schema("Restores a project or one item from a version."),
            schema: || schemars::schema_for!(VersionRestore),
            run: |server, args| server.version_restore(parse::<VersionRestore>(args)?),
        },
        Tool {
            name: "version_delete",
            desc: Desc::Schema("Deletes a version for good."),
            schema: || schemars::schema_for!(VersionDelete),
            run: |server, args| {
                let delete = parse::<VersionDelete>(args)?;
                versions::delete(server.root(), delete.version)?;
                Ok(serde_json::json!({}))
            },
        },
    ]
}
