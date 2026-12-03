//! Local Modde link activation over the live view protocol.

use super::{Desc, Tool, parse};
use fc_core::board_info::LinkOpen;
use fc_core::remote::{DocumentTabs, Request, ViewCommand};

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool {
        name: "link_open",
        desc: Desc::Schema(
            "Open a Modde link in the app, like clicking it in another program: a board, an item (selected and in view), \
             a page in the large editor, or a search (live only).",
        ),
        schema: || schemars::schema_for!(LinkOpen),
        run: |server, args| {
            let link: LinkOpen = parse(args)?;
            link.destination()?;
            server.live_only(&Request::View { view: ViewCommand::LinkOpen(link) })
        },
    }, Tool {
        name: "document_tabs",
        desc: Desc::Schema("List, open or close tabs in the current Modde workspace (live only)."),
        schema: || schemars::schema_for!(DocumentTabs),
        run: |server, args| {
            let command: DocumentTabs = parse(args)?;
            server.live_only(&Request::View { view: ViewCommand::DocumentTabs(command) })
        },
    }]
}
