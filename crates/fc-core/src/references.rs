//! Commands that name project colours, fonts, people, labels or asset files. [`check`] refuses a command whose
//! references don't exist, before anything changes: a colour that is gone draws grey and a person that is gone shows
//! no name, so nothing should be saved pointing at them.
//!
//! The matches list every variant of the enums they read, so a new command or item kind doesn't compile until
//! someone decides whether it carries references. The area commands that do carry some list their own variants too.
//!
//! A command that picks a project colour (a board's colour, a line's, a kanban column's, a table's choice or cell)
//! must name one that exists. A whole item made from data (`item_create`, a paste, a template, an imported project)
//! may carry colour ids that are gone, such as a card copied from another project: it draws grey instead of failing.

use crate::board::BoardCommand;
use crate::board_settings::Background;
use crate::color::ColorRef;
use crate::command::{Command, CommandError, ItemCreate};
use crate::ids::{ColorId, FontId, LabelId, PersonId};
use crate::kinds::table::ChoiceOption;
use crate::kinds::{self, FontCommand, KanbanCommand, SwatchCommand, TableCommand, TodoCommand};
use crate::model::ItemKind;
use crate::workspace::{BoardId, Workspace};

/// Refuses `cmd` when it points at a project colour, font, person, label, asset or board that doesn't exist.
pub(crate) fn check(ws: &Workspace, cmd: &Command) -> Result<(), CommandError> {
    let refs = References { ws };
    match cmd {
        Command::ItemCreate(create) => refs.new_item(create),
        Command::LinkStyle(style) => refs.color_ref(style.color.flatten()),
        Command::Board(board) => refs.board(board),
        Command::Swatch(swatch) => refs.swatch(swatch),
        Command::Font(font) => refs.font_card(font),
        Command::Todo(todo) => refs.todo(todo),
        Command::Kanban(kanban) => refs.kanban(kanban),
        Command::Table(table) => refs.table(table),
        // These carry no project colour, font, person, label or asset to look up.
        Command::ProjectCreate(_)
        | Command::BoardCreate(_)
        | Command::BoardRename(_)
        | Command::BoardDelete(_)
        | Command::BoardMove(_)
        | Command::PathCreate(_)
        | Command::ItemUpdate(_)
        | Command::ItemTransform(_)
        | Command::ItemsMove(_)
        | Command::ItemStyle(_)
        | Command::ItemsDuplicate(_)
        | Command::ItemsDelete(_)
        | Command::ItemsReorder(_)
        | Command::WallInsert(_)
        | Command::WallDetach(_)
        | Command::LinkCreate(_)
        | Command::LinkUpdate(_)
        | Command::LinkDelete(_)
        | Command::KeySet(_)
        | Command::KeyRemove(_)
        | Command::Project(_)
        | Command::Branch(_)
        | Command::Items(_)
        | Command::Arrange(_)
        | Command::LineCreate(_)
        | Command::FrameCreate(_)
        | Command::ImageStackCreate(_)
        | Command::ImageStackSplit(_)
        | Command::Page(_)
        | Command::Bookmark(_)
        | Command::Map(_)
        | Command::File(_)
        | Command::Drawing(_)
        | Command::Comment(_)
        | Command::Audio(_)
        | Command::Link(_)
        | Command::Image(_)
        | Command::ImageStack(_)
        | Command::Place(_)
        | Command::RichText(_)
        | Command::SwatchCreate(_)
        | Command::People(_)
        | Command::ItemDescribe(_)
        | Command::Label(_)
        | Command::Tray(_)
        | Command::Reaction(_)
        | Command::Favourite(_)
        | Command::Trash(_)
        | Command::Task(_)
        | Command::Template(_)
        | Command::Guide(_)
        | Command::Frame(_)
        | Command::Layer(_)
        | Command::FreeWall(_)
        | Command::Zone(_)
        | Command::TextTypography(_)
        | Command::Layout(_)
        | Command::RulerGuide(_)
        | Command::Group(_)
        | Command::Polygon(_)
        | Command::Paint(_)
        | Command::Vector(_)
        | Command::Variables(_)
        | Command::Design(_)
        | Command::DesignPages(_)
        | Command::Motion(_) => Ok(()),
    }
}

/// The workspace the references are looked up in.
struct References<'a> {
    ws: &'a Workspace,
}

impl References<'_> {
    fn color(&self, color: ColorId) -> Result<(), CommandError> {
        match self.ws.color(color) {
            Some(_) => Ok(()),
            None => Err(CommandError(format!("colour {color} does not exist; create it with project_color_create"))),
        }
    }

    /// A project colour must exist; a palette name or a custom value always does.
    fn color_ref(&self, color: Option<ColorRef>) -> Result<(), CommandError> {
        match color {
            Some(ColorRef::Project { color }) => self.color(color),
            Some(ColorRef::Palette { .. } | ColorRef::Custom { .. }) | None => Ok(()),
        }
    }

    fn font(&self, font: FontId) -> Result<(), CommandError> {
        match self.ws.font(font) {
            Some(_) => Ok(()),
            None => Err(CommandError(format!("font {font} does not exist; create it with project_font_create"))),
        }
    }

    fn people(&self, people: impl IntoIterator<Item = PersonId>) -> Result<(), CommandError> {
        let is_known = |person: &PersonId| self.ws.people.iter().any(|known| known.id == *person);
        match people.into_iter().find(|person| !is_known(person)) {
            Some(person) => Err(CommandError(format!("person {person} is not in the people list"))),
            None => Ok(()),
        }
    }

    fn labels(&self, board: BoardId, labels: &[LabelId]) -> Result<(), CommandError> {
        let known = &self.ws.project_info(board).labels;
        match labels.iter().find(|label| !known.iter().any(|candidate| candidate.id == **label)) {
            Some(label) => Err(CommandError(format!("label {label} does not exist in this project"))),
            None => Ok(()),
        }
    }

    /// The colours of a status or tags column's choices.
    fn options(&self, options: &[ChoiceOption]) -> Result<(), CommandError> {
        options.iter().try_for_each(|option| self.color_ref(option.color))
    }

    // ---------------------------------------------------------------------------------------------- new items

    /// A new item's asset files, and what its kind names: colours, fonts, people, labels, a board.
    fn new_item(&self, create: &ItemCreate) -> Result<(), CommandError> {
        for asset in kinds::asset_ids(&create.kind) {
            kinds::image::check_asset_id(asset)?;
        }
        match &create.kind {
            ItemKind::Swatch(swatch) => self.color(swatch.color),
            ItemKind::Font(sample) => self.font(sample.font),
            ItemKind::Todo(list) => self.people(list.assignees()),
            ItemKind::Kanban(kanban) => {
                self.people(kanban.assignees())?;
                let labels: Vec<LabelId> = kanban.tickets.iter().flat_map(|ticket| ticket.labels.iter().copied()).collect();
                self.labels(create.board, &labels)
            }
            ItemKind::Ticket(ticket) => {
                self.people(ticket.assignees.iter().copied())?;
                self.labels(create.board, &ticket.labels)
            }
            ItemKind::BoardShortcut { board } => crate::board::check_shortcut_target(self.ws, *board),
            // Nothing to look up: text, shapes, media (its asset id is checked above), pages, links, maps, files,
            // image stacks, tables, drawings, comments, audio, guide steps and the design kinds.
            ItemKind::Note { .. }
            | ItemKind::Scene { .. }
            | ItemKind::Text { .. }
            | ItemKind::Rect { .. }
            | ItemKind::Ellipse
            | ItemKind::Path { .. }
            | ItemKind::Media { .. }
            | ItemKind::Wall { .. }
            | ItemKind::BoardRef { .. }
            | ItemKind::Page(_)
            | ItemKind::Bookmark(_)
            | ItemKind::Map(_)
            | ItemKind::File(_)
            | ItemKind::ImageStack(_)
            | ItemKind::Drawing(_)
            | ItemKind::Comment(_)
            | ItemKind::Table(_)
            | ItemKind::Audio(_)
            | ItemKind::GuideStep(_)
            | ItemKind::Frame(_)
            | ItemKind::FreeWall(_)
            | ItemKind::Zone(_)
            | ItemKind::Polygon(_)
            | ItemKind::Group(_)
            | ItemKind::Icon(_)
            | ItemKind::FramePreview(_) => Ok(()),
        }
    }

    // ---------------------------------------------------------------------------------------------- area commands

    /// The board's accent colour and the colour behind its items.
    fn board(&self, command: &BoardCommand) -> Result<(), CommandError> {
        match command {
            BoardCommand::Update(update) => {
                self.color_ref(update.color.flatten())?;
                match &update.background {
                    Some(Background::Color { color }) => self.color_ref(Some(*color)),
                    Some(Background::Default | Background::Image { .. }) | None => Ok(()),
                }
            }
            BoardCommand::MoveItems(_)
            | BoardCommand::Duplicate(_)
            | BoardCommand::CardRemove(_)
            | BoardCommand::CopyItems(_) => Ok(()),
        }
    }

    fn swatch(&self, command: &SwatchCommand) -> Result<(), CommandError> {
        match command {
            SwatchCommand::Update(update) => update.color.map_or(Ok(()), |color| self.color(color)),
        }
    }

    fn font_card(&self, command: &FontCommand) -> Result<(), CommandError> {
        match command {
            FontCommand::Update(update) => update.font.map_or(Ok(()), |font| self.font(font)),
        }
    }

    fn todo(&self, command: &TodoCommand) -> Result<(), CommandError> {
        match command {
            TodoCommand::TaskUpdate(update) => self.people(update.assignees.iter().flatten().copied()),
            TodoCommand::Update(_)
            | TodoCommand::TaskAdd(_)
            | TodoCommand::TaskDelete(_)
            | TodoCommand::TaskMove(_)
            | TodoCommand::TaskTransfer(_)
            | TodoCommand::ClearDone(_) => Ok(()),
        }
    }

    fn kanban(&self, command: &KanbanCommand) -> Result<(), CommandError> {
        match command {
            KanbanCommand::ColumnAdd(add) => self.color_ref(add.color),
            KanbanCommand::ColumnUpdate(update) => self.color_ref(update.color.flatten()),
            KanbanCommand::TicketUpdate(update) => {
                self.people(update.assignees.iter().flatten().copied())?;
                self.labels(update.board, update.labels.as_deref().unwrap_or_default())?;
                self.color_ref(update.color.flatten())
            }
            KanbanCommand::Update(_)
            | KanbanCommand::ColumnDelete(_)
            | KanbanCommand::ColumnMove(_)
            | KanbanCommand::TicketAdd(_)
            | KanbanCommand::TicketMove(_)
            | KanbanCommand::TicketDelete(_)
            | KanbanCommand::TicketDetach(_)
            | KanbanCommand::TicketAttach(_) => Ok(()),
        }
    }

    fn table(&self, command: &TableCommand) -> Result<(), CommandError> {
        match command {
            TableCommand::ColumnAdd(add) => self.options(&add.options),
            TableCommand::ColumnUpdate(update) => self.options(update.options.as_deref().unwrap_or_default()),
            TableCommand::CellsStyle(style) => self.color_ref(style.fill.flatten()),
            TableCommand::Update(_)
            | TableCommand::ColumnDelete(_)
            | TableCommand::ColumnMove(_)
            | TableCommand::RowAdd(_)
            | TableCommand::RowDelete(_)
            | TableCommand::RowMove(_)
            | TableCommand::CellSet(_)
            | TableCommand::Merge(_)
            | TableCommand::Split(_)
            | TableCommand::Sort(_)
            | TableCommand::FilterSet(_)
            | TableCommand::RowPageCreate(_)
            | TableCommand::RowPageAttach(_)
            | TableCommand::CsvImport(_) => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::board::BoardCommand;
    use crate::board_settings::BoardUpdate;
    use crate::command::{self, LinkStyle};
    use crate::kinds::kanban::{KanbanColumnAdd, KanbanColumnUpdate};
    use crate::kinds::table::{TableCellsStyle, TableColumnAdd};
    use crate::kinds::{Kanban, KanbanColumn};
    use crate::project_info::{ProjectColorCreate, ProjectCommand};
    use crate::v2;

    fn stamp() -> Stamp {
        Stamp::new(Author::User, 1)
    }

    fn run(ws: &mut Workspace, cmd: Command) -> Result<command::Outcome, CommandError> {
        command::apply(ws, &cmd, &stamp())
    }

    fn project_with_color() -> (Workspace, BoardId, ColorRef, ColorRef) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let create = ProjectColorCreate { project: board, hex: "#112233".into(), name: None, is_in_palette: false };
        let made = run(&mut ws, Command::Project(ProjectCommand::ColorCreate(create))).unwrap().colors[0];
        let real = ColorRef::Project { color: made };
        let missing = ColorRef::Project { color: ColorId(made.0 + 1000) };
        (ws, board, real, missing)
    }

    fn create(board: BoardId, kind: ItemKind) -> Command {
        let (pos, size, name, wall, index) = (Some(v2(0.0, 0.0)), None, None, None, None);
        Command::ItemCreate(ItemCreate { board, kind, pos, size, name, wall, index })
    }

    #[test]
    fn a_board_colour_and_background_must_be_a_project_colour_that_exists() {
        let (mut ws, board, real, missing) = project_with_color();
        let update = |color, background| {
            let update = BoardUpdate { board, color, background, ..Default::default() };
            Command::Board(BoardCommand::Update(update))
        };
        assert!(run(&mut ws, update(Some(Some(real)), Some(Background::Color { color: real }))).is_ok());
        assert!(run(&mut ws, update(Some(Some(missing)), None)).is_err());
        assert!(run(&mut ws, update(None, Some(Background::Color { color: missing }))).is_err());
        assert!(run(&mut ws, update(Some(None), None)).is_ok(), "clearing the colour looks nothing up");
    }

    #[test]
    fn a_line_colour_must_be_a_project_colour_that_exists() {
        let (mut ws, board, real, missing) = project_with_color();
        let note = |ws: &mut Workspace| match run(ws, create(board, ItemKind::Rect { radius: 0.0 })) {
            Ok(outcome) => outcome.items[0],
            Err(error) => panic!("{error}"),
        };
        let (from, to) = (note(&mut ws), note(&mut ws));
        let link = run(&mut ws, Command::LinkCreate(command::LinkCreate { board, from, to, label: None }))
            .unwrap()
            .links[0];
        let style = |color| Command::LinkStyle(LinkStyle { board, link, color: Some(Some(color)), ..Default::default() });
        assert!(run(&mut ws, style(real)).is_ok());
        let refused = run(&mut ws, style(missing)).unwrap_err();
        assert!(refused.0.contains("does not exist"), "{refused}");
    }

    #[test]
    fn a_kanban_column_colour_must_exist_when_it_is_picked_but_a_made_item_may_carry_a_gone_one() {
        let (mut ws, board, real, missing) = project_with_color();
        let kanban = |color| {
            let column = KanbanColumn { id: Default::default(), name: "Todo".into(), color: Some(color) };
            create(board, ItemKind::Kanban(Kanban { columns: vec![column], ..Default::default() }))
        };
        let item = run(&mut ws, kanban(real)).unwrap().items[0];
        assert!(run(&mut ws, kanban(missing)).is_ok(), "a card copied from another project draws grey");
        let add = |color| KanbanColumnAdd { board, item, name: "Doing".into(), index: None, color: Some(color) };
        assert!(run(&mut ws, Command::Kanban(KanbanCommand::ColumnAdd(add(real)))).is_ok());
        assert!(run(&mut ws, Command::Kanban(KanbanCommand::ColumnAdd(add(missing)))).is_err());
        let update = KanbanColumnUpdate { board, item, column: Default::default(), color: Some(Some(missing)), ..Default::default() };
        assert!(run(&mut ws, Command::Kanban(KanbanCommand::ColumnUpdate(update))).is_err());
    }

    #[test]
    fn table_choice_and_cell_colours_must_exist() {
        let (mut ws, board, real, missing) = project_with_color();
        let table = run(&mut ws, create(board, ItemKind::Table(Default::default()))).unwrap().items[0];
        let choice = |color| ChoiceOption { name: "Open".into(), color: Some(color) };
        let column = |color| TableColumnAdd {
            board,
            item: table,
            name: "State".into(),
            kind: kinds::ColumnKind::Status,
            options: vec![choice(color)],
            ..Default::default()
        };
        assert!(run(&mut ws, Command::Table(TableCommand::ColumnAdd(column(real)))).is_ok());
        assert!(run(&mut ws, Command::Table(TableCommand::ColumnAdd(column(missing)))).is_err());
        let style = |color| TableCellsStyle { board, item: table, fill: Some(Some(color)), ..Default::default() };
        assert!(run(&mut ws, Command::Table(TableCommand::CellsStyle(style(missing)))).is_err());
    }

    #[test]
    fn a_palette_colour_and_a_custom_colour_need_nothing_to_exist() {
        let refs = References { ws: &Workspace::default() };
        let palette = ColorRef::Palette { name: crate::color::palette::PaletteColor::Red };
        let custom = ColorRef::Custom { rgba: crate::model::Rgba([1, 2, 3, 255]) };
        assert!(refs.color_ref(Some(palette)).is_ok());
        assert!(refs.color_ref(Some(custom)).is_ok());
        assert!(refs.color_ref(None).is_ok());
    }
}
