//! Fonts for the font cards (DR5.12) and Design's text labels: finding installed fonts, loading a font's faces
//! into egui, and uploading font files.
//!
//! - **Installed fonts** come from `fc_fonts::installed` (fontdb's scan plus the user font folders it misses).
//!   Scanning takes up to a second, so it runs once, on a worker, the first time something needs it.
//! - **The library** ([`FontLibrary`], one per egui context) loads each (project font, style) face on one worker
//!   thread and registers it with egui as its own family, `fc-font-<font id>-<weight>[i]`. A face comes from the
//!   project's own copy of the font (`ProjectFont::faces`, see `carry.rs`) when it has one, else from the uploaded
//!   file, the installed fonts, or Google Fonts (downloaded once into the user's cache). A card asks for a face
//!   every frame it paints ([`FontLibrary::face`]) and draws a skeleton until it is ready; the worker asks for a
//!   repaint when it is. Font files count against [`FONT_BYTES_BUDGET`] and [`MAX_FACES`]: egui can't unload a
//!   font, and every new one rebuilds its glyph atlas.
//! - **Uploads** ([`upload_dialog`]) copy a TTF/OTF/TTC into the project's assets on a worker; [`poll_uploads`]
//!   then dispatches `project_font_create` and `item_create`, the same steps as the MCP tool `font_import`.

use crate::app::FrankApp;
use eframe::egui::{self, FontData, FontFamily, FontInsert, InsertFontFamily, mutex::Mutex};
use fc_core::command::{Command, ItemCreate};
use fc_core::ids::FontId;
use fc_core::kinds::FontCommand;
use fc_core::kinds::font::{self, FontSample, FontSampleUpdate, MAX_FONT_FILE_BYTES};
use fc_core::project_info::{FontFace, FontSource, ProjectCommand, ProjectFont, ProjectFontCreate};
use fc_fonts::Style;
use fc_fonts::installed::{self, InstalledFamily};
use fc_core::{AssetId, BoardId, Id, ItemKind, V2, project};
use resvg::usvg::fontdb;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;
use std::thread::JoinHandle;
use crate::i18n::trf;

/// Bytes of font files the library keeps registered with egui.
// ponytail: 128 MB. A board of 30 font cards with two weights each at ~400 KB per face uses ~24 MB; a few large
// CJK families (~20 MB each) still fit. Past it, cards show "over the font budget" in the app font.
pub const FONT_BYTES_BUDGET: usize = 128 * 1024 * 1024;
/// Faces registered with egui at most. Each registration rebuilds the glyph atlas once.
pub const MAX_FACES: usize = 64;
/// The family the app bundles (theme.rs registers Regular, Medium and SemiBold). Used when it isn't installed.
const BUNDLED_FAMILY: &str = "Inter";

// ------------------------------------------------------------------ installed fonts

static SYSTEM_SCAN_STARTED: std::sync::Once = std::sync::Once::new();

/// The installed families, alphabetical, once the scan is done. The first call starts the scan on a worker and
/// returns `None`; the worker asks for a repaint when it is done.
pub fn system_families(ctx: &egui::Context) -> Option<&'static [InstalledFamily]> {
    if installed::is_scanned() {
        return Some(installed::families());
    }
    SYSTEM_SCAN_STARTED.call_once(|| {
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("fc-font-scan".to_owned()).spawn(move || {
            installed::families();
            ctx.request_repaint();
        });
        if let Err(e) = spawned {
            eprintln!("font scan: {e}");
        }
    });
    None
}

/// The distinct weights of `styles`, lightest first.
pub fn weights(styles: &[Style]) -> Vec<u16> {
    let mut weights: Vec<u16> = styles.iter().map(|style| style.weight).collect();
    weights.sort_unstable();
    weights.dedup();
    weights
}

/// The family name and weight of the first face in a font file.
pub fn family_and_weight(bytes: &[u8]) -> Option<(String, u16)> {
    let mut database = fontdb::Database::new();
    database.load_font_data(bytes.to_vec());
    let face = database.faces().next()?;
    let family = face.families.first()?.0.trim().to_owned();
    if family.is_empty() {
        return None;
    }
    Some((family, face.weight.0))
}

// ------------------------------------------------------------------ library

/// What a card can draw for one face this frame.
pub enum Face<'a> {
    /// Draw with this family. `weight` is the weight actually found (the nearest one installed).
    Ready { family: FontFamily, weight: u16 },
    Loading,
    /// Not drawable; the reason is shown on the card.
    Missing(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FaceKey {
    font: FontId,
    style: Style,
}

enum FaceState {
    Loading,
    Ready { family: FontFamily, weight: u16 },
    Missing(String),
}

struct FaceJob {
    key: FaceKey,
    family: String,
    source: FontSource,
    /// The project's own copies of the font, used first.
    faces: Vec<FontFace>,
    assets_dir: PathBuf,
    ctx: egui::Context,
}

struct LoadedFace {
    bytes: Vec<u8>,
    index: u32,
    weight: u16,
}

/// What the worker found for a face.
enum Loaded {
    File(LoadedFace),
    /// Not installed, but the app bundles this family.
    Bundled,
}

type FaceResult = (FaceKey, Result<Loaded, String>);

/// The faces of project fonts loaded for this egui context. Get it with [`library`].
pub struct FontLibrary {
    faces: HashMap<FaceKey, FaceState>,
    loaded_bytes: usize,
    assets_dir: PathBuf,
    jobs: Option<Sender<FaceJob>>,
    results: Receiver<FaceResult>,
    results_sender: Sender<FaceResult>,
}

/// The font library of `ctx`, created on first use.
pub fn library(ctx: &egui::Context) -> Arc<Mutex<FontLibrary>> {
    let id = egui::Id::unique("fc-font-library");
    ctx.data_mut(|data| data.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(FontLibrary::new()))).clone())
}

impl FontLibrary {
    fn new() -> Self {
        let (results_sender, results) = channel();
        FontLibrary {
            faces: HashMap::new(),
            loaded_bytes: 0,
            assets_dir: PathBuf::new(),
            jobs: None,
            results,
            results_sender,
        }
    }

    /// The upright face of `font` at `weight`, starting to load it the first time it is asked for.
    pub fn face(&mut self, ctx: &egui::Context, font: &ProjectFont, weight: u16) -> Face<'_> {
        self.face_in_style(ctx, font, Style::upright(weight))
    }

    /// The face of `font` in `style`, starting to load it the first time it is asked for.
    pub fn face_in_style(&mut self, ctx: &egui::Context, font: &ProjectFont, style: Style) -> Face<'_> {
        let key = FaceKey { font: font.id, style };
        if let Entry::Vacant(entry) = self.faces.entry(key) {
            entry.insert(FaceState::Loading);
            self.queue(ctx, key, font);
        }
        match &self.faces[&key] {
            FaceState::Loading => Face::Loading,
            FaceState::Missing(reason) => Face::Missing(reason),
            FaceState::Ready { family, weight } => {
                // egui adds a font at the start of the next pass; until then the family isn't usable.
                let is_usable = ctx.fonts(|fonts| fonts.definitions().families.contains_key(family));
                if is_usable { Face::Ready { family: family.clone(), weight: *weight } } else { Face::Loading }
            }
        }
    }

    fn queue(&mut self, ctx: &egui::Context, key: FaceKey, font: &ProjectFont) {
        let job = FaceJob {
            key,
            family: font.family.clone(),
            source: font.source.clone(),
            faces: font.faces.clone(),
            assets_dir: self.assets_dir.clone(),
            ctx: ctx.clone(),
        };
        let jobs = self.jobs.get_or_insert_with(|| start_worker(self.results_sender.clone()));
        if jobs.send(job).is_err() {
            self.faces.insert(key, FaceState::Missing("the font loader stopped".to_owned()));
        }
    }

    /// Registers the faces the worker finished with egui (within the budget). Called once per frame.
    pub fn register_loaded(&mut self, ctx: &egui::Context, assets_dir: &Path) {
        if self.assets_dir != assets_dir {
            self.assets_dir = assets_dir.to_path_buf();
        }
        while let Ok((key, result)) = self.results.try_recv() {
            let state = match result {
                Ok(Loaded::File(loaded)) => self.register(ctx, key, loaded),
                Ok(Loaded::Bundled) => {
                    FaceState::Ready { family: bundled_family(key.style.weight), weight: key.style.weight }
                }
                Err(reason) => FaceState::Missing(reason),
            };
            self.faces.insert(key, state);
        }
    }

    fn register(&mut self, ctx: &egui::Context, key: FaceKey, loaded: LoadedFace) -> FaceState {
        let registered = self.faces.values().filter(|state| matches!(state, FaceState::Ready { .. })).count();
        let is_over_budget = self.loaded_bytes + loaded.bytes.len() > FONT_BYTES_BUDGET || registered >= MAX_FACES;
        if is_over_budget {
            return FaceState::Missing("over the font budget".to_owned());
        }
        self.loaded_bytes += loaded.bytes.len();
        let slant = if key.style.is_italic { "i" } else { "" };
        let name = format!("fc-font-{}-{}{slant}", key.font.0, key.style.weight);
        let family = FontFamily::Name(name.as_str().into());
        let mut data = FontData::from_owned(loaded.bytes);
        data.index = loaded.index;
        let insert = InsertFontFamily { family: family.clone(), priority: egui::epaint::text::FontPriority::Highest };
        ctx.add_font(FontInsert::new(&name, data, vec![insert]));
        FaceState::Ready { family, weight: loaded.weight }
    }
}

/// The one font loading thread. It ends when the library (the job sender) is dropped.
fn start_worker(results: Sender<FaceResult>) -> Sender<FaceJob> {
    let (jobs, queue) = channel::<FaceJob>();
    let spawned = std::thread::Builder::new().name("fc-fonts".to_owned()).spawn(move || {
        for job in queue {
            let result = match load_face(&job) {
                Ok(face) => Ok(Loaded::File(face)),
                Err(_) if job.family.eq_ignore_ascii_case(BUNDLED_FAMILY) => Ok(Loaded::Bundled),
                Err(reason) => Err(reason),
            };
            if results.send((job.key, result)).is_err() {
                return;
            }
            job.ctx.request_repaint();
        }
    });
    if let Err(e) = spawned {
        eprintln!("font loader: {e}");
    }
    jobs
}

/// Reads the bytes of one face (worker thread): the project's copy, else the uploaded file, else the installed
/// face, else Google Fonts.
fn load_face(job: &FaceJob) -> Result<LoadedFace, String> {
    let style = job.key.style;
    let carried = job
        .faces
        .iter()
        .min_by_key(|face| (face.is_italic != style.is_italic, face.weight.abs_diff(style.weight)));
    if let Some(face) = carried {
        return file_face(&job.assets_dir, &face.asset, style);
    }
    match &job.source {
        FontSource::Uploaded { asset } => file_face(&job.assets_dir, asset, style),
        FontSource::System | FontSource::Library { .. } => match installed_face(&job.family, style) {
            Some(face) => face,
            None => google_face(&job.family, style),
        },
    }
}

/// The installed face nearest `style`; `None` when the family isn't installed.
fn installed_face(family: &str, style: Style) -> Option<Result<LoadedFace, String>> {
    let face = installed::face_file(family, style)?;
    if face.bytes.len() > MAX_FONT_FILE_BYTES {
        return Some(Err("the font file is too large".to_owned()));
    }
    Some(Ok(LoadedFace { bytes: face.bytes, index: face.index, weight: face.style.weight }))
}

/// The Google Fonts file nearest `style`, from the cache or downloaded into it.
fn google_face(family: &str, style: Style) -> Result<LoadedFace, String> {
    let catalogue = fc_fonts::catalogue::catalogue();
    let google = catalogue.find(family).ok_or_else(|| "not installed and not on Google Fonts".to_owned())?;
    let downloaded = fc_fonts::google::download(google, &[style]).map_err(|e| e.to_string())?;
    let file = downloaded.into_iter().next().ok_or_else(|| "Google Fonts sent no file".to_owned())?;
    Ok(LoadedFace { bytes: file.bytes, index: 0, weight: file.style.weight })
}

/// A font file in the project's assets: the face nearest `style` (a collection holds several).
fn file_face(assets_dir: &Path, asset: &str, style: Style) -> Result<LoadedFace, String> {
    let path = fc_core::assets::asset_path(assets_dir, asset);
    let bytes = std::fs::read(path).map_err(|e| format!("the font file is missing ({e})"))?;
    if bytes.len() > MAX_FONT_FILE_BYTES {
        return Err("the font file is too large".to_owned());
    }
    let mut database = fontdb::Database::new();
    database.load_font_data(bytes.clone());
    let nearest = database.faces().min_by_key(|face| {
        let is_italic = face.style != fontdb::Style::Normal;
        (is_italic != style.is_italic, face.weight.0.abs_diff(style.weight))
    });
    let Some(face) = nearest else { return Err("not a font the app can read".to_owned()) };
    Ok(LoadedFace { index: face.index, weight: face.weight.0, bytes })
}

/// The bundled family closest to `weight`, for a project font named "Inter" that isn't installed.
pub fn bundled_family(weight: u16) -> FontFamily {
    match weight {
        0..=449 => FontFamily::Proportional,
        450..=549 => FontFamily::Name(crate::theme::FAMILY_MEDIUM.into()),
        _ => FontFamily::Name(crate::theme::FAMILY_SEMIBOLD.into()),
    }
}


// ------------------------------------------------------------------ cards and uploads

/// Creates a font card for project font `font` at `at` (world units) and selects it.
pub fn add_card(app: &mut FrankApp, font: FontId, at: V2) {
    let sample = FontSample { font, sample: String::new(), weights: Vec::new() };
    let create = ItemCreate {
        board: app.current,
        kind: ItemKind::Font(sample),
        pos: Some(at),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    if let Ok(outcome) = app.dispatch(Command::ItemCreate(create))
        && let Some(item) = outcome.items.first()
    {
        app.sel.set(*item);
    }
}

/// Adds a project font and a card for it at `at`.
pub fn add_font_and_card(app: &mut FrankApp, create: ProjectFontCreate, at: V2) {
    if let Some(font) = add_font(app, create) {
        add_card(app, font, at);
    }
}

/// Adds a project font and points font card `item` at it.
pub fn show_new_font(app: &mut FrankApp, create: ProjectFontCreate, item: Id) {
    let Some(font) = add_font(app, create) else { return };
    let update = FontSampleUpdate { board: app.current, item, font: Some(font), ..Default::default() };
    if let Err(e) = app.dispatch(Command::Font(FontCommand::Update(update))) {
        app.status = e.to_string();
    }
}

/// The project font for `create`: the project's font of the same family and source if it has one, else a new one.
fn add_font(app: &mut FrankApp, create: ProjectFontCreate) -> Option<FontId> {
    let fonts = &app.ws.project_info(create.project).fonts;
    let same = fonts.iter().find(|font| font.family == create.family && font.source == create.source);
    if let Some(font) = same {
        return Some(font.id);
    }
    match app.dispatch(Command::Project(ProjectCommand::FontCreate(create))) {
        Ok(outcome) => outcome.fonts.first().copied(),
        Err(e) => {
            app.status = e.to_string();
            None
        }
    }
}

/// Where an uploaded font goes once it is in the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UploadTarget {
    /// A new font card at this point (world units).
    NewCard { at: V2 },
    /// This font card shows it.
    Card { item: Id },
}

/// A font file being copied into the project.
pub struct FontUpload {
    board: BoardId,
    target: UploadTarget,
    worker: JoinHandle<Result<UploadedFont, String>>,
}

struct UploadedFont {
    asset: AssetId,
    family: String,
    weight: u16,
}

/// Asks for a font file and starts copying it into the project, for `target`.
pub fn upload_dialog(app: &mut FrankApp, target: UploadTarget) {
    // ponytail: blocking dialog, like the media picker in import.rs; the frame loop waits while it is open.
    let picked = rfd::FileDialog::new()
        .set_title("Upload a font")
        .add_filter("Fonts", &["ttf", "otf", "ttc", "TTF", "OTF", "TTC"])
        .pick_file();
    let Some(path) = picked else { return };
    let assets_dir = project::assets_dir(&app.root);
    let builder = std::thread::Builder::new().name("fc-font-upload".to_owned());
    let spawned = builder.spawn(move || import(&assets_dir, &path));
    match spawned {
        Ok(worker) => {
            app.swatch_font_ui.font_uploads.push(FontUpload { board: app.current, target, worker });
            app.status = "Adding the font…".to_owned();
        }
        Err(e) => app.status = trf("Could not add the font: {}", &[&e]),
    }
}

/// Reads and copies one font file (worker thread).
fn import(assets_dir: &Path, path: &Path) -> Result<UploadedFont, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (family, weight) = family_and_weight(&bytes).ok_or("The file has no readable font family name")?;
    let asset = font::import_font_bytes(assets_dir, &bytes).map_err(|e| e.to_string())?;
    Ok(UploadedFont { asset, family, weight })
}

/// Turns finished uploads into a project font shown by a new or an existing card.
pub fn poll_uploads(app: &mut FrankApp) {
    let uploads = std::mem::take(&mut app.swatch_font_ui.font_uploads);
    let (finished, running): (Vec<_>, Vec<_>) = uploads.into_iter().partition(|upload| upload.worker.is_finished());
    app.swatch_font_ui.font_uploads = running;
    for upload in finished {
        let result = upload.worker.join().unwrap_or_else(|_| Err("the font upload crashed".to_owned()));
        match result {
            Ok(font) if upload.board == app.current => {
                app.status = trf("Added the font {}", &[&font.family]);
                let source = FontSource::Uploaded { asset: font.asset };
                let weights = vec![font.weight];
                let create = ProjectFontCreate { project: app.current, family: font.family, source, weights };
                match upload.target {
                    UploadTarget::NewCard { at } => add_font_and_card(app, create, at),
                    UploadTarget::Card { item } => show_new_font(app, create, item),
                }
            }
            Ok(_) => app.status = "The font was added while another board was open; upload it again here".to_owned(),
            Err(e) => app.status = e,
        }
    }
}
