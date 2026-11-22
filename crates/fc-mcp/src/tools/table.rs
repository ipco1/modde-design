//! Tools for tables (DR5.14): one per `TableCommand`, plus `table_csv_export`, which reads a table as CSV.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::kinds::table::{
    TableCellSet,
    TableCellsStyle,
    TableColumnAdd,
    TableColumnDelete,
    TableColumnMove,
    TableColumnUpdate,
    TableCsvImport,
    TableFilterSet,
    TableMerge,
    TableRowAdd,
    TableRowDelete,
    TableRowMove,
    TableRowPageAttach,
    TableRowPageCreate,
    TableSort,
    TableSplit,
    TableUpdate,
    csv,
};
use fc_core::kinds::TableCommand;
use fc_core::query::{self, BoardView};
use fc_core::remote::Request;
use fc_core::{BoardId, Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which table to export.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableCsvExportArgs {
    pub board: BoardId,
    pub item: Id,
}

/// What `table_csv_export` returns.
#[derive(Serialize)]
struct CsvExport {
    csv: String,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("table_update", Table, TableCommand::Update, TableUpdate),
        kind_tool!("table_column_add", Table, TableCommand::ColumnAdd, TableColumnAdd),
        kind_tool!("table_column_update", Table, TableCommand::ColumnUpdate, TableColumnUpdate),
        kind_tool!("table_column_delete", Table, TableCommand::ColumnDelete, TableColumnDelete),
        kind_tool!("table_column_move", Table, TableCommand::ColumnMove, TableColumnMove),
        kind_tool!("table_row_add", Table, TableCommand::RowAdd, TableRowAdd),
        kind_tool!("table_row_delete", Table, TableCommand::RowDelete, TableRowDelete),
        kind_tool!("table_row_move", Table, TableCommand::RowMove, TableRowMove),
        kind_tool!("table_cell_set", Table, TableCommand::CellSet, TableCellSet),
        kind_tool!("table_cells_style", Table, TableCommand::CellsStyle, TableCellsStyle),
        kind_tool!("table_merge", Table, TableCommand::Merge, TableMerge),
        kind_tool!("table_split", Table, TableCommand::Split, TableSplit),
        kind_tool!("table_sort", Table, TableCommand::Sort, TableSort),
        kind_tool!("table_filter_set", Table, TableCommand::FilterSet, TableFilterSet),
        kind_tool!("table_row_page_create", Table, TableCommand::RowPageCreate, TableRowPageCreate),
        kind_tool!("table_row_page_attach", Table, TableCommand::RowPageAttach, TableRowPageAttach),
        kind_tool!("table_csv_import", Table, TableCommand::CsvImport, TableCsvImport),
        Tool {
            name: "table_csv_export",
            desc: Desc::Hand(
                "Reads a table as CSV, like the table menu's Export CSV…: a header of column names, then one line per \
                 row. Formulas are written as their result, text as plain text, dates in ISO form and numbers with a \
                 `.` decimal point. Filters don't hide rows here.",
            ),
            schema: || schemars::schema_for!(TableCsvExportArgs),
            run: |server, args| {
                let args = parse::<TableCsvExportArgs>(args)?;
                // Read the board the way board_read does, so live mode exports what the app shows.
                let view = server.query(&Request::Read { board: args.board }, |ws| {
                    let view = query::board_read(ws, args.board);
                    view.ok_or_else(|| format!("board {} does not exist", args.board)).and_then(to_json)
                })?;
                let view: BoardView = serde_json::from_value(view).map_err(|e| format!("unreadable board: {e}"))?;
                match view.items.iter().find(|item| item.id == args.item).map(|item| &item.kind) {
                    Some(ItemKind::Table(table)) => to_json(CsvExport { csv: csv::export(table) }),
                    Some(other) => Err(format!("item {} is a {}, not a table", args.item, other.label())),
                    None => Err(format!("item {} does not exist on board {}", args.item, args.board)),
                }
            },
        },
    ]
}

/// MCP tool name of a table command.
pub(super) fn tool_name(cmd: &TableCommand) -> &'static str {
    match cmd {
        TableCommand::Update(_) => "table_update",
        TableCommand::ColumnAdd(_) => "table_column_add",
        TableCommand::ColumnUpdate(_) => "table_column_update",
        TableCommand::ColumnDelete(_) => "table_column_delete",
        TableCommand::ColumnMove(_) => "table_column_move",
        TableCommand::RowAdd(_) => "table_row_add",
        TableCommand::RowDelete(_) => "table_row_delete",
        TableCommand::RowMove(_) => "table_row_move",
        TableCommand::CellSet(_) => "table_cell_set",
        TableCommand::CellsStyle(_) => "table_cells_style",
        TableCommand::Merge(_) => "table_merge",
        TableCommand::Split(_) => "table_split",
        TableCommand::Sort(_) => "table_sort",
        TableCommand::FilterSet(_) => "table_filter_set",
        TableCommand::RowPageCreate(_) => "table_row_page_create",
        TableCommand::RowPageAttach(_) => "table_row_page_attach",
        TableCommand::CsvImport(_) => "table_csv_import",
    }
}
