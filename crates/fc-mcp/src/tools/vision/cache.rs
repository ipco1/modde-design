//! The small pictures kept between calls, bounded by bytes: the copies used longest ago go first. The key is a
//! file's content hash (its asset id), what the picture is of and a size step, so one cache serves every project.

use fc_core::assets::AssetId;
use fc_core::export::board_picture::PictureKind;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Memory the kept copies may take (bytes, as `data:` URIs). A hundred photos at 512 px are about 20 MB; this holds
/// several boards of them.
const MAX_CACHE_BYTES: usize = 96 * 1024 * 1024;

// ------------------------------------------------------------------------------------------------- memory

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CacheKey {
    pub(super) asset: AssetId,
    pub(super) kind: PictureKind,
    pub(super) side: u32,
}

struct Entry {
    uri: Arc<str>,
    /// When it was last used, in the cache's own count, so the oldest use goes first.
    used: u64,
}

/// The copies kept between calls, bounded by bytes.
#[derive(Default)]
pub(super) struct Cache {
    entries: HashMap<CacheKey, Entry>,
    bytes: usize,
    clock: u64,
}

impl Cache {
    pub(super) fn get(&mut self, key: &CacheKey) -> Option<Arc<str>> {
        self.clock += 1;
        let entry = self.entries.get_mut(key)?;
        entry.used = self.clock;
        Some(Arc::clone(&entry.uri))
    }

    pub(super) fn put(&mut self, key: CacheKey, uri: Arc<str>) {
        self.clock += 1;
        self.bytes += uri.len();
        if let Some(old) = self.entries.insert(key, Entry { uri, used: self.clock }) {
            self.bytes -= old.uri.len();
        }
        self.evict_to(MAX_CACHE_BYTES);
    }

    /// Drops the copies used longest ago until the rest fit in `limit` bytes.
    fn evict_to(&mut self, limit: usize) {
        while self.bytes > limit {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone())
            else {
                return;
            };
            if let Some(gone) = self.entries.remove(&oldest) {
                self.bytes -= gone.uri.len();
            }
        }
    }
}

/// The server's one cache. The key is the file's content hash, so one cache serves every project.
pub(super) fn lock_cache() -> std::sync::MutexGuard<'static, Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(asset: &str, side: u32) -> CacheKey {
        CacheKey { asset: asset.to_owned(), kind: PictureKind::Still, side }
    }

    #[test]
    fn the_cache_drops_the_copy_used_longest_ago_when_it_is_over_its_budget() {
        let mut cache = Cache::default();
        let uri = |text: &str| -> Arc<str> { Arc::from(text) };
        cache.put(key("a", 64), uri("aaaa"));
        cache.put(key("b", 64), uri("bbbb"));
        cache.put(key("c", 64), uri("cccc"));
        assert!(cache.get(&key("a", 64)).is_some(), "using `a` makes `b` the oldest");
        cache.evict_to(8);
        assert!(cache.get(&key("b", 64)).is_none());
        assert!(cache.get(&key("a", 64)).is_some());
        assert_eq!(cache.bytes, 8);
        cache.put(key("a", 64), uri("zz"));
        assert_eq!(cache.bytes, 6, "replacing a copy counts its new size, not both");
    }
}
