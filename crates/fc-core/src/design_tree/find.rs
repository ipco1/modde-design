//! Finding Design nodes by name and by path, so an agent can edit a screen someone else made without knowing ids
//! (Figma's `findAll` by name, Pencil's node search).
//!
//! - A **path** is the layer names from an outer node down to the node, joined by `/`: `Sidebar/Nav/Customers`.
//!   It may start at any level (`Nav/Customers` finds the same node), and a layer name may hold a `/` itself
//!   (`Row/Amelia Hart`): the names are joined first and the pattern is matched against the joined text.
//! - `*` matches any run of characters inside one name (no `/`), `**` any run at all: `Row/*` is every row,
//!   `Rows/**/Location` the Location cell of every row.
//! - Matching ignores case. Only design nodes count (not cards stacked in a wall).
//!
//! `design_read` takes a `path` or a `name` and gives each match its full path; `design_apply` takes a path
//! wherever it takes a node id, as long as the path names exactly one node.

use crate::model::{Document, Id, Item};
use std::collections::HashMap;

/// Most names one path walks up, so a cycle in a broken file can't hang a search.
const MAX_PATH_DEPTH: usize = 64;

/// The nodes whose path ends in a match of `pattern`, in stacking order. With `scope`, only nodes inside those.
pub fn by_path(doc: &Document, pattern: &str, scope: Option<&[Id]>) -> Vec<Id> {
    let pattern = pattern.trim().trim_matches('/').to_lowercase();
    let items = items_by_id(doc);
    candidates(doc, scope)
        .filter(|item| {
            let names = chain(&items, item);
            (0..names.len()).any(|start| glob(&pattern, &names[start..].join("/")))
        })
        .map(|item| item.id)
        .collect()
}

/// The nodes whose own name matches `pattern` (`*` for any characters), in stacking order.
pub fn by_name(doc: &Document, pattern: &str, scope: Option<&[Id]>) -> Vec<Id> {
    let pattern = pattern.trim().to_lowercase();
    candidates(doc, scope).filter(|item| glob(&pattern, &item.name.to_lowercase())).map(|item| item.id).collect()
}

/// The node's full path, from its top-level node down: `Customers/Sidebar/Nav/Customers`.
pub fn path_of(doc: &Document, id: Id) -> Option<String> {
    let items = items_by_id(doc);
    let item = items.get(&id)?;
    let names: Vec<String> = chain_names(&items, item);
    Some(names.join("/"))
}

/// The one node `path` names, or an error that says why not (none, or which ones).
pub fn resolve_path(doc: &Document, path: &str) -> Result<Id, String> {
    let found = by_path(doc, path, None);
    match found.as_slice() {
        [id] => Ok(*id),
        [] => Err(format!("no node matches `{path}`; design_read with `name` or `path` lists what is there")),
        many => {
            let listed: Vec<String> = many.iter().take(5).map(|id| id.to_string()).collect();
            Err(format!(
                "`{path}` matches {} nodes ({}…); add a parent's name to the path or use an id",
                many.len(),
                listed.join(", ")
            ))
        }
    }
}

fn items_by_id(doc: &Document) -> HashMap<Id, &Item> {
    doc.items.iter().map(|item| (item.id, item)).collect()
}

/// Design nodes inside `scope` (themselves included), or every design node.
fn candidates<'a>(doc: &'a Document, scope: Option<&[Id]>) -> impl Iterator<Item = &'a Item> {
    let inside: Option<std::collections::HashSet<Id>> =
        scope.map(|roots| roots.iter().flat_map(|root| super::subtree(doc, *root)).collect());
    doc.items
        .iter()
        .filter(move |item| item.parent.is_none() && inside.as_ref().is_none_or(|inside| inside.contains(&item.id)))
}

/// The lowercase names from the top-level node down to `item`.
fn chain(items: &HashMap<Id, &Item>, item: &Item) -> Vec<String> {
    chain_names(items, item).into_iter().map(|name| name.to_lowercase()).collect()
}

fn chain_names(items: &HashMap<Id, &Item>, item: &Item) -> Vec<String> {
    let mut names = vec![item.name.clone()];
    let mut current = super::tree_parent(item);
    for _ in 0..MAX_PATH_DEPTH {
        let Some(parent) = current.and_then(|id| items.get(&id)) else { break };
        names.push(parent.name.clone());
        current = super::tree_parent(parent);
    }
    names.reverse();
    names
}

/// Whether `text` matches `pattern`: `*` stands for any run of characters without a `/`, `**` for any run at
/// all. Both are lowercase already. Dynamic programming over characters, so it is O(pattern × text) and never
/// backtracks.
fn glob(pattern: &str, text: &str) -> bool {
    let tokens = glob_tokens(pattern);
    let text: Vec<char> = text.chars().collect();
    // matches[j]: the tokens so far match the first j characters of the text.
    let mut matches = vec![false; text.len() + 1];
    matches[0] = true;
    for token in &tokens {
        let mut next = vec![false; text.len() + 1];
        match token {
            GlobToken::Char(wanted) => {
                for j in 0..text.len() {
                    next[j + 1] = matches[j] && text[j] == *wanted;
                }
            }
            GlobToken::Star { crosses_slash } => {
                next[0] = matches[0];
                for j in 0..text.len() {
                    let extends = next[j] && (*crosses_slash || text[j] != '/');
                    next[j + 1] = matches[j + 1] || extends;
                }
            }
        }
        matches = next;
    }
    matches[text.len()]
}

enum GlobToken {
    Char(char),
    Star { crosses_slash: bool },
}

fn glob_tokens(pattern: &str) -> Vec<GlobToken> {
    let mut tokens = Vec::new();
    let mut characters = pattern.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '*' {
            tokens.push(GlobToken::Char(character));
            continue;
        }
        let crosses_slash = characters.peek() == Some(&'*');
        while characters.peek() == Some(&'*') {
            characters.next();
        }
        tokens.push(GlobToken::Star { crosses_slash });
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glob_star_matches_any_run_and_the_rest_must_match_exactly() {
        assert!(glob("row/*", "row/amelia hart"));
        assert!(!glob("row/*", "row/amelia hart/col"));
        assert!(glob("**/col/location", "rows/row/amelia hart/col/location"));
        assert!(glob("a*b*c", "axxbyyc"));
        assert!(!glob("a*b*c", "axxbyy"));
        assert!(glob("nav", "nav"));
        assert!(!glob("nav", "navs"));
        assert!(glob("*", ""));
        assert!(!glob("ab*ba", "aba"));
    }

    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};
    use crate::design_tree::{DesignApply, DesignCommand, DesignRead, read};
    use crate::workspace::{BoardId, Workspace};
    use serde_json::json;

    fn screen() -> (Workspace, BoardId) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "name": "Screen", "layout": "horizontal",
            "children": [
                { "type": "frame", "name": "Sidebar", "layout": "vertical", "children": [
                    { "type": "frame", "name": "Nav", "layout": "vertical", "children": [
                        { "type": "text", "text": "Home" },
                        { "type": "frame", "name": "Customers", "children": [{ "type": "text", "text": "Customers" }] }
                    ]}
                ]},
                { "type": "frame", "name": "Rows", "layout": "vertical", "children": [
                    { "type": "frame", "name": "Row/Amelia", "layout": "horizontal", "children": [
                        { "type": "text", "text": "Portland" }, { "type": "text", "text": "14" }]},
                    { "type": "frame", "name": "Row/Jonah", "layout": "horizontal", "children": [
                        { "type": "text", "text": "Berlin" }, { "type": "text", "text": "9" }]}
                ]}
            ]}}]);
        run(&mut workspace, board, ops).unwrap();
        (workspace, board)
    }

    fn run(workspace: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<(), String> {
        let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        command::apply(workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp).map(|_| ()).map_err(|e| e.0)
    }

    fn found(workspace: &Workspace, board: BoardId, path: &str) -> Vec<(String, Option<String>)> {
        let doc = &workspace.board(board).unwrap().doc;
        let request = DesignRead { board, path: Some(path.into()), depth: Some(0), ..Default::default() };
        read(doc, &request).unwrap().nodes.into_iter().map(|node| (node.name, node.path)).collect()
    }

    #[test]
    fn design_read_finds_a_node_by_a_path_from_any_level_and_gives_its_full_path() {
        let (workspace, board) = screen();
        let full = Some("Screen/Sidebar/Nav/Customers".to_owned());
        assert_eq!(found(&workspace, board, "Sidebar/Nav/Customers"), vec![("Customers".into(), full.clone())]);
        assert_eq!(found(&workspace, board, "nav/customers"), vec![("Customers".into(), full)]);
        assert_eq!(found(&workspace, board, "Row/Amelia/Portland").len(), 1, "a name may hold a slash");
        assert_eq!(found(&workspace, board, "Rows/**/Berlin").len(), 1);
        assert_eq!(found(&workspace, board, "Row/*").len(), 2);
        assert!(found(&workspace, board, "Nowhere").is_empty());
    }

    #[test]
    fn text_layers_are_named_after_their_words() {
        let (workspace, board) = screen();
        assert_eq!(found(&workspace, board, "Nav/Home"), vec![("Home".into(), Some("Screen/Sidebar/Nav/Home".into()))]);
    }

    #[test]
    fn design_apply_takes_a_path_where_it_takes_an_id_and_refuses_one_that_names_several_nodes() {
        let (mut workspace, board) = screen();
        let ops = json!([
            { "op": "update", "node": "Nav/Customers/Customers", "text": "Clients", "name": "Clients" },
            { "op": "move", "node": "Row/Amelia/Portland" }
        ]);
        run(&mut workspace, board, ops).unwrap();
        assert_eq!(found(&workspace, board, "Nav/Customers/Clients").len(), 1);
        let doc = &workspace.board(board).unwrap().doc;
        let row = by_path(doc, "Row/Amelia", None)[0];
        let children: Vec<&str> =
            doc.items.iter().filter(|item| item.frame == Some(row)).map(|item| item.name.as_str()).collect();
        assert_eq!(children, ["14", "Portland"]);
        let error = run(&mut workspace, board, json!([{ "op": "delete", "node": "Row/*" }])).unwrap_err();
        assert!(error.contains("matches 2 nodes"), "{error}");
        let error = run(&mut workspace, board, json!([{ "op": "delete", "node": "Nope" }])).unwrap_err();
        assert!(error.contains("no node matches `Nope`"), "{error}");
    }

    #[test]
    fn non_ascii_names_match_without_panicking() {
        assert!(glob("café*", "café crème"));
        assert!(glob("*é", "é"));
        assert!(!glob("é*é", "é"));
    }
}
