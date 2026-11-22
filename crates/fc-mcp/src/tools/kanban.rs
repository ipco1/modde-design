//! Tools for kanbans and ticket cards (DR5.15).

use super::{Tool, kind_tool};
use fc_core::kinds::kanban::{
    KanbanColumnAdd,
    KanbanColumnDelete,
    KanbanColumnMove,
    KanbanColumnUpdate,
    KanbanTicketAdd,
    KanbanTicketAttach,
    KanbanTicketDelete,
    KanbanTicketDetach,
    KanbanTicketMove,
    KanbanTicketUpdate,
    KanbanUpdate,
};
use fc_core::kinds::KanbanCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("kanban_update", Kanban, KanbanCommand::Update, KanbanUpdate),
        kind_tool!("kanban_column_add", Kanban, KanbanCommand::ColumnAdd, KanbanColumnAdd),
        kind_tool!("kanban_column_update", Kanban, KanbanCommand::ColumnUpdate, KanbanColumnUpdate),
        kind_tool!("kanban_column_delete", Kanban, KanbanCommand::ColumnDelete, KanbanColumnDelete),
        kind_tool!("kanban_column_move", Kanban, KanbanCommand::ColumnMove, KanbanColumnMove),
        kind_tool!("kanban_ticket_add", Kanban, KanbanCommand::TicketAdd, KanbanTicketAdd),
        kind_tool!("kanban_ticket_update", Kanban, KanbanCommand::TicketUpdate, KanbanTicketUpdate),
        kind_tool!("kanban_ticket_move", Kanban, KanbanCommand::TicketMove, KanbanTicketMove),
        kind_tool!("kanban_ticket_delete", Kanban, KanbanCommand::TicketDelete, KanbanTicketDelete),
        kind_tool!("kanban_ticket_detach", Kanban, KanbanCommand::TicketDetach, KanbanTicketDetach),
        kind_tool!("kanban_ticket_attach", Kanban, KanbanCommand::TicketAttach, KanbanTicketAttach),
    ]
}

/// MCP tool name of a kanban command.
pub(super) fn tool_name(cmd: &KanbanCommand) -> &'static str {
    match cmd {
        KanbanCommand::Update(_) => "kanban_update",
        KanbanCommand::ColumnAdd(_) => "kanban_column_add",
        KanbanCommand::ColumnUpdate(_) => "kanban_column_update",
        KanbanCommand::ColumnDelete(_) => "kanban_column_delete",
        KanbanCommand::ColumnMove(_) => "kanban_column_move",
        KanbanCommand::TicketAdd(_) => "kanban_ticket_add",
        KanbanCommand::TicketUpdate(_) => "kanban_ticket_update",
        KanbanCommand::TicketMove(_) => "kanban_ticket_move",
        KanbanCommand::TicketDelete(_) => "kanban_ticket_delete",
        KanbanCommand::TicketDetach(_) => "kanban_ticket_detach",
        KanbanCommand::TicketAttach(_) => "kanban_ticket_attach",
    }
}
