//! Tools for tables (DR5.14).

use super::{Tool, kind_tool};
use fc_core::kinds::table::{
    TableCellSet,
    TableColumnAdd,
    TableColumnDelete,
    TableColumnMove,
    TableColumnUpdate,
    TableRowAdd,
    TableRowDelete,
    TableRowMove,
    TableUpdate,
};
use fc_core::kinds::TableCommand;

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
    }
}
