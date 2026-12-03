//! The small pictures a board needs, made for a call: from memory when an earlier call made them, else made now on
//! up to [`WORKERS`] threads and kept (`cache.rs`).
//!
//! A call has a time budget ([`FETCH_BUDGET`]). What it didn't get to is reported as pending and made by the next
//! call, which finds the rest already in memory, so a heavy board converges instead of failing. A decoder that
//! panics on a hostile file costs that picture only.

use super::cache::{CacheKey, lock_cache};
use super::decode::{MAX_SIDE, Shape, SmallCopy, poster_copy, read_asset, still_copy};
use fc_core::assets::{self, AssetId};
use fc_core::export::board_picture::{PictureKey, PictureKind, PictureRequest, Pictures};
use fc_core::math::V2;
use serde::Serialize;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Threads that make copies at once. The machine has few cores, and an agent's call isn't worth all of them.
const WORKERS: usize = 4;

/// How long one call makes copies before it leaves the rest for the next one.
const FETCH_BUDGET: Duration = Duration::from_secs(25);

/// Sides a copy is made at; a picture asks for the next step up, so nearby sizes share a copy.
const SIDE_STEPS: [u32; 15] = [
    32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096,
];

/// Most failures a report lists.
const MAX_LISTED_FAILURES: usize = 20;

/// The cache's key for a copy that was asked for.
fn cache_key(item: &Wanted) -> CacheKey {
    CacheKey { asset: item.key.asset.clone(), kind: item.key.kind, side: item.side }
}

// ------------------------------------------------------------------------------------------------ many files

/// A copy that was asked for, with the size step it is made at.
struct Wanted {
    key: PictureKey,
    side: u32,
}

/// What a call found and made.
#[derive(Debug, Default, Serialize)]
pub(super) struct Report {
    /// Small pictures in the image.
    pub shown: usize,
    /// Of those, how many were already made by an earlier call.
    pub from_memory: usize,
    /// Of those, how many this call made.
    pub made: usize,
    /// Pictures this call ran out of time before making: ask again, and it carries on from here.
    pub pending: usize,
    /// Pictures that couldn't be made, and why: their cards are drawn as grey boxes.
    pub failed: Vec<Failure>,
}

#[derive(Debug, Serialize)]
pub(super) struct Failure {
    pub asset: AssetId,
    pub reason: String,
}

/// What [`fetch`] hands back: the pictures, and what happened.
pub(super) struct Fetched {
    pub pictures: Pictures,
    pub report: Report,
}

/// The side a picture of `size` world units is made at when a world unit gets `scale` pixels: the size step above
/// what is needed.
fn side_for(size: V2, scale: f32) -> u32 {
    let needed = size.x.max(size.y) * scale;
    if !needed.is_finite() || needed <= 0.0 {
        return SIDE_STEPS[0];
    }
    let needed = needed.ceil().min(MAX_SIDE as f32) as u32;
    SIDE_STEPS
        .iter()
        .copied()
        .find(|step| *step >= needed)
        .unwrap_or(MAX_SIDE)
}

/// The small pictures for `requests` at `scale` pixels per world unit: from memory when an earlier call made them,
/// else made now on several threads within the time budget.
pub(super) fn fetch(assets_dir: &Path, requests: &[PictureRequest], scale: f32) -> Fetched {
    let started = Instant::now();
    let wanted: Vec<Wanted> = requests
        .iter()
        .map(|request| Wanted {
            key: request.key.clone(),
            side: side_for(request.size, scale),
        })
        .collect();
    let mut fetched = Fetched {
        pictures: Pictures::default(),
        report: Report::default(),
    };
    let mut to_make: Vec<&Wanted> = Vec::new();
    {
        let mut cache = lock_cache();
        for item in &wanted {
            match cache.get(&cache_key(item)) {
                Some(uri) => {
                    fetched.pictures.insert(item.key.clone(), uri.to_string());
                    fetched.report.from_memory += 1;
                }
                None => to_make.push(item),
            }
        }
    }
    for (item, outcome) in make_all(assets_dir, &to_make, started) {
        match outcome {
            Outcome::Made(uri) => {
                fetched.pictures.insert(item.key.clone(), uri.to_string());
                fetched.report.made += 1;
                lock_cache().put(cache_key(item), uri);
            }
            Outcome::Failed(reason) => {
                if fetched.report.failed.len() < MAX_LISTED_FAILURES {
                    fetched.report.failed.push(Failure {
                        asset: item.key.asset.clone(),
                        reason,
                    });
                }
            }
            Outcome::Skipped => fetched.report.pending += 1,
        }
    }
    fetched.report.shown = fetched.pictures.len();
    fetched
}

enum Outcome {
    Made(Arc<str>),
    Failed(String),
    /// Not tried: the time budget was used up.
    Skipped,
}

/// Makes every copy in `to_make` on several threads, in the order given, until the budget is used up.
fn make_all<'a>(assets_dir: &Path, to_make: &[&'a Wanted], started: Instant) -> Vec<(&'a Wanted, Outcome)> {
    if to_make.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(1, WORKERS)
        .min(to_make.len());
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Outcome)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = to_make.get(index) else { break };
                    let outcome = if started.elapsed() > FETCH_BUDGET {
                        Outcome::Skipped
                    } else {
                        make_one(assets_dir, item)
                    };
                    done.lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .push((index, outcome));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    done.sort_by_key(|(index, _)| *index);
    done.into_iter()
        .map(|(index, outcome)| (to_make[index], outcome))
        .collect()
}

/// One copy. A decoder that panics on a bad file fails this picture, not the call.
fn make_one(assets_dir: &Path, item: &Wanted) -> Outcome {
    let made = std::panic::catch_unwind(AssertUnwindSafe(|| make(assets_dir, item)));
    match made {
        Ok(Ok(copy)) => Outcome::Made(Arc::from(copy.data_uri())),
        Ok(Err(reason)) => Outcome::Failed(reason),
        Err(_) => Outcome::Failed("the decoder stopped on this file".to_owned()),
    }
}

fn make(assets_dir: &Path, item: &Wanted) -> Result<SmallCopy, String> {
    let asset = item.key.asset.as_str();
    match item.key.kind {
        PictureKind::Still => {
            let bytes = read_asset(assets_dir, asset)?;
            still_copy(&bytes, asset, item.side, Shape::Covering, None)
        }
        PictureKind::VideoPoster => {
            fc_core::kinds::image::check_asset_id(asset).map_err(|error| error.to_string())?;
            poster_copy(&assets::asset_path(assets_dir, asset), None, item.side)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::math::v2;
    use image::{ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;

    #[test]
    fn a_side_is_rounded_up_to_the_next_step_so_nearby_sizes_share_a_copy() {
        assert_eq!(side_for(v2(100.0, 40.0), 1.0), 128);
        assert_eq!(side_for(v2(100.0, 40.0), 1.2), 128);
        assert_eq!(side_for(v2(100.0, 40.0), 1.3), 192);
        assert_eq!(side_for(v2(5.0, 5.0), 1.0), 32, "a speck still gets the smallest copy");
        assert_eq!(
            side_for(v2(1.0e9, 5.0), 4.0),
            MAX_SIDE,
            "a huge card is held to the biggest copy"
        );
    }

    #[test]
    fn a_size_that_is_not_a_number_gets_the_smallest_copy() {
        assert_eq!(side_for(v2(f32::NAN, 10.0), 1.0), SIDE_STEPS[0]);
        assert_eq!(side_for(v2(10.0, 10.0), f32::INFINITY), SIDE_STEPS[0]);
        assert_eq!(side_for(v2(-5.0, -5.0), 1.0), SIDE_STEPS[0]);
    }

    /// A PNG of one flat colour that no other test makes: the asset id of a file is its content hash, and the
    /// server's cache is shared by the tests of this process.
    fn unique_png(width: u32, height: u32, seed: u8) -> Vec<u8> {
        let mut image = RgbImage::from_pixel(width, height, Rgb([200, 30, 30]));
        image.put_pixel(0, 0, Rgb([seed, seed, seed]));
        let mut bytes = Vec::new();
        image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
        bytes
    }

    #[test]
    fn a_second_fetch_of_the_same_picture_comes_from_memory_and_makes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let png = unique_png(64, 48, 11);
        let imported = assets::import_bytes(folder.path(), &png, "png", "red.png").unwrap();
        let request = PictureRequest {
            key: PictureKey {
                asset: imported.id.clone(),
                kind: PictureKind::Still,
            },
            size: v2(64.0, 48.0),
        };
        let first = fetch(folder.path(), std::slice::from_ref(&request), 1.0);
        assert_eq!(
            (first.report.made, first.report.from_memory, first.report.shown),
            (1, 0, 1)
        );
        let again = fetch(folder.path(), std::slice::from_ref(&request), 1.0);
        assert_eq!((again.report.made, again.report.from_memory), (0, 1));
        let uri = again.pictures.get(&imported.id, PictureKind::Still).unwrap();
        assert!(
            uri.starts_with("data:image/jpeg;base64,"),
            "an opaque picture is a JPEG: {}",
            &uri[..30]
        );
    }

    #[test]
    fn a_missing_or_broken_file_is_a_failure_in_the_report_and_never_a_panic() {
        let folder = tempfile::tempdir().unwrap();
        let broken = assets::import_bytes(folder.path(), b"not a picture, just words", "png", "words.png");
        let requests: Vec<PictureRequest> = ["gone.png".to_owned(), "../outside.png".to_owned()]
            .into_iter()
            .chain(broken.ok().map(|asset| asset.id))
            .map(|asset| PictureRequest {
                key: PictureKey {
                    asset,
                    kind: PictureKind::Still,
                },
                size: v2(50.0, 50.0),
            })
            .collect();
        let fetched = fetch(folder.path(), &requests, 1.0);
        assert_eq!(fetched.pictures.len(), 0);
        assert_eq!(
            fetched.report.failed.len(),
            requests.len(),
            "{:?}",
            fetched.report.failed
        );
        assert!(
            fetched
                .report
                .failed
                .iter()
                .any(|failure| failure.reason.contains("not an asset id"))
        );
    }
}
