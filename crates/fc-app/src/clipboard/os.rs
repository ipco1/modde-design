//! The OS clipboard side of copy and paste: what other apps get when the user copies items, and whether the OS
//! clipboard still holds exactly what we put there (the newest clipboard content always wins, see `mod.rs`).
//!
//! Other apps get the items' words, or the file path of a media card. When the copy is one image, the image itself
//! replaces that text a moment later: a worker reads and decodes the file, and [`poll_image`] hands it to the OS.

use crate::app::FrankApp;
use eframe::egui::{self, ColorImage};
use fc_core::items::Clip;
use fc_core::items::clip::item_plain_text;
use fc_core::{ItemKind, MediaKind, assets, project};
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;

/// Largest side of an image put on the OS clipboard (physical pixels). 4096² RGBA is 64 MB, held once while the
/// worker hands it over; bigger originals are scaled down for other apps (our own paste uses the original).
const COPY_IMAGE_MAX_SIDE: u32 = 4096;
/// Pixels sampled per side of a grid to recognise our image when it is pasted back.
const IMAGE_SAMPLES_PER_SIDE: usize = 8;
/// How far a sampled channel may drift: the OS may store the image in another pixel format.
const IMAGE_CHANNEL_TOLERANCE: u8 = 2;
/// How often the frame loop wakes up while the image is decoding.
const IMAGE_JOB_REPAINT: Duration = Duration::from_millis(100);
/// Text for other apps when the copied items have no words, no file and no names.
const FALLBACK_TEXT: &str = "Frankencanvas items";

/// What we last put on the OS clipboard, to recognise it when it is pasted back.
#[derive(Clone, Debug, Default)]
pub struct Fingerprint {
    text: String,
    image: Option<ImageSample>,
}

#[derive(Clone, Debug)]
struct ImageSample {
    size: [usize; 2],
    pixels: Vec<[u8; 4]>,
}

impl Fingerprint {
    pub fn of_text(text: String) -> Fingerprint {
        Fingerprint { text, image: None }
    }

    pub fn from_content(content: Content) -> Self {
        match content {
            Content::Text(text) => Self::of_text(text),
            Content::Image(image) => Self {
                text: String::new(),
                image: Some(ImageSample { size: image.size, pixels: sample(&image) }),
            },
        }
    }

    /// Whether pasted text is the text we put on the clipboard (egui-winit turns `\r\n` into `\n`).
    pub fn matches_text(&self, pasted: &str) -> bool {
        pasted.replace("\r\n", "\n") == self.text.replace("\r\n", "\n")
    }

    /// Whether a pasted image is the image we put on the clipboard.
    pub fn matches_image(&self, pasted: &ColorImage) -> bool {
        let Some(ours) = &self.image else { return false };
        if pasted.size != ours.size {
            return false;
        }
        let is_close = |a: u8, b: u8| a.abs_diff(b) <= IMAGE_CHANNEL_TOLERANCE;
        sample(pasted).iter().zip(&ours.pixels).all(|(pasted, ours)| {
            let is_clear = pasted[3] == 0 && ours[3] == 0;
            is_clear || pasted.iter().zip(ours).all(|(a, b)| is_close(*a, *b))
        })
    }

    pub fn matches(&self, content: &Content) -> bool {
        match content {
            Content::Text(text) => self.matches_text(text),
            Content::Image(image) => self.matches_image(image),
        }
    }
}

/// The colours at a fixed grid of points, unmultiplied.
fn sample(image: &ColorImage) -> Vec<[u8; 4]> {
    let [width, height] = image.size;
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let at = |index: usize, length: usize| (index * 2 + 1) * length / (IMAGE_SAMPLES_PER_SIDE * 2);
    let mut pixels = Vec::with_capacity(IMAGE_SAMPLES_PER_SIDE * IMAGE_SAMPLES_PER_SIDE);
    for row in 0..IMAGE_SAMPLES_PER_SIDE {
        for column in 0..IMAGE_SAMPLES_PER_SIDE {
            let index = at(row, height) * width + at(column, width);
            pixels.push(image.pixels[index].to_srgba_unmultiplied());
        }
    }
    pixels
}

/// The text other apps get for `clip`: the items' words and the file paths of media, else their names.
pub fn text_for(app: &FrankApp, clip: &Clip) -> String {
    let assets_dir = project::assets_dir(&app.root);
    let mut blocks: Vec<String> = Vec::new();
    for item in &clip.items {
        if let ItemKind::Media { asset, .. } = &item.kind {
            blocks.push(assets::asset_path(&assets_dir, asset).display().to_string());
        } else if let Some(words) = item_plain_text(item) {
            blocks.push(words);
        }
    }
    if blocks.is_empty() {
        blocks = clip.items.iter().map(|item| item.name.clone()).filter(|name| !name.trim().is_empty()).collect();
    }
    if blocks.is_empty() {
        return FALLBACK_TEXT.to_owned();
    }
    blocks.join("\n\n")
}

/// A worker decoding the one copied image for the OS clipboard.
pub struct ImageJob {
    worker: JoinHandle<Option<ColorImage>>,
}

/// Starts decoding the image when `clip` is exactly one image or GIF card (a GIF gives its first frame).
pub fn start_image_copy(app: &FrankApp, clip: &Clip) -> Option<ImageJob> {
    let [item] = clip.items.as_slice() else { return None };
    let ItemKind::Media { asset, media: MediaKind::Image | MediaKind::Gif } = &item.kind else { return None };
    let path: PathBuf = assets::asset_path(&project::assets_dir(&app.root), asset);
    let spawned = std::thread::Builder::new().name("fc-copy-image".to_owned()).spawn(move || decode(&path));
    // Without a worker other apps get the file path instead of the image, which still pastes as a file.
    spawned.ok().map(|worker| ImageJob { worker })
}

fn decode(path: &std::path::Path) -> Option<ColorImage> {
    let image = image::open(path).ok()?;
    let fitted = if image.width().max(image.height()) > COPY_IMAGE_MAX_SIDE {
        image.thumbnail(COPY_IMAGE_MAX_SIDE, COPY_IMAGE_MAX_SIDE)
    } else {
        image
    };
    let rgba = fitted.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

/// Hands the decoded image to the OS clipboard once the worker is done, unless the clipboard changed meanwhile
/// (the user copied something newer in another app).
pub fn poll_image(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(job) = app.clipboard_ui.image_job.take() else { return };
    if !job.worker.is_finished() {
        app.clipboard_ui.image_job = Some(job);
        ctx.request_repaint_after(IMAGE_JOB_REPAINT);
        return;
    }
    let Ok(Some(image)) = job.worker.join() else { return };
    let Some(copied) = app.clipboard_ui.copied.as_mut() else { return };
    let still_ours = read().is_some_and(|content| copied.fingerprint.matches(&content));
    if !still_ours {
        return;
    }
    copied.fingerprint.image = Some(ImageSample { size: image.size, pixels: sample(&image) });
    ctx.copy_image(image);
}

/// What the OS clipboard holds.
pub enum Content {
    Text(String),
    Image(ColorImage),
}

/// Reads the OS clipboard: its text if it has some, else its image. `None` when it is empty or unreadable.
pub fn read() -> Option<Content> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    if let Ok(text) = clipboard.get_text()
        && !text.is_empty()
    {
        return Some(Content::Text(text));
    }
    let image = clipboard.get_image().ok()?;
    let size = [image.width, image.height];
    Some(Content::Image(ColorImage::from_rgba_unmultiplied(size, &image.bytes)))
}

/// PNG bytes of an image (for importing a pasted image as an asset).
pub fn png_bytes(image: &ColorImage) -> Option<Vec<u8>> {
    let rgba: Vec<u8> = image.pixels.iter().flat_map(|color| color.to_srgba_unmultiplied()).collect();
    let width = u32::try_from(image.size[0]).ok()?;
    let height = u32::try_from(image.size[1]).ok()?;
    let buffer = image::RgbaImage::from_raw(width, height, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    buffer.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    fn gradient(width: usize, height: usize) -> ColorImage {
        let pixels = (0..width * height).map(|index| Color32::from_rgb((index % 251) as u8, 40, 90)).collect();
        ColorImage::new([width, height], pixels)
    }

    #[test]
    fn our_image_is_recognised_and_another_of_the_same_size_is_not() {
        let ours = gradient(64, 32);
        let fingerprint = Fingerprint { text: "x".into(), image: Some(ImageSample { size: ours.size, pixels: sample(&ours) }) };
        assert!(fingerprint.matches_image(&ours));
        assert!(!fingerprint.matches_image(&ColorImage::new([64, 32], vec![Color32::WHITE; 64 * 32])));
        assert!(!fingerprint.matches_image(&gradient(32, 64)));
    }

    #[test]
    fn text_matches_whatever_the_line_endings() {
        let fingerprint = Fingerprint::of_text("fog\nbones".into());
        assert!(fingerprint.matches_text("fog\r\nbones"));
        assert!(!fingerprint.matches_text("fog"));
    }
}
