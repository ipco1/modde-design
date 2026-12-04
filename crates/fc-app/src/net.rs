//! The web worker: link previews, map pictures and image downloads run here, never on the UI thread
//! (code-style §6.3). `web.rs` sends [`Job`]s and drains [`Done`]s once per frame; a finished job asks egui for a
//! repaint, so an idle board costs no frames while it waits.
//!
//! Budget: [`NET_WORKERS`] threads, started on the first job. Each job holds at most one page (2 MB) and one
//! picture (20 MB) at a time, or one media download (200 MB, `fc_net::cards::MEDIA_MAX_BYTES`), so two workers
//! peak near 400 MB only while two large videos download at once; previews stay under 50 MB. Jobs wait in an
//! unbounded queue, which only grows with what the user pastes or refreshes. Image bank searches and thumbnails
//! (DR15.4) share the threads: one search queues at most 20 thumbnails.

use eframe::egui;
use fc_core::assets::{self, ImportedAsset};
use fc_core::command::Command;
use fc_core::kinds::bookmark::{BookmarkUpdate, WebEmbed};
use fc_core::kinds::{Bookmark, BookmarkCommand, MapCommand, Place};
use fc_core::origin::Origin;
use fc_core::video::WebFrame;
use fc_core::{BoardId, Id, MediaKind, V2};
use fc_net::cards;
use fc_net::image_bank::{self, BankFilters, BankImage, BankPage};
use fc_net::web_import::{self, HtmlSource, Prepared};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Fetch threads. Two keep a slow site from holding up the next preview without hammering anyone.
const NET_WORKERS: usize = 2;
/// Longest side of a decoded image bank thumbnail (pixels). 20 results at 256 px take about 5 MB of textures.
const BANK_THUMBNAIL_SIDE: u32 = 256;

/// Work for the web worker.
pub enum Job {
    /// Fetch a link card's preview (title, description, image, icon).
    LinkPreview { board: BoardId, item: Id, bookmark: Bookmark },
    /// Resolve a map card's short link and make its map picture.
    MapPreview { board: BoardId, item: Id, place: Place },
    /// Download an image, GIF or video from a URL, for a new card at `at`.
    Media { board: BoardId, url: String, at: V2 },
    /// Copy a picture file the user picked into the assets, as a link card's preview image.
    PreviewImageFile { board: BoardId, item: Id, path: PathBuf },
    /// Search the image bank (DR15.4) for one page of results.
    BankSearch { query: String, filters: BankFilters, page: u32 },
    /// Fetch and decode a bank result's thumbnail for the image bank window.
    BankThumbnail { image: BankImage },
    /// Download a bank image for a new card at `at`, credited to its author, source and licence.
    BankImage { board: BoardId, image: BankImage, at: V2 },
    /// Download a still of the web video card `item` (DR5.8.3), for a frame next to it.
    WebFrame { board: BoardId, item: Id, embed: WebEmbed, still: WebFrame },
    /// Fetch a web page, its style sheets and pictures (or read a local page) to import as Design layers (I7.4).
    WebImport { board: BoardId, source: HtmlSource, at: V2 },
}

/// A finished job.
pub struct Done {
    /// The card the job was for (its skeleton stops), if it was for one.
    pub card: Option<(BoardId, Id)>,
    pub result: DoneResult,
}

#[expect(clippy::large_enum_variant, reason = "a handful of results a second at most; boxing adds nothing")]
pub enum DoneResult {
    /// Apply this command to the card.
    Apply(Command),
    /// A media download finished: place its card.
    Media { board: BoardId, at: V2, asset: ImportedAsset, origin: Origin },
    /// A media download failed: the URL becomes a link card instead.
    MediaFailed { board: BoardId, at: V2, url: String, reason: String },
    /// Nothing changes; the reason goes to the status line.
    Failed(String),
    /// A page of image bank results (or why there is none), for the search `query` and `page`.
    BankPage { query: String, filters: BankFilters, page: u32, result: Result<BankPage, String> },
    /// A bank thumbnail, decoded; `None` when it couldn't be fetched or read.
    BankThumbnail { id: String, thumbnail: Option<egui::ColorImage> },
    /// A web video's still is in `assets/`: place it next to the video card `item`.
    WebFrame { board: BoardId, item: Id, asset: ImportedAsset, still: WebFrame },
    /// A page is ready to become layers at `at` of `board` (or why it isn't).
    Layers { board: BoardId, at: V2, result: Result<Prepared, String> },
}

/// The worker threads and their channels. Threads start on the first [`NetWorkers::submit`].
#[derive(Default)]
pub struct NetWorkers {
    channels: Option<Channels>,
    /// Tests only: keep jobs here instead of running them, so app tests never reach the network.
    #[cfg(test)]
    pub held: Option<Vec<Job>>,
}

struct Channels {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl NetWorkers {
    /// Queues `job`. Pictures are stored in `assets_dir`; `ctx` is asked to repaint when the job is done.
    pub fn submit(&mut self, ctx: &egui::Context, assets_dir: &Path, job: Job) {
        #[cfg(test)]
        if let Some(held) = &mut self.held {
            held.push(job);
            return;
        }
        let channels = self.channels.get_or_insert_with(|| start(ctx.clone(), assets_dir.to_owned()));
        // The workers only hang up when the app quits, so a failed send can't lose anything that matters.
        let _ = channels.jobs.send(job);
    }

    /// The jobs finished since the last call, without waiting.
    pub fn drain(&mut self) -> Vec<Done> {
        let Some(channels) = &self.channels else { return Vec::new() };
        channels.done.try_iter().collect()
    }
}

fn start(ctx: egui::Context, assets_dir: PathBuf) -> Channels {
    let (jobs, job_queue) = channel::<Job>();
    let (done_sender, done) = channel::<Done>();
    let job_queue = Arc::new(Mutex::new(job_queue));
    for index in 0..NET_WORKERS {
        let job_queue = Arc::clone(&job_queue);
        let done_sender = done_sender.clone();
        let ctx = ctx.clone();
        let assets_dir = assets_dir.clone();
        let spawned = std::thread::Builder::new().name(format!("fc-net-{index}")).spawn(move || {
            loop {
                // Hold the lock only to take a job, not while running it.
                let next = job_queue.lock().map(|queue| queue.recv());
                let Ok(Ok(job)) = next else { return };
                let finished = run(&assets_dir, job);
                if done_sender.send(finished).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        if let Err(error) = spawned {
            eprintln!("frankencanvas: couldn't start a web worker: {error}");
        }
    }
    Channels { jobs, done }
}

fn run(assets_dir: &Path, job: Job) -> Done {
    match job {
        Job::LinkPreview { board, item, bookmark } => {
            let fetched = cards::link_preview(assets_dir, board, item, &bookmark);
            let result = match fetched {
                Ok(update) => DoneResult::Apply(Command::Bookmark(BookmarkCommand::Update(update))),
                Err(error) => DoneResult::Failed(format!("No preview for {}: {error}", shown_host(&bookmark.url))),
            };
            Done { card: Some((board, item)), result }
        }
        Job::MapPreview { board, item, place } => {
            let result = match cards::map_preview(assets_dir, board, item, &place) {
                Ok(update) => DoneResult::Apply(Command::Map(MapCommand::Update(update))),
                Err(error) => DoneResult::Failed(format!("No map for {}: {error}", place_label(&place))),
            };
            Done { card: Some((board, item)), result }
        }
        Job::Media { board, url, at } => {
            let result = match cards::download_media(assets_dir, &url) {
                Ok((asset, origin)) => DoneResult::Media { board, at, asset, origin },
                Err(error) => DoneResult::MediaFailed { board, at, url, reason: error.to_string() },
            };
            Done { card: None, result }
        }
        Job::PreviewImageFile { board, item, path } => {
            let result = match assets::import_file(assets_dir, &path) {
                Ok(asset) if asset.kind != MediaKind::Video => {
                    let update = BookmarkUpdate { board, item, image: Some(Some(asset.id)), ..Default::default() };
                    DoneResult::Apply(Command::Bookmark(BookmarkCommand::Update(update)))
                }
                Ok(_) => DoneResult::Failed("A preview image must be an image or a GIF".to_owned()),
                Err(error) => DoneResult::Failed(format!("Couldn't use {}: {error}", path.display())),
            };
            Done { card: Some((board, item)), result }
        }
        Job::BankSearch { query, filters, page } => {
            let result = image_bank::search(&query, &filters, page).map_err(|error| error.to_string());
            Done { card: None, result: DoneResult::BankPage { query, filters, page, result } }
        }
        Job::BankThumbnail { image } => {
            let thumbnail = image_bank::thumbnail(&image).ok().and_then(|bytes| decode_thumbnail(&bytes));
            Done { card: None, result: DoneResult::BankThumbnail { id: image.id, thumbnail } }
        }
        Job::BankImage { board, image, at } => {
            let result = match image_bank::download(assets_dir, &image) {
                Ok((asset, origin)) => DoneResult::Media { board, at, asset, origin },
                Err(error) => DoneResult::Failed(format!("Couldn't add “{}” from the image bank: {error}", image.title)),
            };
            Done { card: None, result }
        }
        Job::WebImport { board, source, at } => {
            let result = web_import::prepare_html(assets_dir, source, None).map_err(|error| error.to_string());
            Done { card: None, result: DoneResult::Layers { board, at, result } }
        }
        Job::WebFrame { board, item, embed, still } => {
            let result = match cards::web_video_frame(assets_dir, &embed, still) {
                Ok(asset) => DoneResult::WebFrame { board, item, asset, still },
                Err(error) => DoneResult::Failed(format!("Couldn't grab the frame: {error}")),
            };
            Done { card: None, result }
        }
    }
}

/// A thumbnail's pixels, at most [`BANK_THUMBNAIL_SIDE`] on its longest side.
fn decode_thumbnail(bytes: &[u8]) -> Option<egui::ColorImage> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let small = decoded.thumbnail(BANK_THUMBNAIL_SIDE, BANK_THUMBNAIL_SIDE).to_rgba8();
    let size = [small.width() as usize, small.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, small.as_raw()))
}

fn shown_host(url: &str) -> String {
    let domain = fc_core::kinds::bookmark::domain_of(url);
    if domain.is_empty() { url.to_owned() } else { domain }
}

fn place_label(place: &Place) -> String {
    if place.name.is_empty() { shown_host(&place.url) } else { place.name.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Waits for the first finished job (the workers run on their own threads).
    fn wait_for_done(workers: &mut NetWorkers) -> Done {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(done) = workers.drain().into_iter().next() {
                return done;
            }
            assert!(Instant::now() < deadline, "the worker never answered");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_preview_of_a_local_address_fails_on_the_worker_and_names_the_card() {
        let mut workers = NetWorkers::default();
        assert!(workers.drain().is_empty(), "no threads before the first job");
        let ctx = egui::Context::default();
        let bookmark = Bookmark::of_url("http://127.0.0.1:9/");
        workers.submit(&ctx, &std::env::temp_dir(), Job::LinkPreview { board: 1, item: 2, bookmark });
        let done = wait_for_done(&mut workers);
        assert_eq!(done.card, Some((1, 2)));
        let DoneResult::Failed(reason) = done.result else { panic!("expected a failure") };
        assert!(reason.starts_with("No preview for 127.0.0.1"), "{reason}");
    }

    #[test]
    fn a_media_download_that_fails_comes_back_with_its_url_for_the_fallback() {
        let mut workers = NetWorkers::default();
        let ctx = egui::Context::default();
        let url = "http://10.0.0.1/cat.png".to_owned();
        workers.submit(&ctx, &std::env::temp_dir(), Job::Media { board: 1, url: url.clone(), at: V2::ZERO });
        let DoneResult::MediaFailed { url: failed_url, .. } = wait_for_done(&mut workers).result else {
            panic!("expected a failed download")
        };
        assert_eq!(failed_url, url);
    }
}
