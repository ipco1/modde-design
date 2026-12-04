//! Links and images dragged in from a browser (DR15.2).
//!
//! A browser drags a link or an image out as its web address, not as a file. winit 0.30 reads only files from a drag,
//! so the workspace uses a patched winit (`ipco1/winit`, root `Cargo.toml`) that reports a dragged `http` or `https` address
//! through the same events as a dropped file, with the path made of the address's text. [`web_address`] tells those
//! "paths" from real files, and [`drop_addresses`] makes the cards: an image address becomes an image once it has
//! downloaded, any other address a link card (a web video, a map or a page, with its preview fetched), all through
//! [`web::add_url`](crate::web::add_url) like a pasted address. Several addresses land in a grid around the drop
//! point, like several dropped files.
//!
//! Only Linux (X11 and XWayland) and Windows have the patch. On macOS and native Wayland nothing here runs, and
//! pasting the address (Ctrl+V) is the way in.
// ponytail: addresses dropped on a wall land beside it, not stacked in it, because the card is made before the wall
// is looked at; files dropped on a wall do stack. Drag the card in, or drop on the empty board.

use crate::app::FrankApp;
use crate::i18n::{tr_count, trf};
use fc_core::kinds::bookmark::{is_image_url, kind_for_url};
use fc_core::place::{self, DROP_GAP, MEDIA_CARD_WIDTH};
use fc_core::{V2, command, v2};
use std::path::Path;

/// Most addresses one drop makes cards for. A page can offer a whole selection of links; a drop that big is
/// almost surely a mistake, and each address starts a download or a page fetch.
const MAX_DROPPED_ADDRESSES: usize = 24;
/// Height of an image card before its picture has downloaded, as a share of its width.
const IMAGE_ASPECT: f32 = 0.75;

/// The text of `path` when it starts like a web address (`http://` or `https://`). The drop overlay uses this one for
/// what hovers, because it runs every frame and doesn't touch the disk.
pub fn web_address_text(path: &Path) -> Option<&str> {
    let text = path.to_str()?;
    let has_scheme = ["http://", "https://"]
        .iter()
        .any(|scheme| text.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)));
    if has_scheme { Some(text) } else { None }
}

/// The web address a dropped "file" stands for, when the patched winit made it from one (see the module docs).
/// `None` for a real path, including a file whose path starts like an address: nothing is downloaded when the path
/// exists.
pub fn web_address(path: &Path) -> Option<&str> {
    web_address_text(path).filter(|_| !path.exists())
}

/// Makes the cards for dropped web `addresses` around world point `at`, selects the ones that exist at once (an
/// image address has no card until its download ends), and says on the status line what it did.
pub fn drop_addresses(app: &mut FrankApp, addresses: &[String], at: V2) {
    if let Some(error) = crate::present::local_edit_refusal(app, None) {
        app.status = error.to_string();
        return;
    }
    let shown = &addresses[..addresses.len().min(MAX_DROPPED_ADDRESSES)];
    let sizes: Vec<V2> = shown.iter().map(|address| card_size(address)).collect();
    let centers = place::grid_centers(&sizes, at, MEDIA_CARD_WIDTH, DROP_GAP);
    let mut new_cards = Vec::new();
    for (address, center) in shown.iter().zip(centers) {
        if let Some(card) = crate::web::add_url(app, address, center) {
            new_cards.push(card);
        }
    }
    if !new_cards.is_empty() {
        app.sel.items = new_cards;
        app.sel.link = None;
    }
    app.status = status_line(shown.len(), addresses.len() - shown.len());
}

/// The size a card for `address` takes before its preview or picture arrives, for the grid.
fn card_size(address: &str) -> V2 {
    if is_image_url(address) {
        return v2(MEDIA_CARD_WIDTH, MEDIA_CARD_WIDTH * IMAGE_ASPECT);
    }
    match kind_for_url(address) {
        Ok(kind) => command::default_size(&kind),
        Err(_) => v2(MEDIA_CARD_WIDTH, MEDIA_CARD_WIDTH * IMAGE_ASPECT),
    }
}

fn status_line(added: usize, left_out: usize) -> String {
    let line = tr_count(added, "Added {} link from the browser", "Added {} links from the browser");
    if left_out == 0 {
        return line;
    }
    trf("{} · {} more left out", &[&line, &left_out])
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ItemKind;
    use std::path::PathBuf;

    fn app() -> (FrankApp, PathBuf) {
        let dir = std::env::temp_dir().join(format!("fc-web-drops-{}-{}", std::process::id(), next_suffix()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        app.doc = fc_core::Document::default();
        // The web worker keeps its jobs, so the tests never reach the network.
        crate::web::hold_jobs(&mut app);
        (app, dir)
    }

    fn next_suffix() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    #[test]
    fn only_http_and_https_text_is_a_web_address_and_a_real_file_is_not() {
        assert_eq!(web_address(Path::new("https://example.com/a.png?x=1")), Some("https://example.com/a.png?x=1"));
        assert_eq!(web_address(Path::new("HTTP://EXAMPLE.COM/")), Some("HTTP://EXAMPLE.COM/"));
        assert_eq!(web_address(Path::new("/home/me/photo.png")), None);
        assert_eq!(web_address(Path::new("ftp://example.com/a")), None);
        assert_eq!(web_address(Path::new("javascript:alert(1)")), None);
        assert_eq!(web_address(Path::new("htt\u{e9}://example.com")), None, "not cut inside a character");
        assert_eq!(web_address(Path::new("")), None);
    }

    #[test]
    fn a_path_that_names_a_real_file_is_never_a_download() {
        let dir = std::env::temp_dir().join(format!("fc-web-drops-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("https:");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("odd.png");
        std::fs::write(&file, b"x").unwrap();
        // Relative to the folder it exists; as a bare path it is the text "https://..." and doesn't.
        let address = file.to_str().unwrap();
        assert_eq!(web_address(Path::new(address)), None, "an absolute path has no scheme");
        let previous = std::env::current_dir().unwrap();
        std::env::set_current_dir(&dir).unwrap();
        let existing = web_address(Path::new("https:/odd.png"));
        let missing = web_address(Path::new("https://example.com/odd.png"));
        std::env::set_current_dir(previous).unwrap();
        assert_eq!(existing, None, "a scheme-like path that exists is a file");
        assert_eq!(missing, Some("https://example.com/odd.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dropped_links_become_link_cards_in_a_grid_around_the_drop_point_and_are_selected() {
        let (mut app, dir) = app();
        let at = v2(1000.0, 500.0);
        let addresses = ["https://example.com/one", "https://example.com/two", "https://example.com/three"];
        drop_addresses(&mut app, &addresses.map(str::to_owned), at);
        assert_eq!(app.doc.items.len(), 3);
        assert!(app.doc.items.iter().all(|item| matches!(item.kind, ItemKind::Bookmark(_))));
        assert_eq!(app.sel.items.len(), 3, "the new cards are selected");
        // Two columns for three cards, centred on the drop point.
        let xs: Vec<f32> = app.doc.items.iter().map(|item| item.transform.pos.x).collect();
        assert!(xs[0] < at.x && xs[1] > at.x, "the first row straddles the drop point: {xs:?}");
        assert_eq!(xs[0], xs[2], "the third card starts the second row");
        assert_eq!(app.status, "Added 3 links from the browser");
        assert_eq!(crate::web::held_job_count(&app), 3, "each link's preview waits on the web worker");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dropped_image_address_waits_for_its_download_and_makes_no_card_yet() {
        let (mut app, dir) = app();
        drop_addresses(&mut app, &["https://example.com/cat.png".to_owned()], v2(0.0, 0.0));
        assert!(app.doc.items.is_empty(), "the card comes when the picture has downloaded");
        assert_eq!(crate::web::held_job_count(&app), 1, "the download is queued");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_drop_of_many_addresses_makes_cards_for_the_first_ones_and_says_how_many_it_left_out() {
        let (mut app, dir) = app();
        let many = MAX_DROPPED_ADDRESSES + 5;
        let addresses: Vec<String> = (0..many).map(|n| format!("https://example.com/{n}")).collect();
        drop_addresses(&mut app, &addresses, v2(0.0, 0.0));
        assert_eq!(app.doc.items.len(), MAX_DROPPED_ADDRESSES);
        assert!(app.status.ends_with("5 more left out"), "{}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_address_that_is_not_a_link_the_app_can_make_adds_nothing() {
        let (mut app, dir) = app();
        drop_addresses(&mut app, &["https://".to_owned()], v2(0.0, 0.0));
        assert!(app.doc.items.is_empty());
        assert_eq!(crate::web::held_job_count(&app), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
