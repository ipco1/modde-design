//! Tools for link cards and web videos (DR5.4, DR5.8.1), plus `url_add`, which turns any pasted URL into the
//! right card (link, web video, map or image).

use super::{Desc, Tool, kind_tool, parse};
use crate::web::{self, PreviewFetch, UrlAdd};
use fc_core::kinds::BookmarkCommand;
use fc_core::kinds::bookmark::BookmarkUpdate;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("bookmark_update", Bookmark, BookmarkCommand::Update, BookmarkUpdate),
        Tool {
            name: "url_add",
            desc: Desc::Schema("Adds a URL to a board as a link, web video, map or image card."),
            schema: || schemars::schema_for!(UrlAdd),
            run: |server, args| web::url_add(server, parse::<UrlAdd>(args)?),
        },
        Tool {
            name: "bookmark_preview_fetch",
            desc: Desc::Hand(
                "Fetches a link card's preview again from the web, like \"Refresh preview\" in the inspector: the \
                 page's title, description, preview image and icon (for a web video: its title, channel and \
                 thumbnail). What the page doesn't have stays as it is.",
            ),
            schema: || schemars::schema_for!(PreviewFetch),
            run: |server, args| web::bookmark_preview_fetch(server, parse::<PreviewFetch>(args)?),
        },
    ]
}

/// MCP tool name of a bookmark command.
pub(super) fn tool_name(cmd: &BookmarkCommand) -> &'static str {
    match cmd {
        BookmarkCommand::Update(_) => "bookmark_update",
    }
}
