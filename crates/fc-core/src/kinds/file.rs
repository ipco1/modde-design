//! File: any file as a downloadable card with a type icon, name and size (DR5.7). Without an asset
//! it is a placeholder waiting for a file (DR5.7.3).

use super::{error, kind_command, kind_mut, wrong_kind};
use crate::assets::AssetId;
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Named attachment so it doesn't read like `std::fs::File`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    /// The file in `assets/`. `None` = an empty placeholder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<AssetId>,
    /// The original file name, shown on the card and used when downloading.
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub size_bytes: u64,
}

impl Attachment {
    /// Lowercase extension of the file name, for the type icon (`""` if none).
    pub fn extension(&self) -> String {
        match self.file_name.rsplit_once('.') {
            Some((stem, extension)) if !stem.is_empty() => extension.to_ascii_lowercase(),
            _ => String::new(),
        }
    }
}

kind_command!(
    /// Edits a file card.
    FileCommand { Update(FileUpdate) }
);

/// Renames a file card, or puts a file in it (filling a placeholder or replacing the file).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FileUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub file_name: Option<String>,
    /// The file in `assets/`. `null` empties the card (placeholder).
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub asset: Option<Option<AssetId>>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &FileCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let attachment = match kind_mut(doc, item)? {
        ItemKind::File(attachment) => attachment,
        other => return Err(wrong_kind(item, "file card", other)),
    };
    match cmd {
        FileCommand::Update(update) => {
            if update.file_name.as_ref().is_some_and(|name| name.contains(['/', '\\'])) {
                return error("a file name can't contain / or \\");
            }
            patch::set(&mut attachment.file_name, &update.file_name);
            patch::set(&mut attachment.asset, &update.asset);
            patch::set(&mut attachment.size_bytes, &update.size_bytes);
        }
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_ignores_dotfiles_and_case() {
        let named = |file_name: &str| Attachment { file_name: file_name.into(), ..Default::default() };
        assert_eq!(named("Script.PDF").extension(), "pdf");
        assert_eq!(named(".env").extension(), "");
        assert_eq!(named("README").extension(), "");
    }
}
