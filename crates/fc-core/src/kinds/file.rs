//! File: any file as a downloadable card with a type icon, name and size (DR5.7). Without an asset
//! it is a placeholder waiting for a file (DR5.7.3).

use super::{error, kind_command, kind_mut, wrong_kind};
use crate::assets::{AssetId, Imported, MediaKind};
use crate::command::{Command, CommandError, Outcome};
use crate::kinds::audio::{Audio, AudioCommand, AudioUpdate};
use crate::model::{Document, Id, Item, ItemKind};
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
            let title = stem(&file.file_name);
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

/// Height of a file card's row with the type icon, name and size (world units).
pub const FILE_ROW_HEIGHT: f32 = 72.0;
/// Height / width of a PDF page while its real size is unknown (A4 portrait).
pub const PDF_PAGE_RATIO: f32 = 1.414;
/// Distance between the heights a file card takes (world units); its content height is rounded up to it.
const HEIGHT_GRID: f32 = 4.0;

/// Size of a new card for an imported file: a PDF card leaves room for its first page (A4 until the page is
/// rendered), so cards imported next to it don't end up under it when it grows. Other kinds take their default.
pub fn imported_card_size(kind: &ItemKind) -> crate::math::V2 {
    let default = crate::command::default_size(kind);
    match kind {
        ItemKind::File(attachment) if attachment.asset.is_some() && attachment.file_type() == FileType::Pdf => {
            let height = default.x * PDF_PAGE_RATIO + FILE_ROW_HEIGHT;
            crate::math::v2(default.x, (height / HEIGHT_GRID).ceil() * HEIGHT_GRID)
        }
        _ => default,
    }
}

kind_command!(
    /// Edits a file card.
    FileCommand { Update(FileUpdate) }
);

/// The command that puts an imported file into an existing card: a file card takes any file (filling a
/// placeholder, DR5.7.3, or replacing its file); an audio card takes a sound file as its sound or an image as its
/// cover (DR5.9). `size_bytes` is the copied file's size. Used by a drop on a placeholder, "Choose file…",
/// "Choose cover…" and MCP `file_import` with `item`.
pub fn fill_command(
    board: BoardId,
    card: &Item,
    imported: &Imported,
    size_bytes: u64,
) -> Result<Command, CommandError> {
    let item = card.id;
    match (&card.kind, imported) {
        (ItemKind::File(_), _) => {
            let (asset, file_name) = match imported {
                Imported::Media(asset) => (asset.id.clone(), asset.original_name.clone()),
                Imported::File(file) => (file.id.clone(), file.file_name.clone()),
            };
            let update = FileUpdate {
                board,
                item,
                file_name: Some(file_name),
                asset: Some(Some(asset)),
                size_bytes: Some(size_bytes),
                preview_page: None,
            };
            Ok(Command::File(FileCommand::Update(update)))
        }
        (ItemKind::Audio(_), Imported::Media(asset)) if asset.kind != MediaKind::Video => {
            let update = AudioUpdate { board, item, cover: Some(Some(asset.id.clone())), ..Default::default() };
            Ok(Command::Audio(AudioCommand::Update(update)))
        }
        (ItemKind::Audio(audio), Imported::File(file)) if FileType::is_audio_name(&file.file_name) => {
            let title = if audio.title.is_empty() { Some(stem(&file.file_name)) } else { None };
            let update = AudioUpdate { board, item, asset: Some(Some(file.id.clone())), title, ..Default::default() };
            Ok(Command::Audio(AudioCommand::Update(update)))
        }
        (ItemKind::Audio(_), _) => error("an audio card takes a sound file, or an image as its cover"),
        (other, _) => Err(wrong_kind(item, "file or audio card", other)),
    }
}

/// A file name without its extension (`Howl.mp3` → `Howl`); a dotfile keeps its name.
fn stem(file_name: &str) -> String {
    match file_name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
        _ => file_name.to_owned(),
    }
}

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
        let file = |name: &str| {
            Imported::File(ImportedFile { id: "h.x".into(), file_name: name.into(), size_bytes: 9 })
        };
        let (kind, name) = imported_card(&file("Howl.mp3"));
        assert!(matches!(kind, ItemKind::Audio(Audio { ref title, .. }) if title == "Howl"));
        assert_eq!(name, "Howl.mp3");
        let (kind, _) = imported_card(&file("pitch.pdf"));
        assert!(matches!(kind, ItemKind::File(Attachment { size_bytes: 9, .. })));
        let asset =
            ImportedAsset { id: "i.png".into(), kind: MediaKind::Image, size: None, original_name: "i.png".into() };
        assert!(matches!(imported_card(&Imported::Media(asset)).0, ItemKind::Media { .. }));
    }

    #[test]
    fn a_file_card_takes_any_file_and_an_audio_card_a_sound_or_a_cover() {
        use crate::assets::{ImportedAsset, ImportedFile};
        use crate::math::{V2, v2};
        let mut doc = Document::default();
        let placeholder = doc.add_item(ItemKind::File(Attachment::default()), V2::ZERO, v2(240.0, 72.0));
        let audio = doc.add_item(ItemKind::Audio(Audio::default()), V2::ZERO, v2(280.0, 96.0));
        let note = doc.add_item(ItemKind::Note { text: String::new() }, V2::ZERO, v2(10.0, 10.0));
        let sound = Imported::File(ImportedFile { id: "s.wav".into(), file_name: "Rain.wav".into(), size_bytes: 5 });
        let zip = Imported::File(ImportedFile { id: "z.zip".into(), file_name: "refs.zip".into(), size_bytes: 5 });
        let picture = Imported::Media(ImportedAsset {
            id: "c.png".into(),
            kind: MediaKind::Image,
            size: None,
            original_name: "c.png".into(),
        });
        let card = |id: Id| doc.item(id).unwrap();

        let filled = fill_command(0, card(placeholder), &zip, 5).unwrap();
        assert!(matches!(filled, Command::File(FileCommand::Update(FileUpdate { size_bytes: Some(5), .. }))));
        let Command::Audio(AudioCommand::Update(sound_update)) = fill_command(0, card(audio), &sound, 5).unwrap() else {
            panic!("a sound file fills an audio card");
        };
        assert_eq!(sound_update.asset, Some(Some("s.wav".into())));
        assert_eq!(sound_update.title.as_deref(), Some("Rain"));
        let Command::Audio(AudioCommand::Update(cover)) = fill_command(0, card(audio), &picture, 5).unwrap() else {
            panic!("an image is an audio card's cover");
        };
        assert_eq!(cover.cover, Some(Some("c.png".into())));
        assert!(fill_command(0, card(audio), &zip, 5).is_err());
        assert!(fill_command(0, card(note), &zip, 5).is_err());
    }

    #[test]
    fn a_new_pdf_card_leaves_room_for_its_first_page() {
        let card = |file_name: &str| {
            ItemKind::File(Attachment { asset: Some("a.x".into()), file_name: file_name.into(), ..Default::default() })
        };
        let pdf = imported_card_size(&card("pitch.pdf"));
        assert_eq!(pdf.x, 240.0);
        assert_eq!(pdf.y, 412.0, "240 × 1.414 + 72, rounded up to the 4-unit grid");
        assert_eq!(imported_card_size(&card("notes.txt")), crate::math::v2(240.0, FILE_ROW_HEIGHT));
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
