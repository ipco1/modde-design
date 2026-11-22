//! The table tools of DR5.14 beyond rows, columns and cells (those are in `kind_tools.rs`), each called over MCP
//! with the result checked in the saved workspace. The rules themselves are tested in fc-core's `kinds/table`.

mod common;

use common::Session;
use serde_json::{Value, json};

/// A project board with a table imported from `csv`. Returns (board, table, column ids, row ids).
fn table_from_csv(session: &mut Session, csv: &str) -> (u64, u64, Vec<Value>, Vec<Value>) {
    let board = session.project();
    let table = session.create(board, json!({ "Table": { "title": "Shots" } }));
    session.ok("table_csv_import", json!({ "board": board, "item": table, "csv": csv }));
    let data = table_data(session, board, table);
    let ids = |key: &str| data[key].as_array().unwrap().iter().map(|part| part["id"].clone()).collect();
    (board, table, ids("columns"), ids("rows"))
}

fn table_data(session: &Session, board: u64, table: u64) -> Value {
    let kind = serde_json::to_value(session.item(board, table).kind).unwrap();
    kind["Table"].clone()
}

fn at(board: u64, table: u64, extra: Value) -> Value {
    let mut args = json!({ "board": board, "item": table });
    args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    args
}

#[test]
fn csv_import_and_export_round_trip_with_formula_results() {
    let mut session = Session::new();
    let (board, table, columns, rows) = table_from_csv(&mut session, "Shot,Takes\nWide,3\nClose,4\n");
    assert_eq!(table_data(&session, board, table)["columns"][1]["kind"], "number");
    let cells = json!({ "cells": { columns[1].to_string(): "=SUM(B1:B2)" } });
    let total = session.ok("table_row_add", at(board, table, cells));
    assert_eq!(rows.len(), 2);
    assert!(total["parts"][0].is_u64());
    let exported = session.ok("table_csv_export", at(board, table, json!({})));
    assert_eq!(exported["csv"], "Shot,Takes\r\nWide,3\r\nClose,4\r\n,7\r\n");
    let error = session.fail("table_csv_export", json!({ "board": board, "item": 9999 }));
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn sort_filter_merge_split_and_style_reach_the_table() {
    let mut session = Session::new();
    let (board, table, columns, rows) = table_from_csv(&mut session, "Shot,Takes\nWide,9\nClose,2\nTilt,5\n");
    session.ok("table_sort", at(board, table, json!({ "column": columns[1], "order": "ascending" })));
    let data = table_data(&session, board, table);
    let order: Vec<Value> = data["rows"].as_array().unwrap().iter().map(|row| row["id"].clone()).collect();
    assert_eq!(order, [rows[1].clone(), rows[2].clone(), rows[0].clone()]);

    let rule = json!({ "test": "between", "min": "3" });
    session.ok("table_filter_set", at(board, table, json!({ "column": columns[1], "rule": rule })));
    assert_eq!(table_data(&session, board, table)["filters"][0]["rule"]["test"], "between");

    let block = json!({ "row": rows[1], "column": columns[0], "rows": 1, "columns": 2 });
    session.ok("table_merge", at(board, table, block));
    assert_eq!(table_data(&session, board, table)["merges"][0]["columns"], 2);
    session.ok("table_split", at(board, table, json!({ "row": rows[1], "column": columns[1] })));
    assert!(table_data(&session, board, table).get("merges").is_none());

    let cells = json!([{ "row": rows[0], "column": columns[0] }]);
    let fill = json!({ "type": "palette", "name": "red" });
    session.ok("table_cells_style", at(board, table, json!({ "cells": cells, "align": "center", "fill": fill })));
    let style = &table_data(&session, board, table)["rows"][2]["styles"][columns[0].to_string()];
    assert_eq!(style["align"], "center", "{style}");
}

#[test]
fn a_rows_page_is_created_attached_and_renamed_with_the_first_cell() {
    let mut session = Session::new();
    let (board, table, columns, rows) = table_from_csv(&mut session, "Scene\nHall\n");
    let items_before = session.item_count(board);
    let created = session.ok("table_row_page_create", at(board, table, json!({ "row": rows[0] })));
    assert_eq!(session.item_count(board), items_before + 1);
    let page = created["items"][0].as_u64().unwrap();
    session.ok("page_update", json!({ "board": board, "item": page, "title": "Great hall" }));
    let data = table_data(&session, board, table);
    assert_eq!(data["rows"][0]["cells"][columns[0].to_string()], "Great hall", "renaming the page renames the row");
    session.ok("table_cell_set", at(board, table, json!({ "row": rows[0], "column": columns[0], "value": "Attic" })));
    let page_kind = serde_json::to_value(session.item(board, page).kind).unwrap();
    assert_eq!(page_kind["Page"]["title"], "Attic", "renaming the row renames the page");
    session.ok("table_row_page_attach", at(board, table, json!({ "row": rows[0], "page": null })));
    assert!(table_data(&session, board, table)["rows"][0].get("page").is_none());
}

#[test]
fn table_update_and_column_update_set_region_alignment_and_currency() {
    let mut session = Session::new();
    let (board, table, columns, _) = table_from_csv(&mut session, "Cost\n12.5\n");
    session.ok("table_update", at(board, table, json!({ "region": "es-ES" })));
    let update = json!({ "column": columns[0], "kind": "currency", "currency": "EUR", "align": "center" });
    session.ok("table_column_update", at(board, table, update));
    let data = table_data(&session, board, table);
    assert_eq!(data["region"], "es-ES");
    assert_eq!(data["columns"][0]["currency"], json!("EUR"));
    assert_eq!(data["columns"][0]["align"], json!("center"));
    let bad_currency = json!({ "column": columns[0], "currency": "euro" });
    let error = session.fail("table_column_update", at(board, table, bad_currency));
    assert!(error.contains("ISO 4217"), "{error}");
}
