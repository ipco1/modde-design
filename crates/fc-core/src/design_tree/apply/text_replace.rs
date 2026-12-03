use super::{Result, Run};
use crate::design_tree::{NodeProps, NodeRef};
use crate::{Item, ItemKind, richtext};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Bounds the expansion of a small search string into a large replacement across many matches.
const MAX_REPLACEMENT_BYTES: usize = 8 * 1024 * 1024;

/// A literal, case-sensitive replacement. Omit `node` to replace every match on the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReplaceTextOp {
    pub find: String,
    /// May be empty to delete the matched text.
    pub replacement: String,
    /// Replace the first occurrence in this layer, addressed by ID, path or batch key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeRef>,
}

/// Plain text eligible for both the app's Replace panel and the batch operation.
pub fn replaceable_text(item: &Item) -> Option<String> {
    let ItemKind::Text { text, .. } = &item.kind else { return None };
    // ponytail: bulk replacement leaves formatted text, locked layers and generated parts alone.
    // Editing a component's own text still propagates to its instances.
    if item.is_locked
        || item.parent.is_some()
        || matches!(crate::components::role(item), Some(crate::components::ComponentRole::Part(_)))
    {
        return None;
    }
    let plain = richtext::plain_text(text);
    (richtext::escape_plain(&plain) == *text).then_some(plain)
}

impl Run<'_> {
    pub(super) fn replace_text(&mut self, replace: &ReplaceTextOp) -> Result<()> {
        if replace.find.is_empty() || replace.find == replace.replacement {
            return Err("give non-empty find text and a different replacement".into());
        }
        let target = replace.node.as_ref().map(|node| self.resolve(node)).transpose()?;
        let candidates = if let Some(id) = target {
            std::slice::from_ref(self.doc.item(id).expect("resolved"))
        } else {
            self.doc.items.as_slice()
        };
        let changes: Vec<_> = candidates
            .iter()
            .filter_map(|item| Some((item.id, replaceable_text(item)?)))
            .filter(|(_, text)| text.contains(&replace.find))
            .collect();
        if changes.is_empty() {
            return Err("no matching editable plain-text layers".into());
        }
        // `set_props` keeps automatic names, text sizing, and layout behaviour identical to a normal edit.
        let mut bytes_remaining = MAX_REPLACEMENT_BYTES;
        for (id, text) in changes {
            let count = if target.is_some() { 1 } else { text.matches(&replace.find).count() };
            let bytes = text.len() - count * replace.find.len();
            let bytes = bytes.saturating_add(count.saturating_mul(replace.replacement.len()));
            bytes_remaining = bytes_remaining.checked_sub(bytes)
                .ok_or("the replacement would write more than 8 MiB of text")?;
            let text = if target.is_some() {
                text.replacen(&replace.find, &replace.replacement, 1)
            } else {
                text.replace(&replace.find, &replace.replacement)
            };
            self.set_props(id, &NodeProps { text: Some(text), ..Default::default() }, false)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};
    use crate::design_tree::{DesignApply, DesignCommand};
    use crate::{BoardKind, ItemKind, Workspace};
    use serde_json::json;

    #[test]
    fn design_replace_text_handles_one_occurrence_then_all_and_is_atomic_on_error() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Project");
        let board = ws.add_child(project, "Design", BoardKind::Design, crate::V2::ZERO).unwrap();
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        let apply = |ws: &mut Workspace, ops| {
            let apply: DesignApply = serde_json::from_value(json!({"board": board, "ops": ops})).unwrap();
            command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp)
        };
        let inserted = apply(&mut ws, json!([
            {"op": "insert", "node": {"type": "text", "key": "title", "name": "Title", "text": "Préview Préview preview"}}
        ])).unwrap();
        let read = |ws: &Workspace| {
            let item = ws.board(board).unwrap().doc.item(inserted.names["title"]).unwrap();
            let ItemKind::Text { text, .. } = &item.kind else { panic!("expected a text layer") };
            text.clone()
        };
        apply(&mut ws, json!([
            {"op": "replace_text", "node": "Title", "find": "Préview", "replacement": "Review"},
        ])).unwrap();
        assert_eq!(read(&ws), "Review Préview preview");
        assert!(apply(&mut ws, json!([
            {"op": "replace_text", "find": "Préview", "replacement": ""},
            {"op": "replace_text", "find": "", "replacement": "unexpected"},
        ])).is_err());
        assert_eq!(read(&ws), "Review Préview preview");
        apply(&mut ws, json!([
            {"op": "replace_text", "find": "Préview", "replacement": "Review"},
        ])).unwrap();
        assert_eq!(read(&ws), "Review Review preview");
    }
}
