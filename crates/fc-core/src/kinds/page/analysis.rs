//! Writing analysis of a page (DR5.3.6): words, sentences, paragraphs, reading time, a readability
//! score and a warning for each sentence that is hard to read.
//!
//! Only prose is read (see `page::text_lines`): code blocks, dividers and table rules are skipped.
//! Every text line ends a sentence, so a heading or a list item without a full stop is one sentence.
//! Inside a line, a sentence ends at `.`, `!`, `?` or `…` followed by a space or the end.
//!
//! The readability score is the Flesch reading ease (0 = very hard, 100 = very easy), with syllables
//! counted as groups of vowels.
// ponytail: Flesch is an English formula and the syllable count is a vowel-group guess (good for
// English, close for Spanish). Pick the formula by the page's language (Fernández-Huerta for
// Spanish) when pages have one.

use super::text_lines;
use crate::richtext::lines::LineKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Reading speed for the reading time: a common figure for adult silent reading of prose.
pub const WORDS_PER_MINUTE: usize = 230;
/// A sentence with more words than this is hard to read (plain-language guides put the comfortable
/// average at 15–20 words).
pub const HARD_SENTENCE_WORDS: usize = 25;
/// A sentence with more words than this is very hard to read.
pub const VERY_HARD_SENTENCE_WORDS: usize = 40;
/// Warnings quote at most this many characters of their sentence.
const QUOTE_MAX_CHARS: usize = 80;

/// What the analysis panel shows, also returned by `page_read`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WritingAnalysis {
    pub words: usize,
    pub sentences: usize,
    /// Text blocks separated by blank lines, headings or list boundaries count apart.
    pub paragraphs: usize,
    /// Letters, digits and punctuation a reader sees, without spaces.
    pub characters: usize,
    /// Minutes to read at [`WORDS_PER_MINUTE`], rounded up (0 for an empty page).
    pub reading_minutes: usize,
    /// Words per sentence, on average.
    pub average_sentence_words: f32,
    /// `None` for a page without words.
    pub readability: Option<Readability>,
    /// Sentences that are hard to read, top to bottom.
    pub warnings: Vec<SentenceWarning>,
}

/// Flesch reading ease and its band.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Readability {
    /// 0 (very hard) to 100 (very easy).
    pub score: f32,
    pub band: ReadabilityBand,
}

/// The usual bands of the Flesch reading ease score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadabilityBand {
    /// 90 and up.
    VeryEasy,
    /// 80 to 90.
    Easy,
    /// 70 to 80.
    FairlyEasy,
    /// 60 to 70.
    Standard,
    /// 50 to 60.
    FairlyDifficult,
    /// 30 to 50.
    Difficult,
    /// Below 30.
    VeryDifficult,
}

impl ReadabilityBand {
    fn of(score: f32) -> Self {
        match score {
            score if score >= 90.0 => ReadabilityBand::VeryEasy,
            score if score >= 80.0 => ReadabilityBand::Easy,
            score if score >= 70.0 => ReadabilityBand::FairlyEasy,
            score if score >= 60.0 => ReadabilityBand::Standard,
            score if score >= 50.0 => ReadabilityBand::FairlyDifficult,
            score if score >= 30.0 => ReadabilityBand::Difficult,
            _ => ReadabilityBand::VeryDifficult,
        }
    }

    /// Words for the panel.
    pub fn label(self) -> &'static str {
        match self {
            ReadabilityBand::VeryEasy => "Very easy",
            ReadabilityBand::Easy => "Easy",
            ReadabilityBand::FairlyEasy => "Fairly easy",
            ReadabilityBand::Standard => "Plain",
            ReadabilityBand::FairlyDifficult => "Fairly hard",
            ReadabilityBand::Difficult => "Hard",
            ReadabilityBand::VeryDifficult => "Very hard",
        }
    }
}

/// A sentence that is hard to read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SentenceWarning {
    /// Source line of the sentence in the page's content, counted from 0.
    pub line: usize,
    /// Byte offset in the content where that line starts.
    pub start_byte: usize,
    pub words: usize,
    pub level: WarningLevel,
    /// The start of the sentence, cut with "…".
    pub quote: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarningLevel {
    /// More than [`HARD_SENTENCE_WORDS`] words.
    Hard,
    /// More than [`VERY_HARD_SENTENCE_WORDS`] words.
    VeryHard,
}

/// The analysis of a page's Markdown content.
pub fn analyze(content: &str) -> WritingAnalysis {
    let mut analysis = WritingAnalysis::default();
    let mut syllables = 0;
    let mut previous_line: Option<(usize, LineKind)> = None;
    for line in text_lines(content) {
        if starts_paragraph(previous_line, line.line, line.kind) && !line.text.trim().is_empty() {
            analysis.paragraphs += 1;
        }
        if !line.text.trim().is_empty() {
            previous_line = Some((line.line, line.kind));
        }
        analysis.characters += line.text.chars().filter(|character| !character.is_whitespace()).count();
        for sentence in sentences(&line.text) {
            let words = sentence.split_whitespace().count();
            analysis.words += words;
            analysis.sentences += 1;
            syllables += sentence.split_whitespace().map(syllable_count).sum::<usize>();
            if let Some(level) = warning_level(words) {
                let quote = quote(sentence);
                let warning = SentenceWarning { line: line.line, start_byte: line.start_byte, words, level, quote };
                analysis.warnings.push(warning);
            }
        }
    }
    if analysis.words == 0 {
        return analysis;
    }
    analysis.reading_minutes = analysis.words.div_ceil(WORDS_PER_MINUTE);
    analysis.average_sentence_words = analysis.words as f32 / analysis.sentences as f32;
    let score = flesch_reading_ease(analysis.words, analysis.sentences, syllables);
    analysis.readability = Some(Readability { score, band: ReadabilityBand::of(score) });
    analysis
}

/// A new paragraph starts after a blank line, at a heading, and where a list starts or ends.
fn starts_paragraph(previous: Option<(usize, LineKind)>, line: usize, kind: LineKind) -> bool {
    let Some((previous_line, previous_kind)) = previous else { return true };
    let is_adjacent = previous_line + 1 == line;
    let is_same_block = std::mem::discriminant(&previous_kind) == std::mem::discriminant(&kind);
    let is_heading = matches!(kind, LineKind::Heading(_)) || matches!(previous_kind, LineKind::Heading(_));
    !is_adjacent || !is_same_block || is_heading
}

/// The sentences of one line of text: split after `.`, `!`, `?` or `…` followed by a space. The end
/// of the line always ends a sentence. Pieces without a word (a lone "…") are not sentences.
fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        let is_stop = matches!(character, '.' | '!' | '?' | '…');
        let is_followed_by_space = characters.peek().is_none_or(|(_, next)| next.is_whitespace());
        if is_stop && is_followed_by_space {
            let end = index + character.len_utf8();
            found.push(&text[start..end]);
            start = end;
        }
    }
    found.push(&text[start..]);
    found.into_iter().map(str::trim).filter(|sentence| sentence.chars().any(char::is_alphanumeric)).collect()
}

fn warning_level(words: usize) -> Option<WarningLevel> {
    if words > VERY_HARD_SENTENCE_WORDS {
        Some(WarningLevel::VeryHard)
    } else if words > HARD_SENTENCE_WORDS {
        Some(WarningLevel::Hard)
    } else {
        None
    }
}

fn quote(sentence: &str) -> String {
    if sentence.chars().count() <= QUOTE_MAX_CHARS {
        return sentence.to_owned();
    }
    let cut: String = sentence.chars().take(QUOTE_MAX_CHARS).collect();
    format!("{}…", cut.trim_end())
}

/// Groups of vowels in a word, at least 1. A final silent `e` (English "make") doesn't count.
fn syllable_count(word: &str) -> usize {
    let letters: Vec<char> =
        word.chars().filter(|character| character.is_alphabetic()).flat_map(char::to_lowercase).collect();
    if letters.is_empty() {
        return 0;
    }
    let mut groups = 0;
    let mut was_vowel = false;
    for &letter in &letters {
        let is_vowel = is_vowel(letter);
        if is_vowel && !was_vowel {
            groups += 1;
        }
        was_vowel = is_vowel;
    }
    let has_silent_e = letters.len() > 2 && letters.ends_with(&['e']) && !letters.ends_with(&['l', 'e']);
    if has_silent_e && groups > 1 {
        groups -= 1;
    }
    groups.max(1)
}

fn is_vowel(letter: char) -> bool {
    const VOWELS: &str = "aeiouyáéíóúüàèìòù";
    VOWELS.contains(letter)
}

/// Flesch reading ease, clamped to 0..=100.
fn flesch_reading_ease(words: usize, sentences: usize, syllables: usize) -> f32 {
    let words_per_sentence = words as f32 / sentences.max(1) as f32;
    let syllables_per_word = syllables as f32 / words.max(1) as f32;
    (206.835 - 1.015 * words_per_sentence - 84.6 * syllables_per_word).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_page_has_no_words_and_no_score() {
        let analysis = analyze("");
        assert_eq!((analysis.words, analysis.sentences, analysis.reading_minutes), (0, 0, 0));
        assert_eq!(analysis.readability, None);
    }

    #[test]
    fn sentences_end_at_stops_followed_by_a_space_and_at_line_ends() {
        let found = sentences("It rained. The hall flooded! Why? 3.14 is pi");
        assert_eq!(found, ["It rained.", "The hall flooded!", "Why?", "3.14 is pi"]);
        assert_eq!(sentences("Wait… what"), ["Wait…", "what"]);
        assert!(sentences("  … ").is_empty());
    }

    #[test]
    fn every_text_line_is_its_own_sentence_and_code_is_not_prose() {
        let analysis = analyze("# The manor\nIt was dark. Very dark.\n- a list item\n```\nlet x = 1; let y = 2;\n```");
        assert_eq!(analysis.sentences, 4);
        assert_eq!(analysis.words, 2 + 5 + 3);
    }

    #[test]
    fn paragraphs_are_split_by_blank_lines_headings_and_lists() {
        let analysis = analyze("# Title\nOne.\nStill one.\n\nTwo.\n- three\n- three\nFour.");
        assert_eq!(analysis.paragraphs, 5, "title, two prose blocks, the list, the last line");
    }

    #[test]
    fn long_sentences_are_flagged_by_how_hard_they_are() {
        let hard = vec!["word"; HARD_SENTENCE_WORDS + 1].join(" ");
        let very_hard = vec!["word"; VERY_HARD_SENTENCE_WORDS + 1].join(" ");
        let analysis = analyze(&format!("Short one.\n{hard}.\n\n{very_hard}."));
        let levels: Vec<(usize, WarningLevel)> =
            analysis.warnings.iter().map(|warning| (warning.line, warning.level)).collect();
        assert_eq!(levels, [(1, WarningLevel::Hard), (3, WarningLevel::VeryHard)]);
        assert!(analysis.warnings[1].quote.ends_with('…'));
        assert!(analysis.warnings[1].quote.chars().count() <= QUOTE_MAX_CHARS + 1);
    }

    #[test]
    fn short_plain_words_read_easier_than_long_ones() {
        let easy = analyze("The cat sat. The dog ran. We had fun.").readability.unwrap();
        let hard = analyze("Institutional considerations necessitate comprehensive organizational restructuring.");
        let hard = hard.readability.unwrap();
        assert!(easy.score > 90.0, "{easy:?}");
        assert_eq!(hard.band, ReadabilityBand::VeryDifficult);
    }

    #[test]
    fn syllables_are_vowel_groups_without_a_silent_e() {
        let expected =
            [("cat", 1), ("make", 1), ("table", 2), ("reading", 2), ("canción", 2), ("ghost.", 1), ("42", 0)];
        for (word, count) in expected {
            assert_eq!(syllable_count(word), count, "{word}");
        }
    }

    #[test]
    fn reading_time_rounds_up_to_whole_minutes() {
        let text = vec!["word"; WORDS_PER_MINUTE + 1].join(" ");
        assert_eq!(analyze(&text).reading_minutes, 2);
        assert_eq!(analyze("one word").reading_minutes, 1);
    }

    #[test]
    fn markup_is_not_counted_as_characters_or_words() {
        let analysis = analyze("**Bold** [link](https://example.com)");
        assert_eq!((analysis.words, analysis.characters), (2, 8));
    }
}
