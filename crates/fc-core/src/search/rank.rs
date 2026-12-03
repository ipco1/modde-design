//! Runs a search over the index: filters, matches every word, scores, sorts and cuts snippets (DR12.1.1–DR12.1.3).
//!
//! Every word of the query must match somewhere in a board's name or an item's fields, as a folded substring
//! (`fold.rs`). A match scores its field's weight, twice that at the start of a word. Snippets are cut only for
//! the results returned, so a query that matches thousands of cards still does little more than one scan.

use super::args::{PersonFilter, SearchArgs, SearchSort};
use super::extract::FieldKind;
use super::fold::{fold, original_range, starts_word};
use super::index::{BoardEntry, IndexedField, ItemEntry, SearchIndex};
use super::{Highlight, LastSeen, SearchHit, SearchResults, link};
use crate::author::Stamp;
use crate::model::Id;
use crate::view_state::RecentTarget;
use std::cmp::Ordering;

/// Words of a query that count; the rest are ignored.
const MAX_TERMS: usize = 8;
/// Occurrences of a word looked at in one field to find one at the start of a word.
const MAX_OCCURRENCES_CHECKED: usize = 8;
/// Characters a snippet shows before the first match.
const SNIPPET_LEAD_CHARS: usize = 40;
/// Characters of a snippet, at most (without the "…" marks).
const SNIPPET_MAX_CHARS: usize = 140;
/// Marked matches in one snippet, at most.
const MAX_HIGHLIGHTS: usize = 16;
/// Score of a match at the start of a word, against one inside a word.
const WORD_START_FACTOR: f32 = 2.0;

/// One result before its snippet is cut.
struct Candidate<'a> {
    board: &'a BoardEntry,
    item: Option<&'a ItemEntry>,
    /// The field the snippet comes from; `None` for a board name.
    field: Option<&'a IndexedField>,
    /// Where the first word matched in the folded field (or name).
    match_at: Option<usize>,
    score: f32,
    changed_at_ms: Option<u64>,
    seen_at_ms: Option<u64>,
}

/// The results of `args` over `index`. `seen` gives what the user opened and when (sort by last seen, recents).
pub fn run(index: &SearchIndex, args: &SearchArgs, seen: &LastSeen) -> SearchResults {
    let terms = terms(&args.query);
    let limit = args.result_limit();
    if terms.is_empty() && !args.has_filters() {
        return recents(index, seen, limit, args);
    }
    let kinds: Vec<String> = args.kinds.iter().map(|kind| fold(kind.trim())).collect();
    let mut candidates = Vec::new();
    for board in index.boards().iter().filter(|board| is_in_scope(board, args)) {
        if let Some(candidate) = board_candidate(board, args, &kinds, &terms, seen) {
            candidates.push(candidate);
        }
        for item in &board.items {
            if let Some(candidate) = item_candidate(board, item, args, &kinds, &terms, seen) {
                candidates.push(candidate);
            }
        }
    }
    let total = candidates.len();
    sort(&mut candidates, args.sort);
    candidates.truncate(limit);
    let hits = candidates.iter().map(|candidate| hit(candidate, &terms)).collect();
    SearchResults { hits, total, is_recent: false, link: link::to_link(args) }
}

/// The folded words of a query, each once, at most [`MAX_TERMS`]. The app marks the same words inside a card.
pub fn terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for word in fold(query).split_whitespace() {
        if terms.len() < MAX_TERMS && !terms.iter().any(|kept| kept == word) {
            terms.push(word.to_owned());
        }
    }
    terms
}

fn is_in_scope(board: &BoardEntry, args: &SearchArgs) -> bool {
    let is_in_project = args.project.is_none_or(|project| board.project == project);
    let is_the_board = args.board.is_none_or(|wanted| board.board == wanted);
    is_in_project && is_the_board
}

fn board_candidate<'a>(
    board: &'a BoardEntry,
    args: &SearchArgs,
    kinds: &[String],
    terms: &[String],
    seen: &LastSeen,
) -> Option<Candidate<'a>> {
    // A board is found by its name, so a list by filters only holds items. The documents board is never a result.
    if board.is_documents || terms.is_empty() || args.has_item_only_filters() || !is_kind_wanted(kinds, board.kind) {
        return None;
    }
    let stamps = Stamps { created: board.created.as_ref(), changed: board.changed.as_ref() };
    if !passes_person_and_date(args, stamps) {
        return None;
    }
    let mut score = 0.0;
    let mut match_at = None;
    for term in terms {
        let (term_score, at) = best_in(&board.folded_name, term, FieldKind::Name)?;
        score += term_score;
        match_at = match_at.or(Some(at));
    }
    Some(Candidate {
        board,
        item: None,
        field: None,
        match_at,
        score,
        changed_at_ms: stamps.changed_at_ms(),
        seen_at_ms: seen.boards.get(&board.board).copied(),
    })
}

fn item_candidate<'a>(
    board: &'a BoardEntry,
    item: &'a ItemEntry,
    args: &SearchArgs,
    kinds: &[String],
    terms: &[String],
    seen: &LastSeen,
) -> Option<Candidate<'a>> {
    if !is_kind_wanted(kinds, item.kind) || !passes_item_filters(item, args) {
        return None;
    }
    let stamps = Stamps { created: item.created.as_ref(), changed: item.edited.as_ref() };
    if !passes_person_and_date(args, stamps) {
        return None;
    }
    let mut score = 0.0;
    let mut first: Option<(&IndexedField, usize)> = None;
    for term in terms {
        let (term_score, field, at) = best_field(item, term)?;
        score += term_score;
        first = first.or(Some((field, at)));
    }
    let (field, match_at) = match first {
        Some((field, at)) => (Some(field), Some(at)),
        None => (item.fields.first(), None),
    };
    let seen_at_ms = seen.documents.get(&(board.board, item.item)).or(seen.boards.get(&board.board)).copied();
    Some(Candidate {
        board,
        item: Some(item),
        field,
        match_at,
        score,
        changed_at_ms: stamps.changed_at_ms(),
        seen_at_ms,
    })
}

fn is_kind_wanted(kinds: &[String], kind: &str) -> bool {
    kinds.is_empty() || kinds.iter().any(|wanted| *wanted == fold(kind))
}

fn passes_item_filters(item: &ItemEntry, args: &SearchArgs) -> bool {
    let has_label = args.labels.is_empty() || args.labels.iter().any(|label| item.labels.contains(label));
    let is_assigned = match &args.person {
        Some(PersonFilter::AssignedTo { person }) => item.assignees.contains(person),
        Some(PersonFilter::ChangedBy { .. }) | None => true,
    };
    let is_described = args.is_described.is_none_or(|wanted| item.is_described == wanted);
    has_label && is_assigned && is_described
}

/// Who made something and who changed it last.
#[derive(Clone, Copy)]
struct Stamps<'a> {
    created: Option<&'a Stamp>,
    changed: Option<&'a Stamp>,
}

impl Stamps<'_> {
    fn changed_at_ms(self) -> Option<u64> {
        self.changed.or(self.created).map(|stamp| stamp.at_ms)
    }
}

fn passes_person_and_date(args: &SearchArgs, stamps: Stamps) -> bool {
    if let Some(PersonFilter::ChangedBy { author }) = &args.person {
        let is_by = |stamp: Option<&Stamp>| stamp.is_some_and(|stamp| stamp.by == *author);
        if !is_by(stamps.created) && !is_by(stamps.changed) {
            return false;
        }
    }
    let has_no_dates = args.changed_after_ms.is_none() && args.changed_before_ms.is_none();
    if has_no_dates {
        return true;
    }
    let Some(changed_at) = stamps.changed_at_ms() else { return false };
    let is_after = args.changed_after_ms.is_none_or(|after| changed_at >= after);
    let is_before = args.changed_before_ms.is_none_or(|before| changed_at < before);
    is_after && is_before
}

/// The best match of `term` over the item's fields: its score, the field and where it starts.
fn best_field<'a>(item: &'a ItemEntry, term: &str) -> Option<(f32, &'a IndexedField, usize)> {
    let mut best: Option<(f32, &IndexedField, usize)> = None;
    for field in &item.fields {
        let Some((score, at)) = best_in(&field.folded, term, field.kind) else { continue };
        if best.is_none_or(|(best_score, _, _)| score > best_score) {
            best = Some((score, field, at));
        }
    }
    best
}

/// The best match of `term` in one folded text: its score and where it starts. A match at the start of a word wins.
fn best_in(folded: &str, term: &str, kind: FieldKind) -> Option<(f32, usize)> {
    let mut first = None;
    for (at, _) in folded.match_indices(term).take(MAX_OCCURRENCES_CHECKED) {
        if starts_word(folded, at) {
            return Some((weight(kind) * WORD_START_FACTOR, at));
        }
        first = first.or(Some(at));
    }
    first.map(|at| (weight(kind), at))
}

/// How much a match in a field counts: names and titles most, web addresses least.
fn weight(kind: FieldKind) -> f32 {
    match kind {
        FieldKind::Name | FieldKind::Title => 3.0,
        FieldKind::Label | FieldKind::Tag => 2.5,
        FieldKind::Text | FieldKind::Task | FieldKind::Ticket | FieldKind::Caption | FieldKind::Description => 2.0,
        FieldKind::Cell | FieldKind::Column | FieldKind::Comment => 1.5,
        FieldKind::Notes => 1.0,
        FieldKind::Link => 0.5,
    }
}

fn sort(candidates: &mut [Candidate], order: SearchSort) {
    let by_score = |a: &Candidate, b: &Candidate| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal);
    let newest_first = |a: Option<u64>, b: Option<u64>| b.cmp(&a);
    candidates.sort_by(|a, b| {
        let primary = match order {
            SearchSort::Relevance => by_score(a, b).then(newest_first(a.changed_at_ms, b.changed_at_ms)),
            SearchSort::LastSeen => newest_first(a.seen_at_ms, b.seen_at_ms).then(by_score(a, b)),
            SearchSort::LastChanged => newest_first(a.changed_at_ms, b.changed_at_ms).then(by_score(a, b)),
        };
        primary.then(a.board.board.cmp(&b.board.board)).then(item_id(a).cmp(&item_id(b)))
    });
}

fn item_id(candidate: &Candidate) -> Option<Id> {
    candidate.item.map(|item| item.item)
}

/// The item's description text for search, if it has one.
fn description_of(item: Option<&ItemEntry>) -> Option<&str> {
    let fields = &item?.fields;
    fields.iter().find(|field| field.kind == FieldKind::Description).map(|field| field.text.as_str())
}

fn hit(candidate: &Candidate, terms: &[String]) -> SearchHit {
    let text = match candidate.field {
        // A bare tag says little; the description around it says what the image shows.
        Some(field) if field.kind == FieldKind::Tag => description_of(candidate.item).unwrap_or(&field.text),
        Some(field) => field.text.as_str(),
        None => candidate.board.name.as_str(),
    };
    let match_at = match candidate.field {
        Some(field) if field.kind == FieldKind::Tag && description_of(candidate.item).is_some() => None,
        _ => candidate.match_at,
    };
    let (snippet, highlights) = snippet(text, match_at, terms);
    let board = candidate.board.board;
    let item = candidate.item.map(|entry| entry.item);
    SearchHit {
        board,
        item,
        kind: candidate.item.map_or(candidate.board.kind, |entry| entry.kind).to_owned(),
        path: candidate.board.path.clone(),
        field: Some(candidate.field.map_or(FieldKind::Name, |field| field.kind)),
        snippet,
        highlights,
        score: candidate.score,
        changed_at_ms: candidate.changed_at_ms,
        seen_at_ms: candidate.seen_at_ms,
        link: link::target_link(board, item),
    }
}

/// A short piece of `text` around the folded match at `match_at`, on one line, with every query word marked.
fn snippet(text: &str, match_at: Option<usize>, terms: &[String]) -> (String, Vec<Highlight>) {
    let match_start = match match_at {
        Some(at) => original_range(text, at..at + 1).start,
        None => 0,
    };
    let window_start = back_chars(text, match_start, SNIPPET_LEAD_CHARS);
    let window_end = forward_chars(text, window_start, SNIPPET_MAX_CHARS);
    let window = &text[window_start..window_end];
    let prefix = if window_start > 0 { "…" } else { "" };
    let suffix = if window_end < text.len() { "…" } else { "" };
    let one_line: String = window.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    let highlights = highlights_in(&one_line, terms, prefix.len());
    (format!("{prefix}{one_line}{suffix}"), highlights)
}

/// The byte offset `count` characters before `at` (or 0).
fn back_chars(text: &str, at: usize, count: usize) -> usize {
    text[..at].char_indices().rev().take(count).last().map_or(at, |(index, _)| index)
}

/// The byte offset `count` characters after `from` (or the end).
fn forward_chars(text: &str, from: usize, count: usize) -> usize {
    text[from..].char_indices().nth(count).map_or(text.len(), |(index, _)| from + index)
}

/// Byte ranges of every query word in `window`, shifted by `offset`, sorted and merged.
fn highlights_in(window: &str, terms: &[String], offset: usize) -> Vec<Highlight> {
    let folded = fold(window);
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for term in terms {
        for (at, _) in folded.match_indices(term.as_str()).take(MAX_HIGHLIGHTS) {
            let range = original_range(window, at..at + term.len());
            ranges.push((range.start + offset, range.end + offset));
        }
    }
    ranges.sort_unstable();
    let mut merged: Vec<Highlight> = Vec::new();
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.end => last.end = last.end.max(end),
            _ => merged.push(Highlight { start, end }),
        }
    }
    merged.truncate(MAX_HIGHLIGHTS);
    merged
}

/// What the user opened lately (DR12.1.6), newest first, as results.
fn recents(index: &SearchIndex, seen: &LastSeen, limit: usize, args: &SearchArgs) -> SearchResults {
    let mut hits = Vec::new();
    for recent in &seen.recent {
        let Some(board) = index.board(recent.target.board()) else { continue };
        let hit = match recent.target {
            RecentTarget::Board { .. } => recent_board(board, recent.at_ms),
            RecentTarget::Document { item, .. } => match recent_document(board, item, recent.at_ms) {
                Some(hit) => hit,
                None => continue,
            },
        };
        hits.push(hit);
    }
    let total = hits.len();
    hits.truncate(limit);
    SearchResults { hits, total, is_recent: true, link: link::to_link(args) }
}

fn recent_board(board: &BoardEntry, at_ms: u64) -> SearchHit {
    SearchHit {
        board: board.board,
        item: None,
        kind: board.kind.to_owned(),
        path: board.path.clone(),
        field: None,
        snippet: board.name.clone(),
        highlights: Vec::new(),
        score: 0.0,
        changed_at_ms: board.changed.as_ref().map(|stamp| stamp.at_ms),
        seen_at_ms: Some(at_ms),
        link: link::target_link(board.board, None),
    }
}

fn recent_document(board: &BoardEntry, item: Id, at_ms: u64) -> Option<SearchHit> {
    let entry = board.items.iter().find(|entry| entry.item == item)?;
    let title = entry.fields.iter().find(|field| field.kind == FieldKind::Title);
    Some(SearchHit {
        board: board.board,
        item: Some(item),
        kind: entry.kind.to_owned(),
        path: board.path.clone(),
        field: None,
        snippet: title.map_or_else(|| "Untitled page".to_owned(), |field| field.text.clone()),
        highlights: Vec::new(),
        score: 0.0,
        changed_at_ms: entry.edited.as_ref().or(entry.created.as_ref()).map(|stamp| stamp.at_ms),
        seen_at_ms: Some(at_ms),
        link: link::target_link(board.board, Some(item)),
    })
}
