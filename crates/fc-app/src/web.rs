//! Web cards in the app: adding a URL (link card, web video, map or image, DR5.4, DR5.8.1, DR5.10, DR5.5.1),
//! fetching previews on the web worker (`net.rs`), opening links in the browser (DR5.4.3), and the "Add link"
//! prompt.
//!
//! Every model change is a command through `app.dispatch` (MCP parity: `url_add`, `bookmark_preview_fetch`,
//! `map_preview_fetch` and `bookmark_update` / `map_update` do the same over MCP). A preview lands as its own
//! command when the fetch finishes, so it undoes as its own step after the card's creation.
//!
//! A preview that fails to load raises an error toast with Retry (E-03), which fetches it again; the card itself
//! shows its failed state (`canvas/cards/bookmark.rs`).
//!
//! Entry points for other areas: [`add_url`] (paste a URL, DR4.5.4), [`looks_like_url`], [`open_link`] (double-
//! click), [`ask_url`] (menus), [`request`] (inspector buttons, which have no `FrankApp`), [`image_bank::open`]
//! (the image bank window, DR15.4).

pub mod image_bank;
mod player;

use crate::app::FrankApp;
use crate::banner::{self, Banner};
use crate::net::{DoneResult, Job, NetWorkers, Reach};
use crate::theme;
use crate::toast::{self, Toast};
use crate::widgets::{self, ButtonKind, ButtonSize, MenuRowKind};
use eframe::egui::{self, Key};
use fc_core::assets::ImportedAsset;
use fc_core::command::{Command, ItemCreate, ItemUpdate};
use fc_core::origin::Origin;
use fc_core::kinds::bookmark::{WebEmbed, is_image_url, kind_for_url};
use fc_core::video::{self, WebFrame};
use fc_core::{BoardId, Id, Item, ItemKind, V2, place, project, v2};
use std::collections::HashSet;
use std::ops::ControlFlow;
use crate::i18n::{tr, trf};

/// Width of the "Add link" prompt's content (points).
const PROMPT_WIDTH: f32 = 420.0;
/// Gap between the prompt's field and the hint under it.
const HINT_GAP: f32 = 8.0;
/// Names the Retry action of the failed preview toast (`toast::take_clicked`).
const RETRY_KEY: &str = "web-retry";
/// The offline banner's action.
const RETRY_NOW: &str = "Retry now";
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
    /// Link cards waiting for a picked preview image: their failure has no Retry (it would ask for a file again).
    picking_image: HashSet<(BoardId, Id)>,
    /// The card whose preview failed last, for the error toast's Retry. A newer failure replaces it.
    retry: Option<(BoardId, Id)>,
    /// Cards whose preview got no answer from the network, for the offline banner's "Retry now".
    waiting_for_network: HashSet<(BoardId, Id)>,
    /// The image bank window (DR15.4).
    pub bank: image_bank::ImageBankState,
}

#[cfg(test)]
impl WebState {
    /// Tests of other areas: keep queued jobs instead of reaching the network.
    pub fn hold_jobs(&mut self) {
        self.workers.held = Some(Vec::new());
    }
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
    /// "Import web page…" in a design space: the page becomes layers, not a card (I7.4).
    Page,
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
    if toast::take_clicked(ctx, RETRY_KEY)
        && let Some((board, item)) = app.web.retry.take()
    {
        fetch_preview(app, ctx, board, item);
    }
    place_finished(app, ctx);
    for request in take_requests(ctx) {
        match request {
            WebRequest::Refresh { board, item } => fetch_preview(app, ctx, board, item),
            WebRequest::ChooseImage { board, item } => choose_image(app, ctx, board, item),
        }
    }
    show_prompt(app, ctx);
    image_bank::show(app, ctx);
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
        app.status = trf("Downloading {}…", &[&url]);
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
    // A web video plays in the mini player when this machine has one (DR5.8.1), else in the browser.
    if let ItemKind::Bookmark(bookmark) = &found.kind
        && let Some(embed) = &bookmark.embed
        && player::play(&embed.player_url())
    {
        return;
    }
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
    let embed = match &found.kind {
        ItemKind::Bookmark(bookmark) => bookmark.embed.clone(),
        _ => None,
    };
    if let Some(embed) = &embed
        && player::is_available()
        && widgets::menu_row(ui, MenuRowKind::Default, Some(crate::icons::Icon::Play), "Play in mini player", "")
            .clicked()
    {
        player::play(&embed.player_url());
        ui.close();
    }
    let label = match (&found.origin, is_web_card) {
        (_, true) if embed.is_some() => "Open in browser".to_owned(),
        (_, true) => "Open link".to_owned(),
        (Some(origin), false) => format!("Open source ({})", origin.site),
        (None, false) => return ControlFlow::Continue(()),
    };
    if widgets::menu_row(ui, MenuRowKind::Default, Some(crate::icons::Icon::ArrowSquareOut), &label, "").clicked() {
        app.web.pending_open = Some(link);
        ui.close();
    }
    let refresh = Some(crate::icons::Icon::ArrowClockwise);
    if is_web_card && widgets::menu_row(ui, MenuRowKind::Default, refresh, "Refresh preview", "").clicked() {
        let board = app.current;
        let ctx = ui.ctx().clone();
        fetch_preview(app, &ctx, board, id);
        ui.close();
    }
    if let Some(embed) = &embed {
        grab_frame_menu(app, ui, id, embed);
    }
    ControlFlow::Continue(())
}

/// "Grab frame ›" on a web video card (DR5.8.3): one row per still its service publishes (YouTube: cover, near the
/// start, middle, near the end; Vimeo: cover). The still downloads on the web worker and lands next to the card,
/// linked from it, like an uploaded video's grabbed frame (MCP `video_frame_grab` with `still`).
fn grab_frame_menu(app: &mut FrankApp, ui: &mut egui::Ui, item: Id, embed: &WebEmbed) {
    let picked = crate::canvas::menu::submenu(ui, "Grab frame", true, |ui| {
        let mut picked = None;
        for still in WebFrame::offered_by(embed) {
            if widgets::menu_row(ui, MenuRowKind::Default, None, still.label(), "").clicked() {
                picked = Some(*still);
            }
        }
        picked
    });
    let Some(Some(still)) = picked else { return };
    ui.close();
    let board = app.current;
    submit(app, Job::WebFrame { board, item, embed: embed.clone(), still });
    app.status = trf("Grabbing the {} of the video…", &[&tr(still.label()).to_lowercase()]);
}

/// Places a downloaded web video still next to its card, linked from it and credited to the video's page. Nothing
/// happens when the card is gone.
fn place_web_frame(app: &mut FrankApp, board: BoardId, video: Id, asset: ImportedAsset, still: WebFrame) {
    let Some(doc) = doc_on(app, board) else { return };
    let create = match video::web_frame_create(doc, board, video, asset.id, asset.size, still) {
        Ok(create) => create,
        Err(error) => {
            app.status = trf("Couldn't place the frame: {}", &[&error]);
            return;
        }
    };
    let Ok(created) = app.dispatch(Command::ItemCreate(create)) else { return };
    let Some(&image) = created.items.first() else { return };
    // A refused link or credit leaves the frame on the board; the status line says why.
    let _ = app.dispatch(Command::LinkCreate(video::frame_link(board, video, image)));
    let origin = doc_on(app, board).and_then(|doc| video::frame_origin(doc, board, video, image));
    if let Some(origin) = origin {
        let _ = app.dispatch(Command::ItemUpdate(origin));
    }
    app.status = trf("Grabbed the {} of the video", &[&tr(still.label()).to_lowercase()]);
    if board == app.current {
        app.sel.set(image);
    }
}

/// A board's document, reading the open board from `app.doc` (the workspace's copy is stale while it is open).
fn doc_on(app: &FrankApp, board: BoardId) -> Option<&fc_core::Document> {
    if board == app.current {
        return Some(&app.doc);
    }
    app.ws.board(board).map(|found| &found.doc)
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
fn place_finished(app: &mut FrankApp, ctx: &egui::Context) {
    for done in app.web.workers.drain() {
        let was_image_pick = done.card.is_some_and(|card| app.web.picking_image.remove(&card));
        if let Some(card) = done.card {
            app.web.fetching.remove(&card);
            note_network(app, card, &done.reach);
        }
        match done.result {
            DoneResult::Apply(command) => apply_if_still_there(app, done.card, command),
            DoneResult::Media { board, at, asset, origin } => place_media(app, board, at, asset, origin),
            DoneResult::MediaFailed { board, at, url, reason } => {
                // The download failed: keep the URL as a link card, like a page whose preview failed. The link card
                // fetches its own preview, so the toast needs no Retry.
                app.status = trf("Couldn't download {}: {}", &[&url, &reason]);
                toast::push(ctx, Toast::error("Couldn't download the image; added it as a link"));
                if let Some(item) = create_card(app, board, &url, at)
                    && board == app.current
                {
                    app.sel.set(item);
                }
            }
            DoneResult::Failed(reason) => report_failure(app, ctx, done.card, was_image_pick, reason),
            DoneResult::BankPage { query, filters, page, result } => {
                image_bank::receive_page(app, image_bank::Search { query, filters, page }, result);
            }
            DoneResult::BankThumbnail { id, thumbnail } => image_bank::receive_thumbnail(app, ctx, id, thumbnail),
            DoneResult::WebFrame { board, item, asset, still } => place_web_frame(app, board, item, asset, still),
            DoneResult::Layers { board, at, result } => crate::design::import_layers::finish(app, board, at, result),
        }
    }
}

/// Remembers the cards that couldn't reach the network, and forgets a card the moment it does.
fn note_network(app: &mut FrankApp, card: (BoardId, Id), reach: &Reach) {
    match reach {
        Reach::Unreachable { .. } => {
            app.web.waiting_for_network.insert(card);
        }
        Reach::Reached => {
            app.web.waiting_for_network.remove(&card);
        }
        Reach::Unknown => {}
    }
}

/// The offline banner under the top bar (E-03) while the web worker can't reach the network. Its "Retry now"
/// fetches again the previews that got no answer.
pub fn show_offline_banner(app: &mut FrankApp, ui: &mut egui::Ui) {
    if !app.web.workers.reachability.is_offline() {
        return;
    }
    if banner::show(ui, &Banner::offline(RETRY_NOW)) {
        retry_waiting(app, ui.ctx());
    }
}

/// Fetches again the previews that got no answer from the network, and starts counting failures from zero.
fn retry_waiting(app: &mut FrankApp, ctx: &egui::Context) {
    app.web.workers.reachability.reset();
    let mut cards: Vec<(BoardId, Id)> = app.web.waiting_for_network.drain().collect();
    cards.sort_unstable();
    for (board, item) in cards {
        fetch_preview(app, ctx, board, item);
    }
}

/// Puts a failed fetch on the status line and raises its error toast (E-03). A link or map card's preview gets
/// Retry; a picked preview image doesn't (picking it again is the retry).
fn report_failure(
    app: &mut FrankApp,
    ctx: &egui::Context,
    card: Option<(BoardId, Id)>,
    was_image_pick: bool,
    reason: String,
) {
    // The worker words it "No preview for example.com: <error>"; the toast keeps the part before the error.
    let headline = reason.split(": ").next().unwrap_or(&reason).to_owned();
    app.status = reason;
    let retry = card.filter(|&(board, item)| {
        !was_image_pick && item_on(app, board, item).is_some_and(|found| has_preview(&found.kind))
    });
    let Some(card) = retry else {
        toast::push(ctx, Toast::error(headline));
        return;
    };
    app.web.retry = Some(card);
    toast::push(ctx, Toast::error(headline).with_action("Retry", RETRY_KEY));
}

/// Whether a card's kind has a preview the web worker fetches (link and map cards).
fn has_preview(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Bookmark(_) | ItemKind::Map(_))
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

/// The size of an image card made from a URL: a dropped file's (`place::media_card_size`).
fn image_card_size(asset: &ImportedAsset) -> V2 {
    let pixels = asset.size.map(|(width, height)| v2(width as f32, height as f32));
    place::media_card_size(pixels, asset.kind)
}

fn choose_image(app: &mut FrankApp, ctx: &egui::Context, board: BoardId, item: Id) {
    // ponytail: blocking dialog, like the media picker in import.rs; move both to rfd's async dialog together.
    let picked = rfd::FileDialog::new()
        .set_title("Choose a preview image")
        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "PNG", "JPG", "JPEG", "WEBP", "GIF"])
        .pick_file();
    let Some(path) = picked else { return };
    app.web.fetching.insert((board, item));
    app.web.picking_image.insert((board, item));
    app.web.workers.submit(ctx, &project::assets_dir(&app.root), Job::PreviewImageFile { board, item, path });
}

fn take_requests(ctx: &egui::Context) -> Vec<WebRequest> {
    let key = egui::Id::unique(REQUESTS_KEY);
    ctx.data_mut(|data| data.remove_temp::<Vec<WebRequest>>(key)).unwrap_or_default()
}

/// Queues `job` on the web worker (for areas that have their own jobs, like the Design page import).
pub fn queue(app: &mut FrankApp, job: Job) {
    submit(app, job);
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

/// The "Add link" modal (kit `Modal`): a field, a hint under it, Add and Cancel. Enter adds, Escape, the close
/// button, a click on the scrim or Cancel closes it.
// ponytail: my layout for the prompt (a small kit modal); the pen has no design for it.
fn show_prompt(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut prompt) = app.web.prompt.take() else { return };
    let hint = match prompt.purpose {
        Purpose::Link => "A web page, YouTube, Vimeo, Google Maps or an image",
        Purpose::Map => "A Google Maps link",
        Purpose::Page => "A public web page: it becomes frames, text and images you can edit",
    };
    let title = match prompt.purpose {
        Purpose::Link => "Add link",
        Purpose::Map => "Add map",
        Purpose::Page => "Import web page",
    };
    let confirm = if prompt.purpose == Purpose::Page { "Import" } else { "Add" };
    let mut submitted = false;
    let mut is_cancelled = false;
    let modal = egui::Modal::new(egui::Id::unique("fc-add-link"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(PROMPT_WIDTH);
        if widgets::modal_title_bar(ui, title).clicked() {
            is_cancelled = true;
        }
        let field = widgets::Input::new(&mut prompt.text).hint("https://").width(PROMPT_WIDTH);
        let field = field.id_salt("fc-add-link-url");
        let response = field.show(ui);
        if prompt.is_new {
            response.request_focus();
            prompt.is_new = false;
        }
        ui.add_space(HINT_GAP);
        ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        let pressed_enter = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let can_add = looks_like_url(&prompt.text);
        widgets::modal_footer(ui, |ui| {
            let add = ui.add_enabled_ui(can_add, |ui| {
                widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, confirm)
            });
            let add = add.inner;
            submitted = (add.clicked() || pressed_enter) && can_add;
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                is_cancelled = true;
            }
        });
    });
    if submitted && prompt.purpose == Purpose::Page {
        crate::design::import_layers::import_url(app, &prompt.text, prompt.at);
    } else if submitted {
        add_url(app, &prompt.text, prompt.at);
    } else if !is_cancelled && !shown.should_close() {
        app.web.prompt = Some(prompt);
    }
}

/// Tests of other modules: the web worker keeps its jobs instead of running them, so nothing reaches the network.
#[cfg(test)]
pub(crate) fn hold_jobs(app: &mut FrankApp) {
    app.web.workers.held = Some(Vec::new());
}

/// Tests of other modules: how many jobs the web worker is holding (see [`hold_jobs`]).
#[cfg(test)]
pub(crate) fn held_job_count(app: &FrankApp) -> usize {
    app.web.workers.held.as_ref().map_or(0, Vec::len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::MediaKind;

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
    fn a_failed_link_preview_keeps_its_card_for_retry_but_a_failed_picked_image_does_not() {
        let (mut app, dir) = app();
        let ctx = egui::Context::default();
        let item = add_url(&mut app, "https://example.com/post", V2::ZERO).unwrap();
        let card = Some((app.current, item));
        report_failure(&mut app, &ctx, card, true, "Couldn't use /tmp/a.txt: not an image".to_owned());
        assert_eq!(app.web.retry, None, "picking the image again is the retry");
        report_failure(&mut app, &ctx, card, false, "No preview for example.com: timed out".to_owned());
        assert_eq!(app.web.retry, card);
        assert_eq!(app.status, "No preview for example.com: timed out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn retry_now_fetches_again_only_the_previews_that_got_no_answer_and_forgets_the_failures() {
        let (mut app, dir) = app();
        let ctx = egui::Context::default();
        let silent = add_url(&mut app, "https://silent.example/post", V2::ZERO).unwrap();
        let answered = add_url(&mut app, "https://answered.example/post", V2::ZERO).unwrap();
        app.web.workers.held = Some(Vec::new());
        let board = app.current;
        let unreachable = Reach::Unreachable { host: "silent.example".into() };
        note_network(&mut app, (board, silent), &unreachable);
        note_network(&mut app, (board, answered), &unreachable);
        note_network(&mut app, (board, answered), &Reach::Reached);
        retry_waiting(&mut app, &ctx);
        assert_eq!(held_jobs(&app), 1, "one preview is asked again");
        assert!(app.web.fetching.contains(&(board, silent)));
        assert!(app.web.waiting_for_network.is_empty());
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
        assert_eq!(item.transform.size, v2(place::MEDIA_CARD_WIDTH, place::MEDIA_CARD_WIDTH * 0.5));
        assert_eq!(item.origin.as_ref().map(|origin| origin.site.as_str()), Some("example.com"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grabbing_a_web_video_still_queues_it_and_places_it_linked_and_credited_next_to_the_card() {
        let (mut app, dir) = app();
        app.doc = fc_core::Document::default();
        let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        let video = add_url(&mut app, url, V2::ZERO).expect("a web video card");
        let ItemKind::Bookmark(bookmark) = &app.doc.item(video).unwrap().kind else { panic!("not a link card") };
        let embed = bookmark.embed.clone().unwrap();
        let board = app.current;
        submit(&mut app, Job::WebFrame { board, item: video, embed, still: WebFrame::Middle });
        assert_eq!(held_jobs(&app), 2, "the preview and the still wait on the worker");

        let asset = ImportedAsset {
            id: "still.jpg".into(),
            kind: MediaKind::Image,
            size: Some((480, 360)),
            original_name: "hq2.jpg".into(),
        };
        place_web_frame(&mut app, board, video, asset, WebFrame::Middle);
        let frame = app.sel.single().expect("the frame is selected");
        let item = app.doc.item(frame).unwrap();
        assert!(item.name.ends_with("· middle"), "{}", item.name);
        let is_linked = app.doc.links.iter().any(|link| {
            link.from.item_id() == Some(video) && link.to.item_id() == Some(frame)
        });
        assert!(is_linked, "the video links to its frame");
        assert_eq!(item.origin.as_ref().map(|origin| origin.url.as_str()), Some(url));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
