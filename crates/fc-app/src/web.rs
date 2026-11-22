//! Web cards in the app: adding a URL (link card, web video, map or image, DR5.4, DR5.8.1, DR5.10, DR5.5.1),
//! fetching previews on the web worker (`net.rs`), opening links in the browser (DR5.4.3), and the "Add link"
//! prompt.
//!
//! Every model change is a command through `app.dispatch` (MCP parity: `url_add`, `bookmark_preview_fetch`,
//! `map_preview_fetch` and `bookmark_update` / `map_update` do the same over MCP). A preview lands as its own
//! command when the fetch finishes, so it undoes as its own step after the card's creation.
//!
//! Entry points for other areas: [`add_url`] (paste a URL, DR4.5.4), [`looks_like_url`], [`open_link`] (double-
//! click), [`ask_url`] (menus), [`request`] (inspector buttons, which have no `FrankApp`).

use crate::app::FrankApp;
use crate::net::{DoneResult, Job, NetWorkers};
use eframe::egui::{self, Align2, Key, vec2};
use fc_core::assets::ImportedAsset;
use fc_core::command::{Command, ItemCreate, ItemUpdate};
use fc_core::origin::Origin;
use fc_core::kinds::bookmark::{is_image_url, kind_for_url};
use fc_core::{BoardId, Id, Item, ItemKind, MediaKind, V2, project, v2};
use std::collections::HashSet;
use std::ops::ControlFlow;

/// Width of an image card made from a URL (world units), like a dropped file's.
const IMAGE_CARD_WIDTH: f32 = crate::import::CARD_W;
/// The "Add link" prompt: width and distance from the top of the window (points).
const PROMPT_WIDTH: f32 = 420.0;
const PROMPT_TOP: f32 = 96.0;
/// Key of the inspector's pending requests in egui's temporary data.
const REQUESTS_KEY: &str = "fc-web-requests";

/// The web area's UI state (one field on `FrankApp`).
#[derive(Default)]
pub struct WebState {
    workers: NetWorkers,
    /// Cards whose preview is being fetched (board, item). They show a skeleton meanwhile.
    pub fetching: HashSet<(BoardId, Id)>,
    prompt: Option<UrlPrompt>,
    /// A link to open in the browser at the end of the frame.
    pending_open: Option<String>,
    /// The egui context, kept from the first frame so jobs queued outside `show` can ask for a repaint.
    ctx: Option<egui::Context>,
}

/// The "Add link" window: where the card goes and what has been typed.
struct UrlPrompt {
    at: V2,
    text: String,
    purpose: Purpose,
    is_new: bool,
}

/// What the prompt was opened for. It only changes the hint: any URL makes the card it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Link,
    Map,
}

/// Something an inspector button asks for (the inspector only sees the item, not the app).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebRequest {
    /// Fetch the card's preview again.
    Refresh { board: BoardId, item: Id },
    /// Pick a picture file as the link card's preview image.
    ChooseImage { board: BoardId, item: Id },
}

/// Called once per frame: places finished fetches, runs the inspector's requests, shows the prompt and opens a
/// pending link.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if app.web.ctx.is_none() {
        app.web.ctx = Some(ctx.clone());
    }
    place_finished(app);
    for request in take_requests(ctx) {
        match request {
            WebRequest::Refresh { board, item } => fetch_preview(app, ctx, board, item),
            WebRequest::ChooseImage { board, item } => choose_image(app, ctx, board, item),
        }
    }
    show_prompt(app, ctx);
    if let Some(url) = app.web.pending_open.take() {
        ctx.open_url(egui::OpenUrl::new_tab(url));
    }
}

/// Asks [`show`] to run `request` this frame (from an inspector section).
pub fn request(ctx: &egui::Context, request: WebRequest) {
    let key = egui::Id::unique(REQUESTS_KEY);
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Vec<WebRequest>>(key).push(request));
}

/// Whether the "Add link" prompt is open (canvas keys then stay off the board).
pub fn has_prompt(app: &FrankApp) -> bool {
    app.web.prompt.is_some()
}

/// Whether pasted text is a single web address (and nothing else), so it should become a card.
pub fn looks_like_url(text: &str) -> bool {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    let has_scheme = lower.starts_with("http://") || lower.starts_with("https://");
    has_scheme && !text.contains(char::is_whitespace) && kind_for_url(text).is_ok()
}

/// Adds the card for `url` at world point `at` on the current board, selects it and starts fetching its
/// preview: a link card, a web video, a map, or (for a URL ending in an image extension) an image card once the
/// download finishes. Returns the new card's id, or `None` for an image still downloading or a refused URL (the
/// status line says why).
pub fn add_url(app: &mut FrankApp, url: &str, at: V2) -> Option<Id> {
    let url = url.trim();
    if is_image_url(url) {
        let board = app.current;
        submit(app, Job::Media { board, url: url.to_owned(), at });
        app.status = format!("Downloading {url}…");
        return None;
    }
    let item = create_card(app, app.current, url, at)?;
    app.sel.set(item);
    Some(item)
}

/// Opens the "Add link" prompt; the card goes at world point `at`.
pub fn ask_url(app: &mut FrankApp, at: V2, purpose: Purpose) {
    app.web.prompt = Some(UrlPrompt { at, text: String::new(), purpose, is_new: true });
}

/// Opens the item's link in the browser: a link card's URL, or a map's place.
pub fn open_link(app: &mut FrankApp, item: Id) {
    let Some(found) = app.doc.item(item) else { return };
    app.web.pending_open = link_of(found);
}

/// Fetches a link or map card's preview again (the inspector's Refresh button, the context menu).
pub fn fetch_preview(app: &mut FrankApp, ctx: &egui::Context, board: BoardId, item: Id) {
    let Some(found) = item_on(app, board, item) else { return };
    let job = match &found.kind {
        ItemKind::Bookmark(bookmark) => Job::LinkPreview { board, item, bookmark: bookmark.clone() },
        ItemKind::Map(place) => Job::MapPreview { board, item, place: place.clone() },
        _ => return,
    };
    app.web.fetching.insert((board, item));
    app.web.workers.submit(ctx, &project::assets_dir(&app.root), job);
}

/// The context menu's "Open link" and "Refresh preview" for one selected link or map card, and "Open source" for
/// an item taken from the web (its origin).
pub fn menu_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(id) = app.sel.single() else { return ControlFlow::Continue(()) };
    let Some(found) = app.doc.item(id) else { return ControlFlow::Continue(()) };
    let is_web_card = matches!(found.kind, ItemKind::Bookmark(_) | ItemKind::Map(_));
    let Some(link) = link_of(found) else { return ControlFlow::Continue(()) };
    let label = match (&found.origin, is_web_card) {
        (_, true) => "Open link".to_owned(),
        (Some(origin), false) => format!("Open source ({})", origin.site),
        (None, false) => return ControlFlow::Continue(()),
    };
    if ui.button(label).clicked() {
        app.web.pending_open = Some(link);
        ui.close();
    }
    if is_web_card && ui.button("Refresh preview").clicked() {
        let board = app.current;
        let ctx = ui.ctx().clone();
        fetch_preview(app, &ctx, board, id);
        ui.close();
    }
    ControlFlow::Continue(())
}

/// The link a card opens, if it has one.
pub fn link_of(item: &Item) -> Option<String> {
    match &item.kind {
        ItemKind::Bookmark(bookmark) => Some(bookmark.url.clone()),
        ItemKind::Map(place) => place.link(),
        _ => item.origin.as_ref().map(|origin| origin.url.clone()),
    }
}

/// Creates the link, web video or map card for `url` and queues its preview. `None` when the URL is refused.
fn create_card(app: &mut FrankApp, board: BoardId, url: &str, at: V2) -> Option<Id> {
    let kind = match kind_for_url(url) {
        Ok(kind) => kind,
        Err(error) => {
            app.status = error.to_string();
            return None;
        }
    };
    let create = ItemCreate { board, kind, pos: Some(at), size: None, name: None, wall: None, index: None };
    let item = app.dispatch(Command::ItemCreate(create)).ok()?.items.first().copied()?;
    let assets_dir = project::assets_dir(&app.root);
    let job = match item_on(app, board, item).map(|found| &found.kind) {
        Some(ItemKind::Bookmark(bookmark)) => Job::LinkPreview { board, item, bookmark: bookmark.clone() },
        Some(ItemKind::Map(place)) => Job::MapPreview { board, item, place: place.clone() },
        _ => return Some(item),
    };
    app.web.fetching.insert((board, item));
    submit_with_dir(app, &assets_dir, job);
    Some(item)
}

/// Applies what the worker finished since the last frame.
fn place_finished(app: &mut FrankApp) {
    for done in app.web.workers.drain() {
        if let Some(card) = done.card {
            app.web.fetching.remove(&card);
        }
        match done.result {
            DoneResult::Apply(command) => apply_if_still_there(app, done.card, command),
            DoneResult::Media { board, at, asset, origin } => place_media(app, board, at, asset, origin),
            DoneResult::MediaFailed { board, at, url, reason } => {
                // The download failed: keep the URL as a link card, like a page whose preview failed.
                app.status = format!("Couldn't download {url}: {reason}");
                if let Some(item) = create_card(app, board, &url, at)
                    && board == app.current
                {
                    app.sel.set(item);
                }
            }
            DoneResult::Failed(reason) => app.status = reason,
        }
    }
}

/// Applies a fetched preview unless its card was deleted meanwhile (then there is nothing to say).
fn apply_if_still_there(app: &mut FrankApp, card: Option<(BoardId, Id)>, command: Command) {
    let Some((board, item)) = card else { return };
    if item_on(app, board, item).is_none() {
        return;
    }
    let _ = app.dispatch(command); // a refusal is on the status line already
}

/// Creates the image card of a finished download, with its origin, and selects it on the current board.
fn place_media(app: &mut FrankApp, board: BoardId, at: V2, asset: ImportedAsset, origin: Origin) {
    let size = image_card_size(&asset);
    let name = asset.original_name.clone();
    let kind = ItemKind::Media { asset: asset.id, media: asset.kind };
    let create = ItemCreate { board, kind, pos: Some(at), size: Some(size), name: Some(name), wall: None, index: None };
    let Some(item) = app.dispatch(Command::ItemCreate(create)).ok().and_then(|outcome| outcome.items.first().copied())
    else {
        return;
    };
    let update = ItemUpdate { board, item, origin: Some(Some(origin)), ..Default::default() };
    let _ = app.dispatch(Command::ItemUpdate(update)); // a refusal is on the status line already
    app.status = String::new();
    if board == app.current {
        app.sel.set(item);
    }
}

/// [`IMAGE_CARD_WIDTH`] wide, as tall as the picture's aspect says (16:9 for a video, 4:3 when unknown).
fn image_card_size(asset: &ImportedAsset) -> V2 {
    let aspect = match (asset.size, asset.kind) {
        (Some((width, height)), _) if width > 0 && height > 0 => height as f32 / width as f32,
        (_, MediaKind::Video) => 9.0 / 16.0,
        _ => 3.0 / 4.0,
    };
    v2(IMAGE_CARD_WIDTH, IMAGE_CARD_WIDTH * aspect)
}

fn choose_image(app: &mut FrankApp, ctx: &egui::Context, board: BoardId, item: Id) {
    // ponytail: blocking dialog, like the media picker in import.rs; move both to rfd's async dialog together.
    let picked = rfd::FileDialog::new()
        .set_title("Choose a preview image")
        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "PNG", "JPG", "JPEG", "WEBP", "GIF"])
        .pick_file();
    let Some(path) = picked else { return };
    app.web.fetching.insert((board, item));
    app.web.workers.submit(ctx, &project::assets_dir(&app.root), Job::PreviewImageFile { board, item, path });
}

fn take_requests(ctx: &egui::Context) -> Vec<WebRequest> {
    let key = egui::Id::unique(REQUESTS_KEY);
    ctx.data_mut(|data| data.remove_temp::<Vec<WebRequest>>(key)).unwrap_or_default()
}

fn submit(app: &mut FrankApp, job: Job) {
    let assets_dir = project::assets_dir(&app.root);
    submit_with_dir(app, &assets_dir, job);
}

fn submit_with_dir(app: &mut FrankApp, assets_dir: &std::path::Path, job: Job) {
    // The context exists from the first frame on; before it (tests, startup) a default one only skips repaints.
    let ctx = app.web.ctx.clone().unwrap_or_default();
    app.web.workers.submit(&ctx, assets_dir, job);
}

/// The item on `board`, reading the open board from `app.doc` (the workspace's copy is stale while it is open).
fn item_on(app: &FrankApp, board: BoardId, item: Id) -> Option<&Item> {
    if board == app.current {
        return app.doc.item(item);
    }
    app.ws.board(board)?.doc.item(item)
}

/// The "Add link" window. Enter adds, Escape or Cancel closes it.
fn show_prompt(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut prompt) = app.web.prompt.take() else { return };
    let hint = match prompt.purpose {
        Purpose::Link => "Paste a link: a web page, YouTube, Vimeo, Google Maps or an image",
        Purpose::Map => "Paste a Google Maps link",
    };
    let title = match prompt.purpose {
        Purpose::Link => "Add link",
        Purpose::Map => "Add map",
    };
    let mut is_open = true;
    let mut submitted = false;
    let mut is_cancelled = false;
    // ponytail: my layout for the prompt (a small centred window); the v3 frame has no design for it.
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, vec2(0.0, PROMPT_TOP))
        .fixed_size(vec2(PROMPT_WIDTH, 0.0))
        .open(&mut is_open)
        .show(ctx, |ui| {
            let field = egui::TextEdit::singleline(&mut prompt.text).hint_text(hint).desired_width(f32::INFINITY);
            let response = ui.add(field);
            if prompt.is_new {
                response.request_focus();
                prompt.is_new = false;
            }
            let pressed_enter = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let can_add = looks_like_url(&prompt.text);
                submitted = (ui.add_enabled(can_add, egui::Button::new("Add")).clicked() || pressed_enter) && can_add;
                is_cancelled = ui.button("Cancel").clicked();
            });
        });
    let pressed_escape = ctx.input(|input| input.key_pressed(Key::Escape));
    if submitted {
        add_url(app, &prompt.text, prompt.at);
    } else if is_open && !is_cancelled && !pressed_escape {
        app.web.prompt = Some(prompt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> (FrankApp, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("fc-app-web-{}-{}", std::process::id(), rand_suffix()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        app.web.workers.held = Some(Vec::new());
        (app, dir)
    }

    fn held_jobs(app: &FrankApp) -> usize {
        app.web.workers.held.as_ref().map_or(0, Vec::len)
    }

    fn rand_suffix() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    #[test]
    fn only_a_lone_web_address_is_a_url() {
        assert!(looks_like_url(" https://example.com/a?b=c "));
        assert!(!looks_like_url("see https://example.com"));
        assert!(!looks_like_url("example.com"));
        assert!(!looks_like_url("javascript:alert(1)"));
    }

    #[test]
    fn a_pasted_page_url_becomes_a_selected_link_card_waiting_for_its_preview() {
        let (mut app, dir) = app();
        let item = add_url(&mut app, "https://example.com/post", V2::ZERO).unwrap();
        assert_eq!(app.sel.single(), Some(item));
        assert!(matches!(app.doc.item(item).unwrap().kind, ItemKind::Bookmark(_)));
        assert!(app.web.fetching.contains(&(app.current, item)), "its card shows a skeleton");
        assert_eq!(held_jobs(&app), 1, "its preview is queued for the worker");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_maps_url_becomes_a_map_and_opens_its_link() {
        let (mut app, dir) = app();
        let url = "https://www.google.com/maps/place/Big+Ben/@51.5007,-0.1246,17z";
        let item = add_url(&mut app, url, V2::ZERO).unwrap();
        let ItemKind::Map(place) = &app.doc.item(item).unwrap().kind else { panic!("not a map") };
        assert_eq!(place.name, "Big Ben");
        open_link(&mut app, item);
        assert_eq!(app.web.pending_open.as_deref(), Some(url));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_image_url_waits_for_its_download_before_any_card_exists() {
        let (mut app, dir) = app();
        let before = app.doc.items.len();
        assert_eq!(add_url(&mut app, "https://example.com/cat.png", V2::ZERO), None);
        assert_eq!(app.doc.items.len(), before);
        assert_eq!(held_jobs(&app), 1, "the download is queued");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_preview_for_a_deleted_card_is_dropped() {
        let (mut app, dir) = app();
        let board = app.current;
        let update = fc_core::kinds::bookmark::BookmarkUpdate { board, item: 999_999, ..Default::default() };
        let command = Command::Bookmark(fc_core::kinds::BookmarkCommand::Update(update));
        apply_if_still_there(&mut app, Some((board, 999_999)), command);
        assert!(!app.status.contains("does not exist"), "{}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typing_a_url_in_the_prompt_and_pressing_enter_adds_its_card() {
        let (mut app, dir) = app();
        let before = app.doc.items.len();
        ask_url(&mut app, v2(10.0, 20.0), Purpose::Link);
        let ctx = egui::Context::default();
        let frame = |app: &mut FrankApp, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| show(app, ui.ctx()));
            output.textures_delta.clear(); // no renderer in tests
        };
        frame(&mut app, Vec::new()); // the field takes the focus
        frame(&mut app, vec![egui::Event::Text("https://example.com/post".into())]);
        let enter = egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![enter]);
        assert_eq!(app.doc.items.len(), before + 1, "the card was added");
        assert!(app.web.prompt.is_none(), "the prompt closed");
        let item = app.doc.item(app.sel.single().unwrap()).unwrap();
        assert_eq!(item.transform.pos, v2(10.0, 20.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_finished_download_places_an_image_card_with_its_origin() {
        let (mut app, dir) = app();
        let asset = ImportedAsset {
            id: "a.png".into(),
            kind: MediaKind::Image,
            size: Some((400, 200)),
            original_name: "a.png".into(),
        };
        let origin = Origin::of_url("https://example.com/a.png");
        let board = app.current;
        place_media(&mut app, board, V2::ZERO, asset, origin);
        let item = app.doc.item(app.sel.single().unwrap()).unwrap();
        assert_eq!(item.transform.size, v2(IMAGE_CARD_WIDTH, IMAGE_CARD_WIDTH * 0.5));
        assert_eq!(item.origin.as_ref().map(|origin| origin.site.as_str()), Some("example.com"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
