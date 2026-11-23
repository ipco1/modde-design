//! Text folding for search: lower case and no accents, so "cafe" finds "Café" and "investigacion" finds
//! "Investigación".
//!
//! The index keeps every text twice, as written and folded. A match is found in the folded text, and
//! [`original_range`] maps it back to the text as written, for the highlighted snippet.

use std::ops::Range;

/// The folded form of `text`: lower case, with the common Latin accents removed.
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for character in text.chars() {
        push_folded(character, &mut folded);
    }
    folded
}

/// The byte range of `text` whose folded form is `folded_range` of `fold(text)`. A range that starts or ends inside
/// the folded form of one character grows to cover the whole character.
pub fn original_range(text: &str, folded_range: Range<usize>) -> Range<usize> {
    let mut folded_at = 0;
    let mut start = text.len();
    let mut end = text.len();
    let mut buffer = String::new();
    for (index, character) in text.char_indices() {
        buffer.clear();
        push_folded(character, &mut buffer);
        let folded_end = folded_at + buffer.len();
        if start == text.len() && folded_end > folded_range.start {
            start = index;
        }
        if folded_end >= folded_range.end && start != text.len() {
            end = index + character.len_utf8();
            break;
        }
        folded_at = folded_end;
    }
    start.min(end)..end
}

/// Whether the folded match at `at` starts a word (nothing or a non-alphanumeric character before it).
pub fn starts_word(folded: &str, at: usize) -> bool {
    folded[..at].chars().next_back().is_none_or(|before| !before.is_alphanumeric())
}

fn push_folded(character: char, out: &mut String) {
    for lower in character.to_lowercase() {
        out.push(without_accent(lower));
    }
}

/// The base letter of a lower-case Latin letter with an accent (á → a, ñ → n, ç → c); other characters as they are.
fn without_accent(character: char) -> char {
    match character {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_ignores_case_and_accents() {
        assert_eq!(fold("Café INVESTIGACIÓN Ñandú"), "cafe investigacion nandu");
        assert_eq!(fold("plain"), "plain");
    }

    #[test]
    fn a_folded_match_maps_back_to_the_text_as_written() {
        let text = "Él vio la Investigación";
        let folded = fold(text);
        let start = folded.find("investigacion").unwrap();
        let range = original_range(text, start..start + "investigacion".len());
        assert_eq!(&text[range], "Investigación");
        let range = original_range(text, 0..2);
        assert_eq!(&text[range], "Él");
    }

    #[test]
    fn a_word_starts_after_a_space_or_punctuation() {
        assert!(starts_word("dark forest", 5));
        assert!(starts_word("(forest", 1));
        assert!(!starts_word("deforest", 2));
        assert!(starts_word("forest", 0));
    }
}
