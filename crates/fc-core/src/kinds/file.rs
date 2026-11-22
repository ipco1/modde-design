//! File: any file as a downloadable card with a type icon, name and size (DR5.7). Without an asset
//! it is a placeholder waiting for a file (DR5.7.3).

use super::{error, kind_command, kind_mut, wrong_kind};
use crate::assets::{AssetId, Imported};
use crate::kinds::Audio;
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
    /// The page a PDF card shows, counted from 0 (the first page). Past the last page, the card shows the last.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub preview_page: u32,
}

fn is_zero(page: &u32) -> bool {
    *page == 0
}

/// What kind of file an attachment is, from its extension: picks the card's type icon and preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Pdf,
    Image,
    Video,
    Audio,
    Archive,
    /// Word processing and presentations.
    Document,
    Spreadsheet,
    /// Plain text, Markdown, code, data.
    Text,
    Other,
}

impl FileType {
    /// The type of a lowercase extension (`"pdf"`, `"mp3"`).
    pub fn from_extension(extension: &str) -> FileType {
        match extension {
            "pdf" => FileType::Pdf,
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "svg" | "heic" | "avif" | "psd" => {
                FileType::Image
            }
            "mp4" | "m4v" | "mov" | "webm" | "mkv" | "avi" | "ogv" => FileType::Video,
            "mp3" | "wav" | "ogg" | "oga" | "opus" | "flac" | "m4a" | "aac" | "aif" | "aiff" | "wma" => FileType::Audio,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" => FileType::Archive,
            "doc" | "docx" | "odt" | "rtf" | "pages" | "ppt" | "pptx" | "odp" | "key" | "fdx" | "fountain" => {
                FileType::Document
            }
            "xls" | "xlsx" | "ods" | "csv" | "tsv" | "numbers" => FileType::Spreadsheet,
            "txt" | "md" | "json" | "xml" | "yaml" | "yml" | "toml" | "html" | "css" | "js" | "ts" | "rs" | "py" => {
                FileType::Text
            }
            _ => FileType::Other,
        }
    }

    /// Whether a file name is a sound file, which becomes an audio card when imported (DR5.9).
    pub fn is_audio_name(file_name: &str) -> bool {
        let attachment = Attachment { file_name: file_name.to_owned(), ..Default::default() };
        attachment.file_type() == FileType::Audio
    }
}

impl Attachment {
    /// The file's type, from its extension.
    pub fn file_type(&self) -> FileType {
        FileType::from_extension(&self.extension())
    }

    /// An empty card waiting for a file (DR5.7.3).
    pub fn is_placeholder(&self) -> bool {
        self.asset.is_none()
    }

    /// Lowercase extension of the file name, for the type icon (`""` if none).
    pub fn extension(&self) -> String {
        match self.file_name.rsplit_once('.') {
            Some((stem, extension)) if !stem.is_empty() => extension.to_ascii_lowercase(),
            _ => String::new(),
        }
    }
}

/// The card an imported file becomes (a drop, a paste, the file picker, MCP `file_import`): a media card for an
/// image, GIF or video, an audio card for a sound file (DR5.9), a file card for anything else (DR5.7). Returns the
/// kind and the item's name.
pub fn imported_card(imported: &Imported) -> (ItemKind, String) {
    match imported {
        Imported::Media(asset) => {
            (ItemKind::Media { asset: asset.id.clone(), media: asset.kind }, asset.original_name.clone())
        }
        Imported::File(file) if FileType::is_audio_name(&file.file_name) => {
            let title = match file.file_name.rsplit_once('.') {
                Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
                _ => file.file_name.clone(),
            };
            let audio = Audio { asset: Some(file.id.clone()), title, ..Default::default() };
            (ItemKind::Audio(audio), file.file_name.clone())
        }
        Imported::File(file) => {
            let attachment = Attachment {
                asset: Some(file.id.clone()),
                file_name: file.file_name.clone(),
                size_bytes: file.size_bytes,
                preview_page: 0,
            };
            (ItemKind::File(attachment), file.file_name.clone())
        }
    }
}

kind_command!(
    /// Edits a file card.
    FileCommand { Update(FileUpdate) }
);

/// Renames a file card, puts a file in it (filling a placeholder or replacing the file), or picks the PDF page it
/// shows. To put a new file in, import it first with `file_import` (it returns the asset) or pass `item` there.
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
    /// The page a PDF card shows, counted from 0 (the card's page arrows in the app).
    #[serde(default)]
    pub preview_page: Option<u32>,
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
            patch::set(&mut attachment.preview_page, &update.preview_page);
            // A new file starts on its first page.
            if update.asset.is_some() && update.preview_page.is_none() {
                attachment.preview_page = 0;
            }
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

    #[test]
    fn file_types_come_from_the_extension() {
        let named = |file_name: &str| Attachment { file_name: file_name.into(), ..Default::default() };
        assert_eq!(named("Script.PDF").file_type(), FileType::Pdf);
        assert_eq!(named("theme.mp3").file_type(), FileType::Audio);
        assert_eq!(named("refs.zip").file_type(), FileType::Archive);
        assert_eq!(named("budget.xlsx").file_type(), FileType::Spreadsheet);
        assert_eq!(named("mystery.xyz").file_type(), FileType::Other);
        assert!(FileType::is_audio_name("Rain loop.WAV"));
        assert!(!FileType::is_audio_name("notes.txt"));
    }

    #[test]
    fn imported_files_become_media_audio_or_file_cards() {
        use crate::assets::{ImportedAsset, ImportedFile};
        use crate::MediaKind;
        let file = |name: &str| Imported::File(ImportedFile { id: "h.x".into(), file_name: name.into(), size_bytes: 9 });
        let (kind, name) = imported_card(&file("Howl.mp3"));
        assert!(matches!(kind, ItemKind::Audio(Audio { ref title, .. }) if title == "Howl"));
        assert_eq!(name, "Howl.mp3");
        let (kind, _) = imported_card(&file("pitch.pdf"));
        assert!(matches!(kind, ItemKind::File(Attachment { size_bytes: 9, .. })));
        let asset = ImportedAsset { id: "i.png".into(), kind: MediaKind::Image, size: None, original_name: "i.png".into() };
        assert!(matches!(imported_card(&Imported::Media(asset)).0, ItemKind::Media { .. }));
    }

    #[test]
    fn putting_a_new_file_in_a_card_starts_on_its_first_page() {
        let mut doc = Document::default();
        let card =
            Attachment { asset: Some("a.pdf".into()), file_name: "a.pdf".into(), size_bytes: 10, preview_page: 3 };
        let item = doc.add_item(ItemKind::File(card), crate::math::V2::ZERO, crate::math::v2(240.0, 72.0));
        let update = |change: FileUpdate| FileCommand::Update(FileUpdate { board: 0, item, ..change });
        apply(&mut doc, &update(FileUpdate { preview_page: Some(5), ..Default::default() })).unwrap();
        let page = |doc: &Document| match &doc.item(item).unwrap().kind {
            ItemKind::File(attachment) => attachment.preview_page,
            _ => unreachable!(),
        };
        assert_eq!(page(&doc), 5);
        apply(&mut doc, &update(FileUpdate { asset: Some(Some("b.pdf".into())), ..Default::default() })).unwrap();
        assert_eq!(page(&doc), 0);
        let bad_name = FileUpdate { file_name: Some("a/b.pdf".into()), ..Default::default() };
        assert!(apply(&mut doc, &update(bad_name)).is_err());
    }
}
