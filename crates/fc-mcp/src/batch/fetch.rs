//! The web side of `items_create`: pictures from the image bank and from addresses, and link previews, fetched
//! several at a time within a time budget. Everything goes through `fc_net`, so the rules that keep a fetch off this
//! computer and the local network, and bound its time and size, hold for each entry.

use super::WebKind;
use fc_core::ItemKind;
use fc_core::assets::ImportedAsset;
use fc_core::kinds::Bookmark;
use fc_core::kinds::bookmark::{is_image_url, kind_for_url};
use fc_core::origin::Origin;
use fc_net::cards::{self, CardFetchError};
use fc_net::{FetchError, Limits, image_bank};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Fetches that run at the same time.
// ponytail: 6 is the number of connections a browser opens to one site; a bank or a news site doesn't mind it.
pub(super) const FETCH_THREADS: usize = 6;
/// How long a call may go on starting fetches. An entry not started by then is skipped and says so, so the call
/// answers within about this time plus one fetch (`PICTURE_LIMITS` bounds that).
// ponytail: 40 s leaves a host with a 60 s tool timeout room for the command and the answer.
pub(super) const FETCH_BUDGET: Duration = Duration::from_secs(40);
/// What one picture of a batch may take: 32 MB held in memory while it is stored, so `FETCH_THREADS` of them at once
/// are at most 192 MB, and 30 s. A bigger file goes in with `media_import` or `url_add`.
// ponytail: 32 MB covers a large photo or a long GIF, and 30 s a slow server; no spec gives a number. Raise them
// when a scenario needs bigger pictures and lower `FETCH_THREADS` to keep the memory the same.
const PICTURE_LIMITS: Limits = Limits {
    timeout: Duration::from_secs(30),
    max_bytes: 32 * 1024 * 1024,
    max_redirects: fc_net::DEFAULT_MAX_REDIRECTS,
};

/// Why an entry that was not started before the budget ran out says it was skipped.
pub(super) const OUT_OF_TIME: &str =
    "not fetched: the call's time for fetching ran out. Send this entry again in another call";

/// What a web entry became.
pub(super) enum WebItem {
    /// A picture stored in `assets/`, with its credit.
    Picture {
        asset: ImportedAsset,
        origin: Origin,
        name: String,
    },
    /// A card made without a download, and what could not be fetched for it.
    Card { kind: ItemKind, note: Option<String> },
}

/// Fetches one web entry into the project's `assets/` folder. A function value so a test can stand in for the web.
pub(super) type Fetch<'a> = &'a (dyn Fn(&WebKind, &Path) -> Result<WebItem, String> + Sync);

/// Runs `fetch` for every job, [`FETCH_THREADS`] at a time, and returns the results in the order of `jobs`. A job not
/// started before `budget` has passed is not run and comes back as [`OUT_OF_TIME`].
pub(super) fn fetch_all(
    jobs: &[&WebKind],
    assets_dir: &Path,
    fetch: Fetch<'_>,
    budget: Duration,
) -> Vec<Result<WebItem, String>> {
    let deadline = Instant::now() + budget;
    let next_job = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..FETCH_THREADS.min(jobs.len()) {
            let sender = sender.clone();
            let next_job = &next_job;
            scope.spawn(move || {
                loop {
                    let at = next_job.fetch_add(1, Ordering::Relaxed);
                    let Some(web) = jobs.get(at) else { return };
                    let result = if Instant::now() >= deadline {
                        Err(OUT_OF_TIME.to_owned())
                    } else {
                        fetch(web, assets_dir)
                    };
                    if sender.send((at, result)).is_err() {
                        return;
                    }
                }
            });
        }
    });
    drop(sender);
    let mut results: Vec<Option<Result<WebItem, String>>> = jobs.iter().map(|_| None).collect();
    for (at, result) in receiver {
        results[at] = Some(result);
    }
    results
        .into_iter()
        .map(|result| result.unwrap_or_else(|| Err(OUT_OF_TIME.to_owned())))
        .collect()
}

pub(super) fn fetch_from_web(web: &WebKind, assets_dir: &Path) -> Result<WebItem, String> {
    match web {
        WebKind::FromUrl { url } => from_url(url.trim(), assets_dir),
        WebKind::FromImageBank { image } => from_image_bank(image, assets_dir),
    }
}

/// An image of the bank, with the credit Openverse has for it (read again here, so a credit can't be made up).
fn from_image_bank(id: &str, assets_dir: &Path) -> Result<WebItem, String> {
    let image = image_bank::image(id).map_err(|error| error.to_string())?;
    let (asset, origin) =
        image_bank::download_with(assets_dir, &image, PICTURE_LIMITS).map_err(|error| error.to_string())?;
    let name = if image.title.is_empty() {
        asset.original_name.clone()
    } else {
        image.title
    };
    Ok(WebItem::Picture { asset, origin, name })
}

/// What `url_add` makes of an address.
fn from_url(url: &str, assets_dir: &Path) -> Result<WebItem, String> {
    let kind = kind_for_url(url).map_err(|error| error.0)?;
    if is_image_url(url) {
        return match cards::download_media_with(assets_dir, url, PICTURE_LIMITS) {
            Ok((asset, origin)) => {
                let name = asset.original_name.clone();
                Ok(WebItem::Picture { asset, origin, name })
            }
            Err(error) if is_refused_address(&error) => Err(error.to_string()),
            // Like `url_add` and the app: a picture that can't be downloaded stays as a link to it.
            Err(error) => Ok(WebItem::Card {
                kind,
                note: Some(format!("{url}: the picture could not be downloaded ({error})")),
            }),
        };
    }
    match kind {
        ItemKind::Bookmark(bookmark) => link_card(bookmark, url, assets_dir),
        ItemKind::Map(place) => {
            let note = format!("{url}: a map card has no map picture yet; map_preview_fetch adds it");
            Ok(WebItem::Card {
                kind: ItemKind::Map(place),
                note: Some(note),
            })
        }
        other => Ok(WebItem::Card {
            kind: other,
            note: None,
        }),
    }
}

/// A link card with its preview, or the bare card and what went wrong when the page can't be read.
fn link_card(bookmark: Bookmark, url: &str, assets_dir: &Path) -> Result<WebItem, String> {
    match cards::fetch_link_preview(assets_dir, &bookmark) {
        Ok(preview) => Ok(WebItem::Card {
            kind: ItemKind::Bookmark(bookmark.with_preview(preview)),
            note: None,
        }),
        Err(error) if is_refused_address(&error) => Err(error.to_string()),
        Err(error) => {
            let note = format!("{url}: the preview could not be fetched ({error}); the card keeps its address");
            Ok(WebItem::Card {
                kind: ItemKind::Bookmark(bookmark),
                note: Some(note),
            })
        }
    }
}

/// Whether the address itself was refused (not a web address, or one on this computer or its network), which is
/// no reason to make a card for it, as against a server that didn't answer.
fn is_refused_address(error: &CardFetchError) -> bool {
    matches!(
        error,
        CardFetchError::Fetch(FetchError::BlockedAddress(_) | FetchError::BadUrl(_))
    )
}
