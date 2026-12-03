//! Paging `board_read`: no answer is longer than an agent's tool result can be.
//!
//! A board of 1 500 cards is about 3 MB as `board_read` answers it, and a host refuses or chokes on a result a
//! hundredth of that. So the answer is a page of the board: the items in id order (the order they were made in,
//! which doesn't change when someone brings a card forward), at most `limit` of them, and `has_more` with
//! `next_after` to ask for the next one. Without a `limit` the page is as long as fits in
//! [`AUTO_COMPACT_CHARS`](super::AUTO_COMPACT_CHARS): the whole board when it is small, a compact list when the full
//! cards don't fit, and a part of that list when even it doesn't.
//!
//! Each link comes with the page of its lower item id, so every link is on exactly one page. A page's items keep
//! the board's back-to-front draw order among themselves.

use super::{AUTO_COMPACT_CHARS, BoardReadArgs, BoardView, compact_item, compact_view, filter_view};
use crate::model::{Id, Link};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// What a page adds to the answer that was measured without it: `item_count`, `link_count`, `has_more` and
/// `next_after`, with the digits of their numbers.
const PAGE_KEYS_CHARS: usize = 100;

/// The most items one page may hold, whatever `limit` asks for.
// ponytail: 1 000 compact items are about 90 KB, which a host takes; 1 000 full cards can be megabytes, which the
// agent asked for by picking a `limit` and `compact: false`.
pub const MAX_PAGE_ITEMS: usize = 1_000;

/// What `board_read` answers for `view` and `args`: the board filtered by `ids`, `kinds` and `within`, and one
/// page of it (see the module docs), as JSON. Full cards unless `compact` says otherwise or they don't fit.
pub fn board_read_answer(mut view: BoardView, args: &BoardReadArgs) -> Result<Value, String> {
    let limit = match args.limit {
        Some(0) => return Err("`limit` must be at least 1".to_owned()),
        Some(limit) => Some(limit.min(MAX_PAGE_ITEMS)),
        None => None,
    };
    filter_view(&mut view, args);
    let item_count = view.items.len();
    let link_count = view.links.len();
    let is_first_page = args.after.is_none();
    let costs = Costs::measure(&mut view);
    let ids = ids_after(&view, args.after);

    // The page the agent asked for, then the form it takes, then (without a `limit`) what of it fits.
    let asked = &ids[..limit.map_or(ids.len(), |limit| limit.min(ids.len()))];
    let is_compact = match args.compact {
        Some(is_compact) => is_compact,
        None => costs.answer_len(asked, false, is_first_page) > AUTO_COMPACT_CHARS,
    };
    let kept = if limit.is_some() { asked } else { costs.fitting(asked, is_compact, is_first_page) };
    let has_more = kept.len() < ids.len();
    let next_after = if has_more { kept.last().copied() } else { None };
    let is_paged = has_more || args.after.is_some() || limit.is_some();

    if is_paged {
        keep_page(&mut view, kept, is_first_page);
    }
    let mut answer = if is_compact {
        let mut compact = compact_view(&view);
        compact.item_count = item_count;
        compact.link_count = link_count;
        compact.has_more = has_more;
        compact.next_after = next_after;
        serde_json::to_value(compact)
    } else {
        serde_json::to_value(&view)
    }
    .map_err(|error| error.to_string())?;
    if is_paged && !is_compact {
        let Some(object) = answer.as_object_mut() else { return Ok(answer) };
        object.insert("item_count".to_owned(), json!(item_count));
        object.insert("link_count".to_owned(), json!(link_count));
        if let Some(next_after) = next_after {
            object.insert("has_more".to_owned(), json!(true));
            object.insert("next_after".to_owned(), json!(next_after));
        }
    }
    Ok(answer)
}

/// The ids of the items after `after`, in id order.
fn ids_after(view: &BoardView, after: Option<Id>) -> Vec<Id> {
    let is_after = |id: Id| after.is_none_or(|after| id > after);
    let mut ids: Vec<Id> = view.items.iter().map(|item| item.id).filter(|id| is_after(*id)).collect();
    ids.sort_unstable();
    ids
}

/// Keeps the items `kept`, the links that come with them, and their walls. Compositions and the render queue
/// belong to the first page.
fn keep_page(view: &mut BoardView, kept: &[Id], is_first_page: bool) {
    let kept: HashSet<Id> = kept.iter().copied().collect();
    view.items.retain(|item| kept.contains(&item.id));
    view.links.retain(|link| anchor(link).map_or(is_first_page, |item| kept.contains(&item)));
    view.walls.retain(|wall| kept.contains(&wall.wall));
    if !is_first_page {
        view.compositions.clear();
        view.render_queue.clear();
    }
}

/// The item a link comes with: the lower id of its ends that are items. A link with no item end has none.
fn anchor(link: &Link) -> Option<Id> {
    match (link.from.item_id(), link.to.item_id()) {
        (Some(from), Some(to)) => Some(from.min(to)),
        (Some(item), None) | (None, Some(item)) => Some(item),
        (None, None) => None,
    }
}

/// What an answer costs in characters, worked out once so a page can be chosen without serializing it again.
struct Costs {
    /// What the answer has with no items: the board's settings, project, people and walls.
    full_base: usize,
    compact_base: usize,
    /// What only the first page adds in full form: compositions, the render queue and links with no item end.
    first_page_extra: usize,
    per_item: HashMap<Id, ItemCost>,
}

/// What one item adds, in each form.
struct ItemCost {
    /// The card and the links that come with it.
    full: usize,
    compact: usize,
}

impl Costs {
    fn measure(view: &mut BoardView) -> Costs {
        let items = std::mem::take(&mut view.items);
        let links = std::mem::take(&mut view.links);
        let compositions = std::mem::take(&mut view.compositions);
        let render_queue = std::mem::take(&mut view.render_queue);
        let full_base = json_len(&*view);
        let compact_base = json_len(&compact_view(view));
        let first_page_extra = json_len(&compositions) + json_len(&render_queue);

        let mut linked: HashMap<Id, usize> = HashMap::new();
        let mut unanchored = 0;
        for link in &links {
            let len = json_len(link) + 1;
            match anchor(link) {
                Some(item) => *linked.entry(item).or_default() += len,
                None => unanchored += len,
            }
        }
        let per_item = items
            .iter()
            .map(|item| {
                let full = json_len(item) + 1 + linked.get(&item.id).copied().unwrap_or(0);
                (item.id, ItemCost { full, compact: json_len(&compact_item(item)) + 1 })
            })
            .collect();

        view.items = items;
        view.links = links;
        view.compositions = compositions;
        view.render_queue = render_queue;
        Costs { full_base, compact_base, first_page_extra: first_page_extra + unanchored, per_item }
    }

    /// How long the answer is for `ids`, in characters.
    fn answer_len(&self, ids: &[Id], is_compact: bool, is_first_page: bool) -> usize {
        let base = if is_compact { self.compact_base } else { self.full_base + self.extra(is_first_page) };
        base + ids.iter().map(|id| self.cost_of(*id, is_compact)).sum::<usize>()
    }

    /// The longest start of `ids` whose answer fits in [`AUTO_COMPACT_CHARS`], at least one item so a page always
    /// moves on.
    fn fitting<'ids>(&self, ids: &'ids [Id], is_compact: bool, is_first_page: bool) -> &'ids [Id] {
        let mut used = PAGE_KEYS_CHARS;
        used += if is_compact { self.compact_base } else { self.full_base + self.extra(is_first_page) };
        let mut count = 0;
        for id in ids {
            used += self.cost_of(*id, is_compact);
            if used > AUTO_COMPACT_CHARS && count > 0 {
                break;
            }
            count += 1;
        }
        &ids[..count]
    }

    fn extra(&self, is_first_page: bool) -> usize {
        if is_first_page { self.first_page_extra } else { 0 }
    }

    fn cost_of(&self, id: Id, is_compact: bool) -> usize {
        self.per_item.get(&id).map_or(0, |cost| if is_compact { cost.compact } else { cost.full })
    }
}

/// How many characters `value` is as JSON, as the answer will hold it: made into a `Value` first, which writes an
/// `f32` with the digits of an `f64` (0.1 is 0.10000000149011612), so it is longer than the `f32` written directly.
fn json_len(value: &impl Serialize) -> usize {
    match serde_json::to_value(value) {
        Ok(value) => value.to_string().len(),
        // Nothing here fails to serialize; if it did, the value would not be in the answer either.
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests;
