//! Search tools (DR12): `search` (the search box and find in the board), `item_describe` (words and tags that let
//! search find an image by what it shows, DR12.3) and `search_open` (show a search in the running app).
//! `board_search` (board names only, like the sidebar) lives in `core.rs`.

use super::{Desc, Tool, command_tool, parse, to_json};
use crate::Server;
use fc_core::ids::PersonId;
use fc_core::remote::{Request, ViewCommand};
use fc_core::search::{self, LastSeen, SearchArgs, SearchOpen};
use fc_core::view_state::ViewState;
use serde_json::Value;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "search",
            desc: Desc::Schema("Searches every project like the search box (Ctrl+K)."),
            schema: || schemars::schema_for!(SearchArgs),
            run: |s, args| run_search(s, parse::<SearchArgs>(args)?),
        },
        command_tool!("item_describe", ItemDescribe, search::ItemDescribe),
        Tool {
            name: "search_open",
            desc: Desc::Schema("Live mode only: opens the app's search box with a search."),
            schema: || schemars::schema_for!(SearchOpen),
            run: |s, args| {
                let view = ViewCommand::SearchOpen(Box::new(parse::<SearchOpen>(args)?));
                s.live_only(&Request::View { view })
            },
        },
    ]
}

/// `search`: the running app answers from its index; offline, the project on disk is indexed for this call, with
/// the user's view state for "last seen" and the recents.
fn run_search(server: &mut Server, args: SearchArgs) -> Result<Value, String> {
    let root = server.root().to_path_buf();
    let request = Request::SearchItems { args: Box::new(args.clone()) };
    server.query(&request, |ws| {
        let state = ViewState::load(&root);
        let seen = LastSeen::of(state.person(PersonId::LOCAL));
        to_json(search::search(ws, &args, &seen))
    })
}
