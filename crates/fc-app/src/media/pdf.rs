//! PDF page previews for file cards (DR5.7.1): poppler's `pdftoppm` renders one page to PNG on a worker thread,
//! and `pdfinfo` counts the pages. Like ffmpeg for videos, the tools are optional: without them a PDF card shows
//! its type icon, name and size.
//!
//! A page renders near the size its card covers on screen (128, 256, 512 or 1024 px on its longest side, the
//! same buckets as images) and again sharper when the card grows. The pages on screen share a texture budget,
//! and pages off screen are dropped after `EVICT_AFTER`.

use eframe::egui;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Longest side a page renders at (px). An A4 page at 1024 px is a 3 MB texture.
const PDF_MAX_SIDE: u32 = 1024;
/// `pdftoppm` processes at once. A page takes 50–200 ms; two keep a board of PDFs filling in without taking every
/// core from the image and video decoders.
const PDF_WORKERS: usize = 2;
/// Texture bytes the PDF pages may hold. Pages off screen go first when the total is over.
// ponytail: 128 MiB. A card 240 wide on a HiDPI screen renders at 512 px (~0.75 MB for A4), so 100 PDF cards on
// screen take ~75 MB; zoomed in at 1024 px about 40 fit before older ones are dropped.
const PDF_TEXTURE_BUDGET: usize = 128 * 1024 * 1024;
/// Pages not drawn for this long are dropped.
const EVICT_AFTER: Duration = Duration::from_secs(10);

/// What a file card can show for one page of its PDF.
pub enum PdfPage {
    /// Rendering, or waiting for a worker.
    Loading,
    /// The page as a texture. `size` is its pixel size (for the aspect ratio).
    Ready { texture: egui::TextureId, size: egui::Vec2 },
    /// No `pdftoppm`, or a file it can't read. The card shows its type icon.
    Unavailable,
}

/// Rendered PDF pages by (asset, page), and the page count of each PDF.
#[derive(Default)]
pub struct PdfPreviews {
    pages: HashMap<(String, u32), PageEntry>,
    /// Page count of each PDF, once `pdfinfo` has read it. A PDF it can't read counts as one page.
    page_counts: HashMap<String, u32>,
    /// PDFs whose page count was asked for and hasn't arrived.
    counting: Vec<String>,
    /// Started on the first page asked for.
    workers: Option<Workers>,
    /// Uploads the finished pages; stored on the first page asked for.
    ctx: Option<egui::Context>,
    frame_no: u64,
}

struct PageEntry {
    slot: PageSlot,
    /// Longest side the page was rendered at (or is rendering at).
    side: u32,
    /// A sharper render is on its way; the card keeps showing this one.
    is_rerendering: bool,
    last_used: Instant,
    used_frame: u64,
}

enum PageSlot {
    Pending,
    Ready(egui::TextureHandle),
    Failed,
}

struct Workers {
    jobs: Sender<PageJob>,
    /// Every job's reply goes here.
    results_tx: Sender<PageDone>,
    results: Receiver<PageDone>,
}

struct PageJob {
    asset: String,
    page: u32,
    side: u32,
    path: PathBuf,
    wants_page_count: bool,
    ctx: egui::Context,
    reply: Sender<PageDone>,
}

struct PageDone {
    asset: String,
    page: u32,
    side: u32,
    image: Result<egui::ColorImage, String>,
    page_count: Option<u32>,
}

impl PdfPreviews {
    /// Page `page` (from 0; past the end it is the last page) of the PDF `asset` stored at `path`, for a card that
    /// covers `display_px` physical pixels. Call every frame for every PDF card on screen.
    pub fn page(&mut self, ctx: &egui::Context, path: &Path, asset: &str, page: u32, display_px: f32) -> PdfPage {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        self.drain();
        let page = self.shown_page(asset, page);
        let wanted_side = super::decode_side(display_px, PDF_MAX_SIDE);
        let key = (asset.to_owned(), page);
        let frame_no = self.frame_no;
        let entry = self.pages.entry(key).or_insert_with(|| PageEntry {
            slot: PageSlot::Pending,
            side: 0,
            is_rerendering: false,
            last_used: Instant::now(),
            used_frame: frame_no,
        });
        entry.last_used = Instant::now();
        entry.used_frame = frame_no;
        let needs_render = match &entry.slot {
            PageSlot::Pending => entry.side == 0,
            PageSlot::Ready(_) => !entry.is_rerendering && wanted_side >= entry.side.saturating_mul(2),
            PageSlot::Failed => false,
        };
        let shown = match &entry.slot {
            PageSlot::Pending => PdfPage::Loading,
            PageSlot::Ready(texture) => PdfPage::Ready { texture: texture.id(), size: texture_size(texture) },
            PageSlot::Failed => PdfPage::Unavailable,
        };
        if needs_render {
            if matches!(entry.slot, PageSlot::Ready(_)) {
                entry.is_rerendering = true;
            } else {
                entry.side = wanted_side;
            }
            self.submit(ctx, path, asset, page, wanted_side);
        }
        shown
    }

    /// How many pages the PDF `asset` has, once known.
    pub fn page_count(&self, asset: &str) -> Option<u32> {
        self.page_counts.get(asset).copied()
    }

    /// Drops pages not drawn for a while, and pages off screen while the total is over the budget. Call once per
    /// frame, after drawing.
    pub fn end_frame(&mut self) {
        let now = Instant::now();
        self.pages.retain(|_, entry| now.duration_since(entry.last_used) < EVICT_AFTER);
        let mut total_bytes: usize = self.pages.values().map(page_bytes).sum();
        if total_bytes > PDF_TEXTURE_BUDGET {
            let mut off_screen: Vec<(Instant, (String, u32))> = self
                .pages
                .iter()
                .filter(|(_, entry)| entry.used_frame != self.frame_no && page_bytes(entry) > 0)
                .map(|(key, entry)| (entry.last_used, key.clone()))
                .collect();
            off_screen.sort();
            for (_, key) in off_screen {
                if total_bytes <= PDF_TEXTURE_BUDGET {
                    break;
                }
                if let Some(entry) = self.pages.remove(&key) {
                    total_bytes -= page_bytes(&entry);
                }
            }
        }
        self.frame_no += 1;
    }

    /// `page`, moved onto the last page when the PDF is shorter.
    fn shown_page(&self, asset: &str, page: u32) -> u32 {
        match self.page_count(asset) {
            Some(count) => page.min(count.saturating_sub(1)),
            None => page,
        }
    }

    fn submit(&mut self, ctx: &egui::Context, path: &Path, asset: &str, page: u32, side: u32) {
        let wants_page_count = !self.page_counts.contains_key(asset) && !self.counting.iter().any(|a| a == asset);
        if wants_page_count {
            self.counting.push(asset.to_owned());
        }
        let workers = self.workers.get_or_insert_with(spawn_workers);
        let job = PageJob {
            asset: asset.to_owned(),
            page,
            side,
            path: path.to_path_buf(),
            wants_page_count,
            ctx: ctx.clone(),
            reply: workers.results_tx.clone(),
        };
        if workers.jobs.send(job).is_err() {
            eprintln!("pdf: the preview workers are gone");
        }
    }

    /// Uploads the pages the workers finished.
    fn drain(&mut self) {
        let Some(workers) = &self.workers else { return };
        let finished: Vec<PageDone> = workers.results.try_iter().collect();
        for done in finished {
            if let Some(count) = done.page_count {
                self.page_counts.insert(done.asset.clone(), count);
                self.counting.retain(|asset| *asset != done.asset);
            }
            let Some(entry) = self.pages.get_mut(&(done.asset.clone(), done.page)) else { continue };
            entry.is_rerendering = false;
            match (done.image, &mut entry.slot) {
                (Ok(image), PageSlot::Ready(texture)) => {
                    texture.set(image, egui::TextureOptions::LINEAR);
                    entry.side = done.side;
                }
                (Ok(image), slot) => {
                    let name = format!("pdf:{}#{}", done.asset, done.page);
                    let texture = self.ctx.as_ref().map(|ctx| ctx.load_texture(name, image, Default::default()));
                    *slot = match texture {
                        Some(texture) => PageSlot::Ready(texture),
                        None => PageSlot::Failed,
                    };
                    entry.side = done.side;
                }
                // A sharper render that fails keeps the page the card shows.
                (Err(_), PageSlot::Ready(_)) => {}
                (Err(_), slot) => *slot = PageSlot::Failed,
            }
        }
    }
}

fn page_bytes(entry: &PageEntry) -> usize {
    match &entry.slot {
        PageSlot::Ready(texture) => texture.byte_size(),
        PageSlot::Pending | PageSlot::Failed => 0,
    }
}

fn texture_size(texture: &egui::TextureHandle) -> egui::Vec2 {
    let [width, height] = texture.size();
    egui::vec2(width as f32, height as f32)
}

fn spawn_workers() -> Workers {
    let (jobs, job_queue) = mpsc::channel::<PageJob>();
    let (results_tx, results) = mpsc::channel::<PageDone>();
    let job_queue = Arc::new(Mutex::new(job_queue));
    for index in 0..PDF_WORKERS {
        let job_queue = Arc::clone(&job_queue);
        let spawned = std::thread::Builder::new().name(format!("fc-pdf-{index}")).spawn(move || {
            loop {
                let job = match job_queue.lock() {
                    Ok(queue) => queue.recv(),
                    Err(_) => return,
                };
                let Ok(job) = job else { return };
                run_job(job);
            }
        });
        if let Err(error) = spawned {
            eprintln!("pdf: could not start a preview worker: {error}");
        }
    }
    Workers { jobs, results_tx, results }
}

fn run_job(job: PageJob) {
    let page_count = if job.wants_page_count { Some(page_count(&job.path).unwrap_or(1)) } else { None };
    let image = render_page(&job.path, job.page, job.side);
    let done = PageDone { asset: job.asset, page: job.page, side: job.side, image, page_count };
    if job.reply.send(done).is_ok() {
        job.ctx.request_repaint();
    }
}

/// Page `page` (from 0) of the PDF at `path`, its longest side scaled to `side` px. Blocking: runs on a worker.
fn render_page(path: &Path, page: u32, side: u32) -> Result<egui::ColorImage, String> {
    let png = page_png(path, page, side)?;
    let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|error| format!("pdftoppm's PNG: {error}"))?
        .to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw()))
}

/// Page `page` (from 0) of the PDF at `path` as PNG bytes, its longest side `side` px (`pdftoppm`). Blocking: for
/// workers (previews here, "Add pages as images" in `import/documents.rs`).
pub fn page_png(path: &Path, page: u32, side: u32) -> Result<Vec<u8>, String> {
    let page_number = (page + 1).to_string();
    // With no output name, pdftoppm writes the PNG to stdout.
    let output = Command::new("pdftoppm")
        .args(["-f", &page_number, "-l", &page_number, "-png", "-scale-to", &side.to_string()])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("can't run pdftoppm (install poppler to preview PDFs): {error}"))?;
    if output.stdout.is_empty() {
        return Err("pdftoppm rendered nothing".to_owned());
    }
    Ok(output.stdout)
}

/// The text of the PDF at `path` as `pdftotext` prints it (UTF-8, each page ended by a form feed), for "Import
/// text as a page" (DR14.3.1). Output past `max_bytes` is not read: the text comes back that long, and the page
/// refuses it as too large. Blocking: runs on a worker.
// ponytail: fc-mcp's `documents.rs` runs the same poppler calls; they belong in a crate both use (fc-render).
pub fn text(path: &Path, max_bytes: usize) -> Result<String, String> {
    let mut child = Command::new("pdftotext")
        .args(["-enc", "UTF-8", "-q"])
        .arg(path)
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("can't run pdftotext (install poppler to import a PDF's text): {error}"))?;
    let cap = max_bytes as u64 + 1;
    let mut bytes = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout.take(cap).read_to_end(&mut bytes).map_err(|error| format!("pdftotext: {error}"))?;
    }
    if bytes.len() as u64 >= cap {
        // A process that already ended can't be killed; either way it stops.
        let _ = child.kill();
    }
    let status = child.wait().map_err(|error| format!("pdftotext: {error}"))?;
    if !status.success() && bytes.is_empty() {
        return Err("pdftotext couldn't read it (a damaged or password-protected PDF?)".to_owned());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The page count `pdfinfo` reports. Blocking: runs on a worker.
pub fn page_count(path: &Path) -> Option<u32> {
    let output = Command::new("pdfinfo").arg(path).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    parse_page_count(&String::from_utf8_lossy(&output.stdout))
}

/// The `Pages:` line of `pdfinfo`'s output.
fn parse_page_count(info: &str) -> Option<u32> {
    let line = info.lines().find_map(|line| line.strip_prefix("Pages:"))?;
    line.trim().parse().ok().filter(|count| *count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_count_comes_from_the_pages_line() {
        let info = "Title:           Pitch\nPages:           12\nEncrypted:       no\n";
        assert_eq!(parse_page_count(info), Some(12));
        assert_eq!(parse_page_count("Pages: 0"), None);
        assert_eq!(parse_page_count("Syntax Error"), None);
    }
}
