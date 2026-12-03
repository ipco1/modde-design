//! The table's Content section in the inspector: title, region (DR5.14.7), the columns with their type, currency
//! and choices (DR5.14.2), the filters in use (DR5.14.5), and CSV import and export (DR5.14.8).
//!
//! CSV files are read and written on a worker thread; the inspector picks the result up on a later frame and turns
//! an import into a `TableCsvImport` command.

use super::display::user_region;
use crate::color_picker;
use crate::theme;
use eframe::egui::{self, mutex::Mutex};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::kinds::table::cell::Region;
use fc_core::kinds::table::csv::{self, MAX_CSV_BYTES};
use fc_core::kinds::table::{
    CsvImportMode, TableColumnAdd, TableColumnDelete, TableColumnMove, TableColumnUpdate, TableCsvImport,
    TableFilterSet, TableRowAdd, TableUpdate,
};
use fc_core::kinds::{ChoiceOption, ColumnKind, Table, TableColumn, TableCommand};
use fc_core::project_info::ProjectInfo;
use fc_core::{BoardId, Command, Id};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use crate::i18n::{tr, trf};

/// Width of the name fields (screen points).
const NAME_FIELD_WIDTH: f32 = 120.0;
const CURRENCY_FIELD_WIDTH: f32 = 48.0;
/// How often the inspector looks for a finished CSV read or write.
const CSV_POLL: Duration = Duration::from_millis(100);

pub fn show(ui: &mut egui::Ui, table: &Table, item: Id, board: BoardId, edits: &mut Vec<Command>) {
    // ponytail: `Card::inspector` gets no workspace, so choice colours offer the palette without the project's own
    // colours here; the open table's cell menu has them.
    let project = ProjectInfo::default();
    let mut push = |cmd: TableCommand| edits.push(Command::Table(cmd));
    let mut title = table.title.clone();
    let title_edit = egui::TextEdit::singleline(&mut title).hint_text(tr("Table name")).desired_width(f32::INFINITY);
    if ui.add(title_edit).changed() {
        push(TableCommand::Update(TableUpdate { board, item, title: Some(title), region: None }));
    }
    region_choice(ui, table, &mut |region| {
        push(TableCommand::Update(TableUpdate { board, item, title: None, region: Some(region) }));
    });
    ui.label(egui::RichText::new(format!("{} rows", table.rows.len())).color(theme::text_secondary()));
    if ui.button(tr("Add row")).clicked() {
        push(TableCommand::RowAdd(TableRowAdd { board, item, index: None, cells: Default::default() }));
    }
    ui.separator();
    ui.label(egui::RichText::new(tr("Columns")).color(theme::text_secondary()));
    for (index, column) in table.columns.iter().enumerate() {
        column_row(ui, index, column, &project, &mut |update| push(update_command(board, item, column, update)));
        let column_move = |to: usize| TableColumnMove { board, item, column: column.id, index: to };
        ui.horizontal(|ui| {
            if index > 0 && ui.small_button(tr("Left")).clicked() {
                push(TableCommand::ColumnMove(column_move(index - 1)));
            }
            if index + 1 < table.columns.len() && ui.small_button(tr("Right")).clicked() {
                push(TableCommand::ColumnMove(column_move(index + 1)));
            }
            if ui.small_button(egui::RichText::new(tr("Delete")).color(theme::danger())).clicked() {
                push(TableCommand::ColumnDelete(TableColumnDelete { board, item, column: column.id }));
            }
        });
    }
    if ui.button(tr("Add column")).clicked() {
        let name = format!("Column {}", fc_core::formula::column_letters(table.columns.len()));
        push(TableCommand::ColumnAdd(TableColumnAdd { board, item, name, ..Default::default() }));
    }
    filters_section(ui, table, &mut |column| {
        push(TableCommand::FilterSet(TableFilterSet { board, item, column, rule: None }));
    });
    ui.separator();
    csv_section(ui, table, item, board, &mut push);
}

/// "Your region" or one of the regions the table can be written in.
fn region_choice(ui: &mut egui::Ui, table: &Table, set: &mut dyn FnMut(Option<Region>)) {
    let label = |region: Option<Region>| match region {
        Some(region) => region.tag().to_owned(),
        None => format!("Your region ({})", user_region().tag()),
    };
    egui::ComboBox::from_label("Formats")
        .selected_text(label(table.region))
        .show_ui(ui, |ui| {
            let choices = std::iter::once(None).chain(Region::ALL.into_iter().map(Some));
            for region in choices {
                if ui.selectable_label(table.region == region, label(region)).clicked() && table.region != region {
                    set(region);
                }
            }
        });
}

/// What one column row of the inspector changed.
enum ColumnChange {
    Name(String),
    Kind(ColumnKind),
    Currency(Option<String>),
    Options(Vec<ChoiceOption>),
}

fn update_command(board: BoardId, item: Id, column: &TableColumn, change: ColumnChange) -> TableCommand {
    let mut update = TableColumnUpdate { board, item, column: column.id, ..Default::default() };
    match change {
        ColumnChange::Name(name) => update.name = Some(name),
        ColumnChange::Kind(kind) => update.kind = Some(kind),
        ColumnChange::Currency(currency) => update.currency = Some(currency),
        ColumnChange::Options(options) => update.options = Some(options),
    }
    TableCommand::ColumnUpdate(update)
}

/// A column's name and type, its currency for money, its choices for status and tags.
fn column_row(
    ui: &mut egui::Ui,
    index: usize,
    column: &TableColumn,
    project: &ProjectInfo,
    change: &mut dyn FnMut(ColumnChange),
) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(fc_core::formula::column_letters(index)).color(theme::text_secondary()));
        let mut name = column.name.clone();
        let name_field = egui::TextEdit::singleline(&mut name).desired_width(NAME_FIELD_WIDTH);
        if ui.add(name_field).changed() && !name.trim().is_empty() {
            change(ColumnChange::Name(name));
        }
        egui::ComboBox::from_id_salt(("table_column_kind", column.id))
            .selected_text(column.kind.label())
            .show_ui(ui, |ui| {
                for kind in ColumnKind::ALL {
                    if ui.selectable_label(column.kind == kind, kind.label()).clicked() && column.kind != kind {
                        change(ColumnChange::Kind(kind));
                    }
                }
            });
    });
    if column.kind == ColumnKind::Currency {
        currency_field(ui, column, change);
    }
    if column.kind.has_options() {
        options_editor(ui, column, project, change);
    }
}

/// The currency code; it is stored once it is three letters (or cleared to follow the region).
fn currency_field(ui: &mut egui::Ui, column: &TableColumn, change: &mut dyn FnMut(ColumnChange)) {
    ui.horizontal(|ui| {
        ui.label(tr("Currency"));
        let id = egui::Id::unique(("table_currency", column.id));
        let typed = ui.data(|data| data.get_temp::<String>(id));
        let mut code = typed.unwrap_or_else(|| column.currency.clone().unwrap_or_default());
        let field = egui::TextEdit::singleline(&mut code).hint_text("EUR").desired_width(CURRENCY_FIELD_WIDTH);
        let response = ui.add(field);
        if response.changed() {
            code = code.to_ascii_uppercase();
            let is_code = code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase());
            if is_code {
                change(ColumnChange::Currency(Some(code.clone())));
            } else if code.is_empty() {
                change(ColumnChange::Currency(None));
            }
        }
        if response.has_focus() {
            ui.data_mut(|data| data.insert_temp(id, code));
        } else {
            ui.data_mut(|data| data.remove::<String>(id));
        }
    });
}

/// The choices of a status or tags column: each with its name, colour and delete; then "Add choice".
fn options_editor(
    ui: &mut egui::Ui,
    column: &TableColumn,
    project: &ProjectInfo,
    change: &mut dyn FnMut(ColumnChange),
) {
    let mut options = column.options.clone();
    let mut is_changed = false;
    let mut removed = None;
    for (index, option) in options.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let mut name = option.name.clone();
            let is_name_ok = |name: &str| !name.trim().is_empty() && !name.contains(',');
            let name_field = egui::TextEdit::singleline(&mut name).desired_width(NAME_FIELD_WIDTH);
            if ui.add(name_field).changed() && is_name_ok(&name) {
                option.name = name;
                is_changed = true;
            }
            ui.menu_button("Colour", |ui| {
                let mut color = option.color.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
                if color_picker::pick(ui, &mut color, project) {
                    option.color = Some(color);
                    is_changed = true;
                }
                if ui.button(tr("No colour")).clicked() {
                    option.color = None;
                    is_changed = true;
                    ui.close();
                }
            });
            if ui.small_button(tr("Remove")).clicked() {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        options.remove(index);
        is_changed = true;
    }
    if ui.small_button(tr("Add choice")).clicked() {
        options.push(ChoiceOption::named(&new_choice_name(&options)));
        is_changed = true;
    }
    let is_unique =
        options.iter().enumerate().all(|(i, option)| options[..i].iter().all(|other| other.name != option.name));
    if is_changed && is_unique {
        change(ColumnChange::Options(options));
    }
}

/// "Choice 1", "Choice 2", ...: the first such name the column doesn't have yet.
fn new_choice_name(options: &[ChoiceOption]) -> String {
    let is_free = |name: &String| options.iter().all(|option| option.name != *name);
    (1..).map(|n| format!("Choice {n}")).find(is_free).unwrap_or_default()
}

fn filters_section(ui: &mut egui::Ui, table: &Table, clear: &mut dyn FnMut(fc_core::ids::ColumnId)) {
    if table.filters.is_empty() {
        return;
    }
    ui.separator();
    ui.label(egui::RichText::new(tr("Filters")).color(theme::text_secondary()));
    for filter in &table.filters {
        let name = table.columns.iter().find(|c| c.id == filter.column).map_or("Column", |c| c.name.as_str());
        ui.horizontal(|ui| {
            ui.label(format!("{name}: {}", describe(&filter.rule)));
            if ui.small_button(tr("Clear")).clicked() {
                clear(filter.column);
            }
        });
    }
}

fn describe(rule: &fc_core::kinds::FilterRule) -> String {
    use fc_core::kinds::FilterRule;
    match rule {
        FilterRule::Contains { text } => format!("contains “{text}”"),
        FilterRule::Is { value } => format!("is {value}"),
        FilterRule::Between { min, max } => {
            format!("from {} to {}", min.as_deref().unwrap_or("…"), max.as_deref().unwrap_or("…"))
        }
        FilterRule::IsEmpty => "is empty".to_owned(),
        FilterRule::IsNotEmpty => "is not empty".to_owned(),
    }
}

// ------------------------------------------------------------------ CSV

/// A CSV read or write running on a worker, kept in egui's memory under the table.
#[derive(Clone, Default)]
struct CsvJob(Arc<Mutex<Option<CsvResult>>>, Arc<Mutex<bool>>);

/// What a finished CSV job gives back.
#[derive(Clone)]
enum CsvResult {
    Read(Result<String, String>),
    Written(Result<PathBuf, String>),
}

/// The import options the user picked, kept with the job.
#[derive(Clone, Copy)]
struct ImportOptions {
    has_header: bool,
    mode: CsvImportMode,
}

impl Default for ImportOptions {
    fn default() -> Self {
        ImportOptions { has_header: true, mode: CsvImportMode::Replace }
    }
}

fn csv_section(ui: &mut egui::Ui, table: &Table, item: Id, board: BoardId, push: &mut dyn FnMut(TableCommand)) {
    let job_id = egui::Id::unique(("table_csv_job", board, item));
    let options_id = egui::Id::unique(("table_csv_options", board, item));
    let message_id = egui::Id::unique(("table_csv_message", board, item));
    let job: CsvJob = ui.data_mut(|data| data.get_temp_mut_or_default::<CsvJob>(job_id).clone());
    let mut options: ImportOptions = ui.data(|data| data.get_temp(options_id)).unwrap_or_default();
    ui.label(egui::RichText::new("CSV").color(theme::text_secondary()));
    ui.checkbox(&mut options.has_header, tr("First line names the columns"));
    ui.horizontal(|ui| {
        ui.radio_value(&mut options.mode, CsvImportMode::Replace, tr("Replace the table"));
        ui.radio_value(&mut options.mode, CsvImportMode::Append, tr("Add rows"));
    });
    ui.data_mut(|data| data.insert_temp(options_id, options));
    let is_running = *job.1.lock();
    ui.horizontal(|ui| {
        if ui.add_enabled(!is_running, egui::Button::new(tr("Import CSV…"))).clicked() {
            start_read(&job);
        }
        if ui.add_enabled(!is_running, egui::Button::new(tr("Export CSV…"))).clicked() {
            start_write(&job, &table.title, csv::export(table));
        }
    });
    if is_running {
        ui.ctx().request_repaint_after(CSV_POLL);
    }
    let finished = job.0.lock().take();
    let message = match finished {
        Some(CsvResult::Read(Ok(text))) => {
            let import = TableCsvImport { board, item, csv: text, has_header: options.has_header, mode: options.mode };
            push(TableCommand::CsvImport(import));
            None
        }
        Some(CsvResult::Read(Err(error)) | CsvResult::Written(Err(error))) => Some(error),
        Some(CsvResult::Written(Ok(path))) => Some(trf("Saved {}", &[&path.display()])),
        None => ui.data(|data| data.get_temp::<String>(message_id)),
    };
    if let Some(message) = message {
        ui.label(egui::RichText::new(&message).color(theme::text_secondary()));
        ui.data_mut(|data| data.insert_temp(message_id, message));
    }
}

/// Picks a CSV file and reads it on a worker (at most `MAX_CSV_BYTES`).
fn start_read(job: &CsvJob) {
    // ponytail: blocking dialog, like the other file pickers (`import.rs`).
    let dialog = rfd::FileDialog::new().set_title("Import CSV").add_filter("CSV", &["csv", "CSV", "txt"]);
    let Some(path) = dialog.pick_file() else { return };
    let job = job.clone();
    *job.1.lock() = true;
    std::thread::spawn(move || {
        let result = read_capped(&path);
        *job.0.lock() = Some(CsvResult::Read(result));
        *job.1.lock() = false;
    });
}

fn read_capped(path: &std::path::Path) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAX_CSV_BYTES).unwrap_or(u64::MAX) + 1;
    file.take(limit).read_to_end(&mut bytes).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    if bytes.len() > MAX_CSV_BYTES {
        return Err(format!("{} is over {} MB", path.display(), MAX_CSV_BYTES / (1024 * 1024)));
    }
    String::from_utf8(bytes).map_err(|_| format!("{} isn't UTF-8 text", path.display()))
}

/// Picks where to save and writes the CSV on a worker.
fn start_write(job: &CsvJob, title: &str, text: String) {
    let name = if title.trim().is_empty() { "table".to_owned() } else { title.trim().replace(['/', '\\'], "-") };
    // ponytail: blocking dialog, like the other file pickers (`import.rs`).
    let dialog = rfd::FileDialog::new().set_title("Export CSV").set_file_name(format!("{name}.csv"));
    let Some(path) = dialog.save_file() else { return };
    let job = job.clone();
    *job.1.lock() = true;
    std::thread::spawn(move || {
        let written = std::fs::write(&path, text);
        let result = written.map(|()| path.clone()).map_err(|e| format!("Couldn't save {}: {e}", path.display()));
        *job.0.lock() = Some(CsvResult::Written(result));
        *job.1.lock() = false;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_choice_takes_the_first_free_name() {
        let options = vec![ChoiceOption::named("Choice 1"), ChoiceOption::named("Choice 3")];
        assert_eq!(new_choice_name(&options), "Choice 2");
    }

    #[test]
    fn a_csv_over_the_limit_is_refused() {
        let path = std::env::temp_dir().join(format!("fc-table-csv-{}.csv", std::process::id()));
        std::fs::write(&path, vec![b'a'; MAX_CSV_BYTES + 1]).unwrap();
        assert!(read_capped(&path).is_err());
        std::fs::write(&path, "Shot,Length\nGate,12\n").unwrap();
        assert_eq!(read_capped(&path).unwrap(), "Shot,Length\nGate,12\n");
        std::fs::remove_file(&path).unwrap();
    }
}
