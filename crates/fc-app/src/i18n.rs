//! The interface language (DR18, Settings › Language and region › Interface language).
//!
//! **How it works.** The app's own words are written in English in the code, and English is what shows by default.
//! A second language is a table (`i18n/es.tsv`) whose keys are those English words. [`tr`] looks a word up and gives
//! back its translation, or the word itself when the table has none, so a string nobody translated yet reads in
//! English instead of breaking. English costs one atomic read.
//!
//! **What is translated.** Interface text only: menu entries, button and field labels, tooltips, section titles,
//! messages. What people write (notes, board and file names, labels, people, template content) is stored as it came
//! and never goes through [`tr`]; neither do MCP tool names and results. The shared widgets (`widgets.rs`,
//! `settings/rows.rs`, `canvas/menu.rs`) call [`tr`] on the labels they are given, so a label that can be user text
//! (a board's name in a list) must be drawn with the widget's `_verbatim` form or through a function that doesn't
//! translate.
//!
//! **Words with a number or a name in them** are written as a template with `{}` where the value goes, and filled by
//! [`trf`]: `trf("{} cards", &[&count])`. The template is the table's key, so the translator can move the value
//! (`{1}` names the second value). One word per form of a plural: [`tr_count`].
//!
//! **Adding a language.** Add it to `fc_core::remote::Language`, give it a table next to `es.tsv` and a line in
//! [`table_of`]. Months and weekdays are in [`names`], numbers and currencies in [`numbers`].
//!
//! The saved language is mirrored in an atomic ([`set_saved_language`], called when preferences load or change), so
//! a frame costs no lock. Tests never read it: they choose a language for their own thread with
//! [`with_language`], so a test in Spanish can't change the words another test is clicking.

pub mod names;
pub mod numbers;

use fc_core::remote::Language;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// The Spanish table: one `English<TAB>Español` pair per line. Lines starting with `#` and blank lines are comments.
/// `\n` inside a cell is a line break.
const SPANISH_TABLE: &str = include_str!("i18n/es.tsv");

/// The saved language, as a number (`Language::ALL`'s index), for lock-free reads.
static SAVED_LANGUAGE: AtomicU8 = AtomicU8::new(0);

/// A translation table: English words to the other language's.
type Table = HashMap<&'static str, &'static str>;

/// Mirrors the saved preference (called by `prefs.rs` at startup and on every change).
pub fn set_saved_language(language: Language) {
    let index = Language::ALL.iter().position(|known| *known == language).unwrap_or(0);
    // `Language::ALL` has two entries: the index always fits.
    SAVED_LANGUAGE.store(u8::try_from(index).unwrap_or(0), Ordering::Relaxed);
}

/// The language saved in the preferences, whatever this thread shows.
pub fn saved_language() -> Language {
    let index = usize::from(SAVED_LANGUAGE.load(Ordering::Relaxed));
    Language::ALL.get(index).copied().unwrap_or_default()
}

/// The language the interface is drawn in now.
#[cfg(not(test))]
pub fn language() -> Language {
    saved_language()
}

/// In tests: English unless the test chose another language for its thread ([`with_language`]).
#[cfg(test)]
pub fn language() -> Language {
    FORCED_LANGUAGE.with(std::cell::Cell::get).unwrap_or_default()
}

#[cfg(test)]
thread_local! {
    static FORCED_LANGUAGE: std::cell::Cell<Option<Language>> = const { std::cell::Cell::new(None) };
}

/// Runs `body` with the interface in `language` on this thread only, then puts the thread's language back.
#[cfg(test)]
pub fn with_language<R>(language: Language, body: impl FnOnce() -> R) -> R {
    struct Restore(Option<Language>);
    impl Drop for Restore {
        fn drop(&mut self) {
            FORCED_LANGUAGE.with(|forced| forced.set(self.0));
        }
    }
    let _restore = Restore(FORCED_LANGUAGE.with(|forced| forced.replace(Some(language))));
    body()
}

/// The words of `language`'s table; `None` for English, which is the keys themselves.
fn table_of(language: Language) -> Option<&'static Table> {
    match language {
        Language::English => None,
        Language::Spanish => {
            static SPANISH: OnceLock<Table> = OnceLock::new();
            Some(SPANISH.get_or_init(|| parse_table(SPANISH_TABLE)))
        }
    }
}

/// Whether the Spanish table has a word for `text` that differs from it: shown in English in Spanish, it is a label
/// that skipped [`tr`].
#[cfg(test)]
pub fn is_untranslated_key(text: &str) -> bool {
    table_of(Language::Spanish).and_then(|table| table.get(text)).is_some_and(|translated| *translated != text)
}

/// Whether `text` is one of the Spanish table's words, so a painted text that is one is already translated.
#[cfg(test)]
pub fn is_spanish_word(text: &str) -> bool {
    static WORDS: OnceLock<std::collections::HashSet<&'static str>> = OnceLock::new();
    let words = WORDS.get_or_init(|| {
        table_of(Language::Spanish).map(|table| table.values().copied().collect()).unwrap_or_default()
    });
    words.contains(text)
}

/// Reads a table: `English<TAB>translation` lines. A line without a tab, or with an empty side, is skipped (a test
/// of the table names such a line, so a typo never silently drops a word).
fn parse_table(source: &'static str) -> Table {
    let mut table = HashMap::new();
    for line in source.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((english, translated)) = line.split_once('\t') else { continue };
        if english.is_empty() || translated.is_empty() {
            continue;
        }
        table.insert(unescaped(english), unescaped(translated));
    }
    table
}

/// `\n` in a table cell as a line break. A cell without a backslash is used as it is, with no copy.
fn unescaped(cell: &'static str) -> &'static str {
    if !cell.contains('\\') {
        return cell;
    }
    // ponytail: leaked once per cell with an escape (a handful, read once per run), so the table can hold plain
    // `&'static str` values.
    Box::leak(cell.replace("\\n", "\n").into_boxed_str())
}

/// The interface text `text` in the interface language: its translation, or `text` when the language is English or
/// the table has no word for it.
pub fn tr(text: &str) -> &str {
    translate(language(), text)
}

/// [`tr`] for a given language.
fn translate(language: Language, text: &str) -> &str {
    let Some(table) = table_of(language) else { return text };
    table.get(text).copied().unwrap_or(text)
}

/// A template translated, with its `{}` and `{0}`, `{1}` … filled in from `values`. `{{` and `}}` are braces. A
/// placeholder with no value is left as written, so a mistake shows instead of dropping text.
pub fn trf(template: &str, values: &[&dyn Display]) -> String {
    fill(tr(template), values)
}

/// `"1 card"` or `"1,234 cards"` for `count`: the matching template, translated, with the count in it, grouped by
/// thousands in the user's number format. `one` is used for a count of exactly one.
pub fn tr_count(count: usize, one: &str, other: &str) -> String {
    let template = if count == 1 { one } else { other };
    trf(template, &[&numbers::count_label(count)])
}

/// Fills `template`'s placeholders. `{}` takes the next value, `{n}` the value at index `n`.
fn fill(template: &str, values: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let mut next_value = 0;
    let mut chars = template.char_indices().peekable();
    while let Some((start, character)) = chars.next() {
        match character {
            '{' if matches!(chars.peek(), Some((_, '{'))) => {
                chars.next();
                out.push('{');
            }
            '}' if matches!(chars.peek(), Some((_, '}'))) => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let Some(close) = template[start..].find('}') else {
                    out.push_str(&template[start..]);
                    break;
                };
                let name = &template[start + 1..start + close];
                let index = if name.is_empty() {
                    let index = next_value;
                    next_value += 1;
                    Some(index)
                } else {
                    name.parse::<usize>().ok()
                };
                match index.and_then(|index| values.get(index)) {
                    Some(value) => out.push_str(&value.to_string()),
                    None => out.push_str(&template[start..=start + close]),
                }
                // Skip the characters of the placeholder (all ASCII or the name's own characters).
                while chars.peek().is_some_and(|(at, _)| *at <= start + close) {
                    chars.next();
                }
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spanish(text: &str) -> &str {
        translate(Language::Spanish, text)
    }

    #[test]
    fn english_is_the_keys_themselves() {
        assert_eq!(tr("Delete"), "Delete");
        assert_eq!(translate(Language::English, "Delete"), "Delete");
    }

    #[test]
    fn a_word_without_a_translation_reads_in_english_and_user_text_is_never_touched() {
        assert_eq!(spanish("A word no table has 12345"), "A word no table has 12345");
        assert_eq!(spanish(""), "");
        // Names people wrote are not words of the table unless they happen to be exactly one; the widgets that
        // draw user text don't ask.
        assert_eq!(spanish("Fog on the moor"), "Fog on the moor");
    }

    #[test]
    fn a_test_can_show_spanish_on_its_own_thread_without_changing_what_others_see() {
        assert_eq!(language(), Language::English);
        with_language(Language::Spanish, || {
            assert_eq!(language(), Language::Spanish);
            assert_eq!(tr("Delete"), "Eliminar");
            with_language(Language::English, || assert_eq!(tr("Delete"), "Delete"));
            assert_eq!(language(), Language::Spanish, "the inner block gave Spanish back");
        });
        assert_eq!(language(), Language::English);
        let other_thread = std::thread::spawn(|| with_language(Language::Spanish, || tr("Delete").to_owned()));
        assert_eq!(other_thread.join().unwrap(), "Eliminar");
        assert_eq!(tr("Delete"), "Delete", "another thread's Spanish stays on that thread");
    }

    #[test]
    fn the_saved_language_is_mirrored_and_read_back_whatever_this_thread_shows() {
        set_saved_language(Language::Spanish);
        assert_eq!(saved_language(), Language::Spanish);
        assert_eq!(language(), Language::English, "tests draw in English unless they ask");
        set_saved_language(Language::English);
        assert_eq!(saved_language(), Language::English);
    }

    #[test]
    fn placeholders_take_the_next_value_or_the_one_they_name() {
        assert_eq!(fill("{} of {}", &[&3, &10]), "3 of 10");
        assert_eq!(fill("{1} before {0}", &[&"a", &"b"]), "b before a");
        assert_eq!(fill("{{literal}} {}", &[&7]), "{literal} 7");
        assert_eq!(fill("no values", &[]), "no values");
        assert_eq!(fill("{} and {}", &[&1]), "1 and {}", "a missing value stays visible");
        assert_eq!(fill("{9}", &[&1]), "{9}");
        assert_eq!(fill("open { never closed", &[&1]), "open { never closed");
        assert_eq!(fill("é{}é", &[&"ñ"]), "éñé", "text around a placeholder may be any character");
    }

    #[test]
    fn a_template_is_translated_before_it_is_filled() {
        with_language(Language::Spanish, || {
            assert_eq!(tr_count(1, "{} card", "{} cards"), "1 tarjeta");
            assert_eq!(tr_count(0, "{} card", "{} cards"), "0 tarjetas");
            assert_eq!(tr_count(12, "{} card", "{} cards"), "12 tarjetas");
        });
        assert_eq!(tr_count(2, "{} card", "{} cards"), "2 cards");
    }

    #[test]
    fn a_count_is_grouped_in_the_users_number_format() {
        use fc_core::remote::NumberFormat;
        assert_eq!(tr_count(1234, "{} card", "{} cards"), "1,234 cards");
        numbers::with_format(NumberFormat::CommaDecimal, || {
            assert_eq!(tr_count(1234, "{} card", "{} cards"), "1.234 cards");
            assert_eq!(tr_count(1, "{} card", "{} cards"), "1 card");
        });
    }

    /// The placeholders of a template, in order: `{}` for a plain one, `{n}` for a numbered one.
    fn placeholders(template: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = template.replace("{{", "").replace("}}", "");
        while let Some(start) = rest.find('{') {
            let Some(end) = rest[start..].find('}') else { break };
            found.push(rest[start..=start + end].to_owned());
            rest = rest[start + end + 1..].to_owned();
        }
        found
    }

    #[test]
    fn every_line_of_the_spanish_table_is_a_pair_with_both_sides_and_no_word_twice() {
        let mut seen = std::collections::HashSet::new();
        for (number, line) in SPANISH_TABLE.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = format!("es.tsv line {}: {line:?}", number + 1);
            let (english, translated) = line.split_once('\t').unwrap_or_else(|| panic!("no tab in {at}"));
            assert!(!english.is_empty() && !translated.is_empty(), "an empty side in {at}");
            assert!(!translated.contains('\t'), "a second tab in {at}");
            assert_eq!(english.trim(), english, "the English side has spaces around it in {at}");
            assert_eq!(translated.trim(), translated, "the Spanish side has spaces around it in {at}");
            assert!(seen.insert(english), "{english:?} is translated twice ({at})");
        }
        assert!(seen.len() > 300, "the table has {} words", seen.len());
    }

    #[test]
    fn a_translation_keeps_its_placeholders_so_a_value_never_goes_missing() {
        for line in SPANISH_TABLE.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let Some((english, translated)) = line.split_once('\t') else { continue };
            let mut wanted = placeholders(english);
            let mut found = placeholders(translated);
            wanted.sort();
            found.sort();
            assert_eq!(wanted, found, "{english:?} -> {translated:?}");
        }
    }

    #[test]
    fn the_table_is_read_into_the_words_the_widgets_ask_for() {
        let table = table_of(Language::Spanish).expect("Spanish has a table");
        assert_eq!(table.get("Settings").copied(), Some("Ajustes"));
        assert!(table_of(Language::English).is_none());
    }

    #[test]
    fn a_table_line_with_an_escape_becomes_a_line_break() {
        let table = parse_table("# a comment\n\nOne\\nTwo\tUno\\nDos\nNo tab here\nEmpty side\t\n\tNo key\n");
        assert_eq!(table.get("One\nTwo").copied(), Some("Uno\nDos"));
        assert_eq!(table.len(), 1, "comments, blank lines and broken lines are skipped: {table:?}");
    }
}
