//! Font picker previews: each family's name written in its own face, only for the rows on screen.
//!
//! - **Installed** rows load the family's regular face from its file (files over [`MAX_PREVIEW_FILE_BYTES`], such
//!   as big CJK families, stay in the app font).
//! - **Google Fonts** rows download a font with only the letters of the family's name (`google::download_preview`,
//!   2–10 KB) into the cache, so scrolling the catalogue costs kilobytes, not the families.
//!
//! One worker thread loads them, apart from the font library's, so previews never hold back a card or a label.
//! Every preview is registered with egui as `fc-preview-<n>` and counts against [`MAX_PREVIEW_FACES`] and
//! [`PREVIEW_BYTES_BUDGET`], because egui can't unload a font; past them a row stays in the app font. At most
//! [`MAX_WAITING`] previews wait at once, so a fast scroll doesn't queue the whole catalogue: a row asks again the
//! next frame it is on screen.

use eframe::egui::{self, FontData, FontFamily, FontInsert, InsertFontFamily, mutex::Mutex};
use fc_fonts::Style;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Previews registered with egui at most. Each rebuilds egui's glyph atlas once, so they are few.
// ponytail: 48 previews cover about four screens of picker rows; scrolling further shows names in the app font.
pub const MAX_PREVIEW_FACES: usize = 48;
/// Bytes of preview fonts kept at most. Google previews are a few KB; installed files a few hundred KB each.
pub const PREVIEW_BYTES_BUDGET: usize = 32 * 1024 * 1024;
/// Largest installed font file a preview reads.
const MAX_PREVIEW_FILE_BYTES: usize = 2 * 1024 * 1024;
/// Previews waiting for the worker at most.
const MAX_WAITING: usize = 12;

/// Where a preview comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PreviewSource {
    Installed,
    GoogleFonts,
}

enum PreviewState {
    Waiting,
    Ready(FontFamily),
    /// No preview: drawn in the app font.
    None,
}

struct PreviewJob {
    family: String,
    source: PreviewSource,
    ctx: egui::Context,
}

type PreviewResult = (String, Option<Vec<u8>>);

/// The previews of one egui context. Get it with [`previews`].
pub struct Previews {
    states: HashMap<String, PreviewState>,
    waiting: usize,
    registered: usize,
    registered_bytes: usize,
    jobs: Option<Sender<PreviewJob>>,
    results: Receiver<PreviewResult>,
    results_sender: Sender<PreviewResult>,
}

/// The previews of `ctx`, created on first use.
pub fn previews(ctx: &egui::Context) -> Arc<Mutex<Previews>> {
    let id = egui::Id::unique("fc-font-previews");
    ctx.data_mut(|data| data.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(Previews::new()))).clone())
}

impl Previews {
    fn new() -> Self {
        let (results_sender, results) = channel();
        Previews {
            states: HashMap::new(),
            waiting: 0,
            registered: 0,
            registered_bytes: 0,
            jobs: None,
            results,
            results_sender,
        }
    }

    /// The face to write `family`'s name in, once its preview is loaded. Asks for it the first time, while the
    /// budgets allow.
    pub fn face(&mut self, ctx: &egui::Context, family: &str, source: PreviewSource) -> Option<FontFamily> {
        self.register_loaded(ctx);
        let key = family.to_lowercase();
        match self.states.get(&key) {
            Some(PreviewState::Ready(face)) => return usable(ctx, face),
            Some(PreviewState::Waiting | PreviewState::None) => return None,
            None => {}
        }
        let is_over_budget = self.registered + self.waiting >= MAX_PREVIEW_FACES || self.waiting >= MAX_WAITING;
        if is_over_budget {
            return None;
        }
        let job = PreviewJob { family: family.to_owned(), source, ctx: ctx.clone() };
        let jobs = self.jobs.get_or_insert_with(|| start_worker(self.results_sender.clone()));
        if jobs.send(job).is_ok() {
            self.waiting += 1;
            self.states.insert(key, PreviewState::Waiting);
        }
        None
    }

    fn register_loaded(&mut self, ctx: &egui::Context) {
        while let Ok((family, bytes)) = self.results.try_recv() {
            self.waiting = self.waiting.saturating_sub(1);
            let key = family.to_lowercase();
            let state = match bytes {
                Some(bytes) if self.registered_bytes + bytes.len() <= PREVIEW_BYTES_BUDGET => {
                    self.register(ctx, bytes)
                }
                Some(_) | None => PreviewState::None,
            };
            self.states.insert(key, state);
        }
    }

    fn register(&mut self, ctx: &egui::Context, bytes: Vec<u8>) -> PreviewState {
        self.registered += 1;
        self.registered_bytes += bytes.len();
        let name = format!("fc-preview-{}", self.registered);
        let family = FontFamily::Name(name.as_str().into());
        let insert = InsertFontFamily { family: family.clone(), priority: egui::epaint::text::FontPriority::Highest };
        ctx.add_font(FontInsert::new(&name, FontData::from_owned(bytes), vec![insert]));
        PreviewState::Ready(family)
    }
}

/// `face`, once egui has added it (at the start of the pass after it was registered).
fn usable(ctx: &egui::Context, face: &FontFamily) -> Option<FontFamily> {
    let is_added = ctx.fonts(|fonts| fonts.definitions().families.contains_key(face));
    if is_added { Some(face.clone()) } else { None }
}

/// The preview thread. It ends when the previews (the job sender) are dropped.
fn start_worker(results: Sender<PreviewResult>) -> Sender<PreviewJob> {
    let (jobs, queue) = channel::<PreviewJob>();
    let spawned = std::thread::Builder::new().name("fc-font-previews".to_owned()).spawn(move || {
        for job in queue {
            let bytes = load(&job.family, job.source);
            if results.send((job.family, bytes)).is_err() {
                return;
            }
            job.ctx.request_repaint();
        }
    });
    if let Err(e) = spawned {
        eprintln!("font previews: {e}");
    }
    jobs
}

/// The preview font of `family`, or `None` when there is none to have (worker thread).
fn load(family: &str, source: PreviewSource) -> Option<Vec<u8>> {
    match source {
        PreviewSource::Installed => {
            let face = fc_fonts::installed::face_file(family, Style::upright(fc_fonts::REGULAR))?;
            // A face inside a collection needs its index, which a preview doesn't carry: the app font then.
            let is_plain_file = face.index == 0 && face.bytes.len() <= MAX_PREVIEW_FILE_BYTES;
            if is_plain_file { Some(face.bytes) } else { None }
        }
        PreviewSource::GoogleFonts => {
            let catalogue = fc_fonts::catalogue::catalogue();
            fc_fonts::google::download_preview(catalogue.find(family)?).ok()
        }
    }
}
