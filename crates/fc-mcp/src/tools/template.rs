//! Tools for templates (`Command::Template`, DR9): save a board as a template, apply one, rename or delete a saved
//! one, the suggestion setting, plus the reads `template_list` and `template_read` (DR16.4.8).

use super::{Desc, Tool, kind_tool, parse};
use crate::Server;
use fc_core::remote::Request;
use fc_core::templates::query::{self, TemplateListArgs, TemplateQuery, TemplateReadArgs};
use fc_core::templates::suggest::TemplateSuggestArgs;
use fc_core::templates::{
    TemplateApply, TemplateCommand, TemplateDelete, TemplateSave, TemplateSuggestionsSet, TemplateUpdate,
};
use serde_json::Value;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("template_save", Template, TemplateCommand::Save, TemplateSave),
        kind_tool!("template_apply", Template, TemplateCommand::Apply, TemplateApply),
        kind_tool!("template_update", Template, TemplateCommand::Update, TemplateUpdate),
        kind_tool!("template_delete", Template, TemplateCommand::Delete, TemplateDelete),
        kind_tool!("template_suggestions_set", Template, TemplateCommand::SuggestionsSet, TemplateSuggestionsSet),
        Tool {
            name: "template_list",
            desc: Desc::Schema("Lists the template library."),
            schema: || schemars::schema_for!(TemplateListArgs),
            run: |s, args| ask(s, TemplateQuery::List(parse::<TemplateListArgs>(args)?)),
        },
        Tool {
            name: "template_read",
            desc: Desc::Schema("Reads a template's content."),
            schema: || schemars::schema_for!(TemplateReadArgs),
            run: |s, args| ask(s, TemplateQuery::Read(parse::<TemplateReadArgs>(args)?)),
        },
        Tool {
            name: "template_suggest",
            desc: Desc::Schema("Suggests the templates the app offers on an empty board, chosen from its name and your own templates."),
            schema: || schemars::schema_for!(TemplateSuggestArgs),
            run: |s, args| ask(s, TemplateQuery::Suggest(parse::<TemplateSuggestArgs>(args)?)),
        },
    ]
}

/// MCP tool name of a template command.
pub(super) fn tool_name(cmd: &TemplateCommand) -> &'static str {
    match cmd {
        TemplateCommand::Save(_) => "template_save",
        TemplateCommand::Apply(_) => "template_apply",
        TemplateCommand::Update(_) => "template_update",
        TemplateCommand::Delete(_) => "template_delete",
        TemplateCommand::SuggestionsSet(_) => "template_suggestions_set",
    }
}

/// A template read: live from the app when it runs, else from disk.
pub(super) fn ask(server: &mut Server, template_query: TemplateQuery) -> Result<Value, String> {
    let request = Request::Templates { query: template_query.clone() };
    server.query(&request, |ws| query::run(ws, &template_query))
}
