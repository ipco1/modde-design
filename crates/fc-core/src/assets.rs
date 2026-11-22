//! Media assets (images, GIFs, videos) copied into the project folder.
//!
//! OWNER: agent `core-assets`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// File name inside `<project>/assets/`, e.g. `3f9a…c1.png` (content hash + extension).
pub type AssetId = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum MediaKind {
    Image,
    Gif,
    Video,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedAsset {
    pub id: AssetId,
    pub kind: MediaKind,
    /// Pixel size if it could be read cheaply (images/GIFs). Videos: `None` (the app probes them).
    pub size: Option<(u32, u32)>,
    /// Original file name without directories, for a default caption.
    pub original_name: String,
}

#[derive(Debug)]
pub enum AssetError {
    Io(std::io::Error),
    Unsupported(String),
}

impl std::fmt::Display for AssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssetError::Io(e) => write!(f, "{e}"),
            AssetError::Unsupported(s) => write!(f, "unsupported file: {s}"),
        }
    }
}

impl From<std::io::Error> for AssetError {
    fn from(e: std::io::Error) -> Self {
        AssetError::Io(e)
    }
}

/// Number of leading bytes callers should read for [`detect_kind`].
pub const HEAD_LEN: usize = 64;

/// Container/codec family recognised from magic bytes, with its canonical extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Png,
    Jpeg,
    Webp,
    Gif,
    /// ISO base media (mp4/m4v/mov). `true` = QuickTime brand.
    IsoBmff(bool),
    /// EBML (WebM/Matroska).
    Ebml,
    Avi,
}

impl Format {
    fn sniff(head: &[u8]) -> Option<Format> {
        let at = |off: usize, magic: &[u8]| head.get(off..off + magic.len()) == Some(magic);
        if at(0, b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if at(0, &[0xFF, 0xD8, 0xFF]) {
            Some(Format::Jpeg)
        } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
            Some(Format::Gif)
        } else if at(0, b"RIFF") && at(8, b"WEBP") {
            Some(Format::Webp)
        } else if at(0, b"RIFF") && at(8, b"AVI ") {
            Some(Format::Avi)
        } else if at(4, b"ftyp") {
            Some(Format::IsoBmff(at(8, b"qt  ")))
        } else if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
            Some(Format::Ebml)
        } else {
            None
        }
    }

    fn kind(self) -> MediaKind {
        match self {
            Format::Png | Format::Jpeg | Format::Webp => MediaKind::Image,
            Format::Gif => MediaKind::Gif,
            Format::IsoBmff(_) | Format::Ebml | Format::Avi => MediaKind::Video,
        }
    }

    /// Extensions that are a correct name for this format (first = canonical).
    fn exts(self) -> &'static [&'static str] {
        match self {
            Format::Png => &["png"],
            Format::Jpeg => &["jpg"],
            Format::Webp => &["webp"],
            Format::Gif => &["gif"],
            Format::IsoBmff(true) => &["mov", "mp4", "m4v"],
            Format::IsoBmff(false) => &["mp4", "m4v", "mov"],
            Format::Ebml => &["webm", "mkv"],
            Format::Avi => &["avi"],
        }
    }
}

/// Lowercase extension with `jpeg` folded into `jpg`.
fn normalize_ext(ext: &str) -> String {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    if e == "jpeg" { "jpg".to_owned() } else { e }
}

fn kind_from_ext(ext: &str) -> Option<MediaKind> {
    match normalize_ext(ext).as_str() {
        "png" | "jpg" | "webp" | "bmp" | "svg" => Some(MediaKind::Image),
        "gif" => Some(MediaKind::Gif),
        "mp4" | "m4v" | "mov" | "webm" | "mkv" | "avi" => Some(MediaKind::Video),
        _ => None,
    }
}

fn path_ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).map(normalize_ext).unwrap_or_default()
}

/// Kind + stored extension. Magic bytes win; the original extension is kept only if it fits them.
fn classify(head: &[u8], ext: &str) -> Option<(MediaKind, String)> {
    let ext = normalize_ext(ext);
    match Format::sniff(head) {
        Some(f) => {
            let exts = f.exts();
            let chosen = if exts.contains(&ext.as_str()) { ext } else { exts[0].to_owned() };
            Some((f.kind(), chosen))
        }
        None if crate::svg::looks_like_svg(head) => Some((MediaKind::Image, "svg".to_owned())),
        None => kind_from_ext(&ext).map(|k| (k, ext)),
    }
}

/// An SVG is stored sanitised (DR5.5.8, `svg.rs`): the stored bytes are the clean copy.
fn sanitized_svg(bytes: &[u8], name: &str) -> Result<Vec<u8>, AssetError> {
    crate::svg::sanitize(bytes)
        .map(String::into_bytes)
        .map_err(|e| AssetError::Unsupported(format!("{name}: {e}")))
}

/// Detects the media kind from magic bytes, falling back to the extension. `None` = not media.
pub fn detect_kind(path: &Path, head: &[u8]) -> Option<MediaKind> {
    let svg = crate::svg::looks_like_svg(head).then_some(MediaKind::Image);
    Format::sniff(head).map(Format::kind).or(svg).or_else(|| kind_from_ext(&path_ext(path)))
}

fn read_head(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::with_capacity(HEAD_LEN);
    std::fs::File::open(path)?.take(HEAD_LEN as u64).read_to_end(&mut head)?;
    Ok(head)
}

fn make_id(hash: &blake3::Hash, ext: &str) -> AssetId {
    let hex = hash.to_hex();
    format!("{}.{ext}", &hex.as_str()[..32])
}

fn image_size(kind: MediaKind, size: imagesize::ImageResult<imagesize::ImageSize>) -> Option<(u32, u32)> {
    if kind == MediaKind::Video {
        return None;
    }
    let s = size.ok()?;
    Some((u32::try_from(s.width).ok()?, u32::try_from(s.height).ok()?))
}

/// Pixel size of a stored SVG, from its width and height or its viewBox, rounded up.
fn svg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let [width, height] = crate::svg::size(std::str::from_utf8(bytes).ok()?)?;
    Some((width.ceil() as u32, height.ceil() as u32))
}

/// Writes `target` via a temp file in the same directory + rename, so readers never see a partial file.
fn write_atomic(target: &Path, write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = target.parent().unwrap_or(Path::new("."));
    let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("asset");
    let tmp = dir.join(format!(".{name}.{}-{}.tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        write(&mut f)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn file_name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Copies `src` into `assets_dir` under a content-hash name (dedupes identical files).
pub fn import_file(assets_dir: &Path, src: &Path) -> Result<ImportedAsset, AssetError> {
    let head = read_head(src)?;
    let (kind, ext) =
        classify(&head, &path_ext(src)).ok_or_else(|| AssetError::Unsupported(src.display().to_string()))?;
    if ext == "svg" {
        // An SVG is small text, read whole and stored as its sanitised copy.
        let limit = crate::svg::MAX_SVG_BYTES as u64 + 1;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(std::fs::File::open(src)?, limit), &mut bytes)?;
        return import_bytes(assets_dir, &bytes, "svg", &file_name_of(src));
    }

    // Stream the hash so large videos are never loaded whole.
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut std::fs::File::open(src)?, &mut hasher)?;
    let id = make_id(&hasher.finalize(), &ext);

    std::fs::create_dir_all(assets_dir)?;
    let target = asset_path(assets_dir, &id);
    if !target.is_file() {
        write_atomic(&target, |out| std::io::copy(&mut std::fs::File::open(src)?, out).map(drop))?;
    }
    let size = image_size(kind, imagesize::size(&target));
    Ok(ImportedAsset { id, kind, size, original_name: file_name_of(src) })
}

/// Same as [`import_file`] for in-memory bytes (clipboard paste). `ext_hint` like "png".
pub fn import_bytes(assets_dir: &Path, bytes: &[u8], ext_hint: &str, name: &str) -> Result<ImportedAsset, AssetError> {
    let head = &bytes[..bytes.len().min(HEAD_LEN)];
    let (kind, ext) = classify(head, ext_hint).ok_or_else(|| AssetError::Unsupported(name.to_owned()))?;
    let clean_svg = if ext == "svg" { Some(sanitized_svg(bytes, name)?) } else { None };
    let bytes = clean_svg.as_deref().unwrap_or(bytes);
    let id = make_id(&blake3::hash(bytes), &ext);

    std::fs::create_dir_all(assets_dir)?;
    let target = asset_path(assets_dir, &id);
    if !target.is_file() {
        write_atomic(&target, |out| std::io::Write::write_all(out, bytes))?;
    }
    let size = if clean_svg.is_some() { svg_size(bytes) } else { image_size(kind, imagesize::blob_size(bytes)) };
    Ok(ImportedAsset { id, kind, size, original_name: name.to_owned() })
}

/// Absolute path of an asset.
pub fn asset_path(assets_dir: &Path, id: &str) -> PathBuf {
    assets_dir.join(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid 1x1 RGBA PNG.
    const PNG_1X1: [u8; 67] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
        0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D,
        0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn riff(fourcc: &[u8; 4]) -> Vec<u8> {
        let mut v = b"RIFF\x24\x00\x00\x00".to_vec();
        v.extend_from_slice(fourcc);
        v
    }

    fn ftyp(brand: &[u8; 4]) -> Vec<u8> {
        let mut v = vec![0, 0, 0, 0x18];
        v.extend_from_slice(b"ftyp");
        v.extend_from_slice(brand);
        v
    }

    #[test]
    fn detects_magic_bytes_regardless_of_extension() {
        let p = Path::new("no_extension");
        assert_eq!(detect_kind(p, &PNG_1X1), Some(MediaKind::Image));
        assert_eq!(detect_kind(p, &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]), Some(MediaKind::Image));
        assert_eq!(detect_kind(p, &riff(b"WEBP")), Some(MediaKind::Image));
        assert_eq!(detect_kind(p, b"GIF87a\x01\x00"), Some(MediaKind::Gif));
        assert_eq!(detect_kind(p, b"GIF89a\x01\x00"), Some(MediaKind::Gif));
        assert_eq!(detect_kind(p, &ftyp(b"isom")), Some(MediaKind::Video));
        assert_eq!(detect_kind(p, &ftyp(b"qt  ")), Some(MediaKind::Video));
        assert_eq!(detect_kind(p, &[0x1A, 0x45, 0xDF, 0xA3, 0x9F]), Some(MediaKind::Video));
        assert_eq!(detect_kind(p, &riff(b"AVI ")), Some(MediaKind::Video));
        // Magic beats a lying extension.
        assert_eq!(detect_kind(Path::new("clip.png"), &ftyp(b"mp42")), Some(MediaKind::Video));
        assert_eq!(detect_kind(Path::new("anim.jpg"), b"GIF89a"), Some(MediaKind::Gif));
    }

    #[test]
    fn falls_back_to_extension() {
        let junk = b"not a known header";
        for (name, kind) in [
            ("a.PNG", Some(MediaKind::Image)),
            ("a.jpeg", Some(MediaKind::Image)),
            ("a.JPG", Some(MediaKind::Image)),
            ("a.webp", Some(MediaKind::Image)),
            ("a.bmp", Some(MediaKind::Image)),
            ("a.gif", Some(MediaKind::Gif)),
            ("a.mp4", Some(MediaKind::Video)),
            ("a.m4v", Some(MediaKind::Video)),
            ("a.MOV", Some(MediaKind::Video)),
            ("a.webm", Some(MediaKind::Video)),
            ("a.mkv", Some(MediaKind::Video)),
            ("a.avi", Some(MediaKind::Video)),
            ("a.txt", None),
            ("noext", None),
        ] {
            assert_eq!(detect_kind(Path::new(name), junk), kind, "{name}");
        }
        assert_eq!(detect_kind(Path::new("a.png"), &[]), Some(MediaKind::Image));
    }

    #[test]
    fn import_dedupes_identical_content() {
        let src = tempfile::tempdir().unwrap();
        let assets = tempfile::tempdir().unwrap();
        let dir = assets.path().join("assets"); // created on demand
        let a = src.path().join("one.png");
        let b = src.path().join("two.png");
        std::fs::write(&a, PNG_1X1).unwrap();
        std::fs::write(&b, PNG_1X1).unwrap();
        let ia = import_file(&dir, &a).unwrap();
        let ib = import_file(&dir, &b).unwrap();
        assert_eq!(ia.id, ib.id);
        assert_eq!(ia.original_name, "one.png");
        assert_eq!(ib.original_name, "two.png");
        assert!(ia.id.ends_with(".png") && ia.id.len() == 32 + 4);
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 1, "one file, no temp leftovers");
        assert_eq!(std::fs::read(asset_path(&dir, &ia.id)).unwrap(), PNG_1X1);
        // Pasted bytes with the same content land on the same asset.
        let ic = import_bytes(&dir, &PNG_1X1, "png", "clipboard.png").unwrap();
        assert_eq!(ic.id, ia.id);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn normalizes_extensions() {
        let src = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let jpeg_head = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0];
        let p = src.path().join("Photo.JPEG");
        std::fs::write(&p, jpeg_head).unwrap();
        let a = import_file(dir.path(), &p).unwrap();
        assert!(a.id.ends_with(".jpg"), "{}", a.id);
        assert_eq!(a.kind, MediaKind::Image);

        // Wrong extension: the magic decides.
        let p = src.path().join("actually_a_gif.png");
        std::fs::write(&p, b"GIF89a\x01\x00\x01\x00\x00\x00\x00;").unwrap();
        let g = import_file(dir.path(), &p).unwrap();
        assert!(g.id.ends_with(".gif"), "{}", g.id);
        assert_eq!(g.kind, MediaKind::Gif);
        assert_eq!(g.size, Some((1, 1)));

        // Missing extension.
        let p = src.path().join("clip");
        std::fs::write(&p, ftyp(b"isom")).unwrap();
        let v = import_file(dir.path(), &p).unwrap();
        assert!(v.id.ends_with(".mp4"), "{}", v.id);
        assert_eq!((v.kind, v.size), (MediaKind::Video, None));

        // A compatible extension is kept (mov/m4v share the mp4 container).
        let p = src.path().join("take.MOV");
        std::fs::write(&p, ftyp(b"isom")).unwrap();
        assert!(import_file(dir.path(), &p).unwrap().id.ends_with(".mov"));

        // Bytes: ext_hint is only a fallback.
        assert!(import_bytes(dir.path(), &PNG_1X1, "jpeg", "x").unwrap().id.ends_with(".png"));
    }

    #[test]
    fn rejects_unsupported() {
        let src = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = src.path().join("notes.txt");
        std::fs::write(&p, "hello").unwrap();
        assert!(matches!(import_file(dir.path(), &p), Err(AssetError::Unsupported(_))));
        assert!(matches!(import_bytes(dir.path(), b"hello", "txt", "x"), Err(AssetError::Unsupported(_))));
        assert!(matches!(import_file(dir.path(), &src.path().join("missing.png")), Err(AssetError::Io(_))));
    }

    #[test]
    fn svgs_are_images_stored_sanitised() {
        let src = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = src.path().join("logo.svg");
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><script>alert(1)</script></svg>"#;
        std::fs::write(&p, svg).unwrap();
        let a = import_file(dir.path(), &p).unwrap();
        assert!(a.id.ends_with(".svg"), "{}", a.id);
        assert_eq!((a.kind, a.size), (MediaKind::Image, Some((40, 20))));
        let stored = std::fs::read_to_string(asset_path(dir.path(), &a.id)).unwrap();
        assert!(!stored.contains("alert"), "{stored}");
        assert_eq!(detect_kind(Path::new("x"), b"<svg xmlns"), Some(MediaKind::Image));
        let broken = src.path().join("broken.svg");
        std::fs::write(&broken, "<svg").unwrap();
        assert!(matches!(import_file(dir.path(), &broken), Err(AssetError::Unsupported(_))));
    }

    #[test]
    fn reads_png_size() {
        let src = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = src.path().join("dot.png");
        std::fs::write(&p, PNG_1X1).unwrap();
        let a = import_file(dir.path(), &p).unwrap();
        assert_eq!(a.kind, MediaKind::Image);
        assert_eq!(a.size, Some((1, 1)));
        assert_eq!(import_bytes(dir.path(), &PNG_1X1, "", "paste").unwrap().size, Some((1, 1)));
    }
}
