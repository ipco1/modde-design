use super::*;
use crate::formula::Value;
use crate::kinds::Page;
use crate::math::{V2, v2};
use serde_json::json;

const BOARD: BoardId = 1;

fn table_of(doc: &Document, item: Id) -> &Table {
    match &doc.item(item).unwrap().kind {
        ItemKind::Table(table) => table,
        other => panic!("{other:?}"),
    }
}

/// A board with one table of the given columns (name, type) and no rows. Returns the column ids.
fn board_with_table(columns: &[(&str, ColumnKind)]) -> (Document, Id, Vec<ColumnId>) {
    let mut doc = Document::default();
    let item = doc.add_item(ItemKind::Table(Table::default()), V2::ZERO, v2(480.0, 240.0));
    let ids = columns
        .iter()
        .map(|(name, kind)| {
            let add = TableColumnAdd { board: BOARD, item, name: (*name).into(), kind: *kind, ..Default::default() };
            ColumnId(apply(&mut doc, &TableCommand::ColumnAdd(add)).unwrap().parts[0])
        })
        .collect();
    (doc, item, ids)
}

fn add_row(doc: &mut Document, item: Id, cells: &[(ColumnId, &str)]) -> RowId {
    let cells = cells.iter().map(|(column, text)| (*column, (*text).to_owned())).collect();
    let add = TableRowAdd { board: BOARD, item, index: None, cells };
    RowId(apply(doc, &TableCommand::RowAdd(add)).unwrap().parts[0])
}

fn set(doc: &mut Document, item: Id, row: RowId, column: ColumnId, value: &str) -> Result<Outcome, CommandError> {
    let set = TableCellSet { board: BOARD, item, row, column, value: value.into() };
    apply(doc, &TableCommand::CellSet(set))
}

fn column_texts(doc: &Document, item: Id, column: usize) -> Vec<String> {
    let table = table_of(doc, item);
    (0..table.rows.len()).map(|row| table.cell(row, column).to_owned()).collect()
}

#[test]
fn a_new_table_without_ids_keys_cells_by_column_position() {
    let json = json!({ "columns": [{ "name": "Scene" }, { "name": "Pages", "kind": "number" }],
        "rows": [{ "cells": { "0": "Opening", "1": "3", "7": "lost" } }] });
    let mut table: Table = serde_json::from_value(json).unwrap();
    table.prepare_new().unwrap();
    let ids: Vec<ColumnId> = table.columns.iter().map(|c| c.id).collect();
    assert_eq!(table.rows[0].cells.get(&ids[1]).map(String::as_str), Some("3"));
    assert_eq!(table.rows[0].cells.len(), 2, "a cell of no column is dropped");
    assert_ne!(table.rows[0].id, RowId(0));
}

#[test]
fn a_table_saved_before_styles_filters_and_regions_still_loads() {
    let json = json!({ "title": "Shots", "columns": [{ "id": 1, "name": "Shot", "kind": "text", "width": 160.0 }],
        "rows": [{ "id": 1, "cells": { "1": "Wide" } }] });
    let table: Table = serde_json::from_value(json).unwrap();
    assert_eq!(table.region, None);
    assert!(table.filters.is_empty() && table.rows[0].styles.is_empty());
    assert_eq!(table.columns[0].align, CellAlign::Auto);
}

#[test]
fn deleting_a_column_deletes_its_cells_and_merges() {
    let (mut doc, item, columns) = board_with_table(&[("A", ColumnKind::Text), ("B", ColumnKind::Text)]);
    let (first, second) = (columns[0], columns[1]);
    let row = add_row(&mut doc, item, &[(first, "a1"), (second, "b1")]);
    let second_row = add_row(&mut doc, item, &[]);
    let merge = TableMerge { board: BOARD, item, row, column: second, rows: 2, columns: 1 };
    apply(&mut doc, &TableCommand::Merge(merge)).unwrap();
    apply(&mut doc, &TableCommand::ColumnDelete(TableColumnDelete { board: BOARD, item, column: second })).unwrap();
    let table = table_of(&doc, item);
    assert_eq!(table.rows[0].cells, BTreeMap::from([(first, "a1".to_owned())]));
    assert!(table.merges.is_empty());
    assert!(set(&mut doc, item, second_row, second, "x").is_err());
}

#[test]
fn cell_values_are_cleaned_for_their_column_type() {
    let (mut doc, item, columns) = board_with_table(&[("Done", ColumnKind::Checkbox), ("Share", ColumnKind::Percent)]);
    let row = add_row(&mut doc, item, &[(columns[0], "yes")]);
    set(&mut doc, item, row, columns[1], "25%").unwrap();
    assert_eq!(column_texts(&doc, item, 0), ["true"]);
    assert_eq!(column_texts(&doc, item, 1), ["0.25"]);
    set(&mut doc, item, row, columns[0], "no").unwrap();
    assert!(!table_of(&doc, item).rows[0].cells.contains_key(&columns[0]), "an unchecked box is an empty cell");
}

#[test]
fn formulas_compute_over_typed_columns_and_mark_errors() {
    let (mut doc, item, columns) = board_with_table(&[("Cost", ColumnKind::Currency), ("Total", ColumnKind::Number)]);
    add_row(&mut doc, item, &[(columns[0], "10.5"), (columns[1], "=SUM(A1:A3)")]);
    add_row(&mut doc, item, &[(columns[0], "4.5"), (columns[1], "=A2/0")]);
    add_row(&mut doc, item, &[(columns[0], "nope"), (columns[1], "=IF(A1>10, \"high\", \"low\")")]);
    let values = table_of(&doc, item).evaluate();
    assert_eq!(values[0][1], Value::Number(15.0), "text in a number column is skipped by SUM over a range");
    assert_eq!(values[1][1], Value::Error(crate::formula::FormulaError::DivZero));
    assert_eq!(values[2][1], Value::Text("high".into()));
}

#[test]
fn filters_hide_rows_but_keep_their_numbers() {
    let (mut doc, item, columns) = board_with_table(&[("Shot", ColumnKind::Text), ("Takes", ColumnKind::Number)]);
    add_row(&mut doc, item, &[(columns[0], "Wide"), (columns[1], "3")]);
    add_row(&mut doc, item, &[(columns[0], "Close"), (columns[1], "9")]);
    add_row(&mut doc, item, &[(columns[0], "Wide again"), (columns[1], "=B1*4")]);
    let filter = TableFilterSet {
        board: BOARD,
        item,
        column: columns[1],
        rule: Some(FilterRule::Between { min: Some("5".into()), max: None }),
    };
    apply(&mut doc, &TableCommand::FilterSet(filter.clone())).unwrap();
    let table = table_of(&doc, item);
    assert_eq!(table.visible_rows(&table.evaluate()), [1, 2], "the formula's result (12) is filtered");
    let rule = Some(FilterRule::Contains { text: "WIDE".into() });
    let contains = TableFilterSet { column: columns[0], rule, ..filter.clone() };
    apply(&mut doc, &TableCommand::FilterSet(contains)).unwrap();
    let table = table_of(&doc, item);
    assert_eq!(table.visible_rows(&table.evaluate()), [2]);
    apply(&mut doc, &TableCommand::FilterSet(TableFilterSet { rule: None, ..filter })).unwrap();
    assert_eq!(table_of(&doc, item).filters.len(), 1, "a null rule removes that column's filter only");
}

#[test]
fn sorting_orders_rows_by_the_columns_type_with_empty_cells_last() {
    let (mut doc, item, columns) = board_with_table(&[("Status", ColumnKind::Status), ("Takes", ColumnKind::Number)]);
    let options = vec![ChoiceOption::named("To do"), ChoiceOption::named("Doing"), ChoiceOption::named("Done")];
    let options = Some(options);
    let update = TableColumnUpdate { board: BOARD, item, column: columns[0], options, ..Default::default() };
    apply(&mut doc, &TableCommand::ColumnUpdate(update)).unwrap();
    add_row(&mut doc, item, &[(columns[0], "Done"), (columns[1], "10")]);
    add_row(&mut doc, item, &[(columns[1], "9")]);
    add_row(&mut doc, item, &[(columns[0], "To do"), (columns[1], "100")]);
    let sort = TableSort { board: BOARD, item, column: columns[0], order: SortOrder::Ascending };
    apply(&mut doc, &TableCommand::Sort(sort.clone())).unwrap();
    assert_eq!(column_texts(&doc, item, 0), ["To do", "Done", ""], "statuses sort in the order of their choices");
    let by_takes = TableSort { column: columns[1], order: SortOrder::Descending, ..sort };
    apply(&mut doc, &TableCommand::Sort(by_takes)).unwrap();
    assert_eq!(column_texts(&doc, item, 1), ["100", "10", "9"], "numbers sort as numbers, not text");
}

#[test]
fn merged_blocks_cannot_overlap_and_split_by_any_covered_cell() {
    let text_columns = [("A", ColumnKind::Text), ("B", ColumnKind::Text), ("C", ColumnKind::Text)];
    let (mut doc, item, columns) = board_with_table(&text_columns);
    let rows: Vec<RowId> = (0..3).map(|_| add_row(&mut doc, item, &[])).collect();
    let merge = TableMerge { board: BOARD, item, row: rows[0], column: columns[0], rows: 2, columns: 2 };
    apply(&mut doc, &TableCommand::Merge(merge.clone())).unwrap();
    let overlapping = TableMerge { row: rows[1], column: columns[1], ..merge.clone() };
    assert!(apply(&mut doc, &TableCommand::Merge(overlapping)).is_err());
    let too_big = TableMerge { rows: 4, ..merge.clone() };
    assert!(apply(&mut doc, &TableCommand::Merge(too_big)).is_err());
    assert_eq!(table_of(&doc, item).merge_span(0, 0), Some((2, 2)));
    let sort = TableSort { board: BOARD, item, column: columns[0], order: SortOrder::Ascending };
    assert!(apply(&mut doc, &TableCommand::Sort(sort)).is_err(), "sorting would tear a block that spans rows");
    let split = TableSplit { board: BOARD, item, row: rows[1], column: columns[1] };
    apply(&mut doc, &TableCommand::Split(split.clone())).unwrap();
    assert!(table_of(&doc, item).merges.is_empty());
    assert!(apply(&mut doc, &TableCommand::Split(split)).is_err());
}

#[test]
fn cell_styles_are_kept_only_while_they_differ_from_the_default() {
    let (mut doc, item, columns) = board_with_table(&[("A", ColumnKind::Text)]);
    let row = add_row(&mut doc, item, &[]);
    let cells = vec![CellAt { row, column: columns[0] }];
    let fill = ColorRef::parse("red");
    let style = TableCellsStyle { board: BOARD, item, cells, align: Some(CellAlign::Center), fill: Some(fill) };
    apply(&mut doc, &TableCommand::CellsStyle(style.clone())).unwrap();
    let saved = table_of(&doc, item).rows[0].styles[&columns[0]];
    assert_eq!((saved.align, saved.fill), (CellAlign::Center, fill));
    let reset = TableCellsStyle { align: Some(CellAlign::Auto), fill: Some(None), ..style };
    apply(&mut doc, &TableCommand::CellsStyle(reset)).unwrap();
    assert!(table_of(&doc, item).rows[0].styles.is_empty());
}

#[test]
fn a_rows_page_and_its_first_cell_stay_equal_both_ways() {
    let (mut doc, item, columns) = board_with_table(&[("Scene", ColumnKind::Text), ("Notes", ColumnKind::Document)]);
    let row = add_row(&mut doc, item, &[(columns[0], "**Hall**")]);
    let create = TableRowPageCreate { board: BOARD, item, row };
    let page = apply(&mut doc, &TableCommand::RowPageCreate(create.clone())).unwrap().items[0];
    let page_title = |doc: &Document| match &doc.item(page).unwrap().kind {
        ItemKind::Page(page) => page.title.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(page_title(&doc), "Hall", "the title is the first cell's plain text");
    assert!(apply(&mut doc, &TableCommand::RowPageCreate(create)).is_err(), "one page per row");
    set(&mut doc, item, row, columns[0], "Attic").unwrap();
    assert_eq!(page_title(&doc), "Attic");
    if let ItemKind::Page(found) = &mut doc.item_mut(page).unwrap().kind {
        found.title = "Cellar 5*3".into();
    }
    page_title_changed(&mut doc, page);
    let table = table_of(&doc, item);
    assert_eq!(richtext::plain_text(table.cell(0, 0)), "Cellar 5*3", "the title is escaped into Markdown");
    let page_x = doc.item(page).unwrap().transform.pos.x;
    assert!(page_x > 240.0, "the page is placed right of the table");
}

#[test]
fn attaching_a_page_renames_the_row_or_the_untitled_page() {
    let (mut doc, item, columns) = board_with_table(&[("Scene", ColumnKind::Text)]);
    let row = add_row(&mut doc, item, &[(columns[0], "Hall")]);
    let attic = Page { title: "Attic".into(), ..Default::default() };
    let titled = doc.add_item(ItemKind::Page(attic), V2::ZERO, v2(240.0, 160.0));
    let untitled = doc.add_item(ItemKind::Page(Page::default()), V2::ZERO, v2(240.0, 160.0));
    let attach = |page| TableCommand::RowPageAttach(TableRowPageAttach { board: BOARD, item, row, page });
    apply(&mut doc, &attach(Some(titled))).unwrap();
    assert_eq!(column_texts(&doc, item, 0), ["Attic"]);
    apply(&mut doc, &attach(Some(untitled))).unwrap();
    let ItemKind::Page(page) = &doc.item(untitled).unwrap().kind else { panic!() };
    assert_eq!(page.title, "Attic");
    apply(&mut doc, &attach(None)).unwrap();
    assert_eq!(table_of(&doc, item).rows[0].page, None);
    assert!(apply(&mut doc, &attach(Some(item))).is_err(), "only a page can be a row's page");
}

#[test]
fn csv_import_replaces_or_appends_and_export_writes_values() {
    let (mut doc, item, _) = board_with_table(&[]);
    let csv = "Shot,Takes,Date\nWide,3,2026-11-22\n\"Close, low\",5,\n";
    let import = TableCsvImport { board: BOARD, item, csv: csv.into(), ..Default::default() };
    apply(&mut doc, &TableCommand::CsvImport(import.clone())).unwrap();
    let table = table_of(&doc, item);
    let kinds: Vec<ColumnKind> = table.columns.iter().map(|column| column.kind).collect();
    assert_eq!(kinds, [ColumnKind::Text, ColumnKind::Number, ColumnKind::DateTime]);
    assert_eq!(table.rows.len(), 2);
    let csv = "Tilt,=SUM(B1:B2)\n".into();
    let append = TableCsvImport { csv, has_header: false, mode: CsvImportMode::Append, ..import };
    apply(&mut doc, &TableCommand::CsvImport(append)).unwrap();
    let exported = csv::export(table_of(&doc, item));
    assert_eq!(exported, "Shot,Takes,Date\r\nWide,3,2026-11-22\r\n\"Close, low\",5,\r\nTilt,8,\r\n");
}

#[test]
fn csv_import_refuses_files_past_the_limits() {
    let (mut doc, item, _) = board_with_table(&[]);
    let wide = (0..=csv::MAX_IMPORT_COLUMNS).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let import = TableCsvImport { board: BOARD, item, csv: wide, ..Default::default() };
    assert!(apply(&mut doc, &TableCommand::CsvImport(import)).is_err());
}

#[test]
fn column_choices_and_currencies_are_checked() {
    let (mut doc, item, columns) = board_with_table(&[("Status", ColumnKind::Status)]);
    let update = |options: Vec<ChoiceOption>, currency: Option<Option<String>>| {
        let options = Some(options);
        let column = columns[0];
        let update = TableColumnUpdate { board: BOARD, item, column, options, currency, ..Default::default() };
        TableCommand::ColumnUpdate(update)
    };
    assert!(apply(&mut doc, &update(vec![ChoiceOption::named("a,b")], None)).is_err());
    assert!(apply(&mut doc, &update(vec![ChoiceOption::named("A"), ChoiceOption::named("A")], None)).is_err());
    assert!(apply(&mut doc, &update(vec![], Some(Some("euro".into())))).is_err());
    apply(&mut doc, &update(vec![ChoiceOption::named("A")], Some(Some("EUR".into())))).unwrap();
    assert_eq!(table_of(&doc, item).columns[0].currency.as_deref(), Some("EUR"));
}

#[test]
fn table_update_sets_and_clears_the_region() {
    let (mut doc, item, _) = board_with_table(&[]);
    let json = json!({ "board": BOARD, "item": item, "region": "es-MX" });
    let update: TableUpdate = serde_json::from_value(json).unwrap();
    apply(&mut doc, &TableCommand::Update(update)).unwrap();
    assert_eq!(table_of(&doc, item).region, Some(Region::EsMx));
    let clear: TableUpdate = serde_json::from_value(json!({ "board": BOARD, "item": item, "region": null })).unwrap();
    apply(&mut doc, &TableCommand::Update(clear)).unwrap();
    assert_eq!(table_of(&doc, item).region, None);
}
