//! Inline reading of a line's content: which bytes are text, code, mentions or hashtags, which are markup, and the
//! style of each.
//!
//! The output is a list of [`Run`]s that covers the content range exactly, in order. Markup runs carry the range of
//! the construct they belong to, so the editor can show `**` only while the cursor is inside that bold text.
//!
//! Emphasis follows CommonMark's delimiter-run algorithm (including the "multiple of 3" rule for `*`), with one
//! simplification: a delimiter can open when the next character isn't whitespace, and close when the previous one
//! isn't. So `**Note:**text` is bold here, which CommonMark refuses. Every tree the serializer writes reads back.

use crate::color::ColorRef;
use crate::color::palette::DEFAULT_HIGHLIGHT;
use super::tree::{
    LinkTarget, MAX_SPAN_FONT_SIZE, MAX_SPAN_FONT_WEIGHT, MAX_SPAN_LETTER_SPACING, MIN_SPAN_FONT_SIZE,
    MIN_SPAN_FONT_WEIGHT, MIN_SPAN_LETTER_SPACING, SpanStyle, clean_span_family,
};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub range: Range<usize>,
    pub style: SpanStyle,
    pub role: RunRole,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunRole {
    /// Text shown as written (an escaped character is one of these, after its `\` marker).
    Text,
    /// Inline code content.
    Code,
    /// `@handle` or `@{Full Name}`. `name` is the handle's range.
    Mention { name: Range<usize> },
    /// `#tag` or `#{tag with spaces}`. `name` is the tag's range.
    Hashtag { name: Range<usize> },
    /// Markup: `**`, `[`, `](url)`, a `\` escape, code backticks. `construct` is the whole construct it belongs to.
    Marker { construct: Range<usize> },
}

/// The runs of `source[content]`.
pub fn runs(source: &str, content: Range<usize>) -> Vec<Run> {
    let tokens = tokenize(source, content);
    let mut out = Vec::new();
    emit(tokens, &SpanStyle::default(), &mut out);
    merge_text_runs(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Emphasis {
    Bold,
    Italic,
    Underline,
    Strike,
    Highlight,
}

impl Emphasis {
    fn apply(self, style: &mut SpanStyle) {
        match self {
            Emphasis::Bold => style.is_bold = true,
            Emphasis::Italic => style.is_italic = true,
            Emphasis::Underline => style.is_underlined = true,
            Emphasis::Strike => style.is_struck = true,
            Emphasis::Highlight => style.highlight = Some(ColorRef::Palette { name: DEFAULT_HIGHLIGHT }),
        }
    }
}

/// What a `[...]` adds to its content.
#[derive(Clone, Debug)]
enum BracketStyle {
    Link(LinkTarget),
    /// `{color=… highlight=… bold italic underline strike}`: everything an attribute list can set.
    Attributes(SpanStyle),
}

impl BracketStyle {
    fn apply(&self, style: &mut SpanStyle) {
        match self {
            BracketStyle::Link(target) => style.link = Some(target.clone()),
            BracketStyle::Attributes(added) => {
                if added.color.is_some() {
                    style.color = added.color;
                }
                if added.highlight.is_some() {
                    style.highlight = added.highlight;
                }
                if added.font_size.is_some() {
                    style.font_size = added.font_size;
                }
                if added.font_weight.is_some() {
                    style.font_weight = added.font_weight;
                }
                if added.font_family.is_some() {
                    style.font_family.clone_from(&added.font_family);
                }
                if added.letter_spacing.is_some() {
                    style.letter_spacing = added.letter_spacing;
                }
                style.is_bold |= added.is_bold;
                style.is_italic |= added.is_italic;
                style.is_underlined |= added.is_underlined;
                style.is_struck |= added.is_struck;
            }
        }
    }
}

#[derive(Debug)]
struct Delimiter {
    byte: u8,
    /// The part not used by a match yet. Closers use bytes from the left, openers from the right.
    left: usize,
    right: usize,
    can_open: bool,
    can_close: bool,
    /// Length of the run as written, for the "multiple of 3" rule.
    written: usize,
    /// Used parts and the construct each belongs to.
    used: Vec<(Range<usize>, Range<usize>)>,
}

impl Delimiter {
    fn remaining(&self) -> usize {
        self.right - self.left
    }
}

#[derive(Debug)]
enum Token {
    Text(Range<usize>),
    Escape(Range<usize>),
    Code { open: Range<usize>, content: Range<usize>, close: Range<usize> },
    Mention { range: Range<usize>, name: Range<usize> },
    Hashtag { range: Range<usize>, name: Range<usize> },
    Delimiter(Delimiter),
    Bracket { open: Range<usize>, inner: Vec<Token>, close: Range<usize>, style: BracketStyle },
}

impl Token {
    fn range(&self) -> Range<usize> {
        match self {
            Token::Text(range) | Token::Escape(range) => range.clone(),
            Token::Code { open, close, .. } => open.start..close.end,
            Token::Mention { range, .. } | Token::Hashtag { range, .. } => range.clone(),
            Token::Delimiter(delimiter) => delimiter.used_span(),
            Token::Bracket { open, close, .. } => open.start..close.end,
        }
    }
}

impl Delimiter {
    /// The run as written: the leftover in the middle plus the used parts on both sides.
    fn used_span(&self) -> Range<usize> {
        let start = self.used.iter().map(|(range, _)| range.start).min().unwrap_or(self.left).min(self.left);
        let end = self.used.iter().map(|(range, _)| range.end).max().unwrap_or(self.right).max(self.right);
        start..end
    }
}

/// Characters that start inline markup. A `\` before one of them is an escape anywhere in the line; the serializer
/// escapes exactly these.
pub(crate) const INLINE_SPECIALS: &[char] = &['\\', '*', '~', '+', '=', '`', '[', ']', '{', '}', '@', '#', '|'];

fn is_escapable(c: char) -> bool {
    c.is_ascii_punctuation() || c == ' '
}

/// Whether the `\` at `at` escapes the next character `next`. Mid-line only [`INLINE_SPECIALS`] are escaped, so the
/// backslashes of plain text (`C:\repo\.git`, `¯\_(ツ)_/¯`) stay literal. At the start of the content the serializer
/// also escapes what would read as a block marker (any punctuation or a space, or the `.` after leading digits).
fn is_escape(source: &str, content_start: usize, at: usize, next: char) -> bool {
    if INLINE_SPECIALS.contains(&next) {
        return true;
    }
    if at == content_start {
        return is_escapable(next);
    }
    let before = &source[content_start..at];
    next == '.' && before.bytes().all(|b| b.is_ascii_digit())
}

fn is_handle_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-')
}

/// Where a mention or hashtag may start: at the start of the content, after whitespace, or after `(`.
fn can_start_word(source: &str, content_start: usize, at: usize) -> bool {
    at == content_start || source[content_start..at].chars().next_back().is_some_and(|c| c.is_whitespace() || c == '(')
}

fn tokenize(source: &str, content: Range<usize>) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut text_start = content.start;
    let mut index = content.start;
    while index < content.end {
        let Some(token) = token_at(source, &content, index) else {
            index += source[index..].chars().next().map_or(1, char::len_utf8);
            continue;
        };
        if text_start < index {
            tokens.push(Token::Text(text_start..index));
        }
        index = token.range().end;
        text_start = index;
        tokens.push(token);
    }
    if text_start < content.end {
        tokens.push(Token::Text(text_start..content.end));
    }
    tokens
}

/// The token starting at `index`, if any construct starts there.
fn token_at(source: &str, content: &Range<usize>, index: usize) -> Option<Token> {
    let bytes = source.as_bytes();
    let end = content.end;
    match bytes[index] {
        b'\\' => {
            let next = source[index + 1..end].chars().next().filter(|&c| is_escape(source, content.start, index, c))?;
            Some(Token::Escape(index..index + 1 + next.len_utf8()))
        }
        b'`' => code_span(bytes, index, end),
        b'[' => bracket(source, content, index),
        b'@' => word_token(source, content, index, is_handle_char, &['.', '-'], false)
            .map(|(range, name)| Token::Mention { range, name }),
        b'#' => word_token(source, content, index, is_tag_char, &['-'], true)
            .map(|(range, name)| Token::Hashtag { range, name }),
        b'*' | b'~' | b'+' | b'=' => delimiter(source, content, index),
        _ => None,
    }
}

fn code_span(bytes: &[u8], start: usize, end: usize) -> Option<Token> {
    let run = bytes[start..end].iter().take_while(|&&b| b == b'`').count();
    let mut index = start + run;
    while index < end {
        if bytes[index] != b'`' {
            index += 1;
            continue;
        }
        let close = bytes[index..end].iter().take_while(|&&b| b == b'`').count();
        if close != run {
            index += close;
            continue;
        }
        let mut content = start + run..index;
        let inner = &bytes[content.clone()];
        // CommonMark: one space on each side is padding when both are there and the code isn't all spaces.
        let is_padded = inner.len() >= 2 && inner[0] == b' ' && inner[inner.len() - 1] == b' ';
        if is_padded && inner.iter().any(|&b| b != b' ') {
            content = content.start + 1..content.end - 1;
        }
        let open = start..content.start;
        let close = content.end..index + close;
        return Some(Token::Code { open, content, close });
    }
    // A run that doesn't close is literal text: return it as one text token so it isn't re-read as an opener.
    Some(Token::Text(start..start + run))
}

/// `@name`, `@{name}`, `#tag`, `#{tag}`. Returns the whole range and the name's range.
fn word_token(
    source: &str,
    content: &Range<usize>,
    index: usize,
    is_word_char: fn(char) -> bool,
    trailing_trim: &[char],
    needs_letter: bool,
) -> Option<(Range<usize>, Range<usize>)> {
    let after = &source[index + 1..content.end];
    if let Some(braced) = after.strip_prefix('{') {
        let close = braced.find('}')?;
        if close == 0 {
            return None;
        }
        let name = index + 2..index + 2 + close;
        return Some((index..name.end + 1, name));
    }
    if !can_start_word(source, content.start, index) {
        return None;
    }
    let word_len: usize = after.chars().take_while(|&c| is_word_char(c)).map(char::len_utf8).sum();
    let word = after[..word_len].trim_end_matches(trailing_trim);
    let has_letter = word.chars().any(char::is_alphabetic);
    if word.is_empty() || (needs_letter && !has_letter) {
        return None;
    }
    let name = index + 1..index + 1 + word.len();
    Some((index..name.end, name))
}

fn delimiter(source: &str, content: &Range<usize>, index: usize) -> Option<Token> {
    let byte = source.as_bytes()[index];
    let run = source.as_bytes()[index..content.end].iter().take_while(|&&b| b == byte).count();
    if byte != b'*' && run < 2 {
        return None;
    }
    let previous = source[content.start..index].chars().next_back();
    let next = source[index + run..content.end].chars().next();
    let can_open = next.is_some_and(|c| !c.is_whitespace());
    let can_close = previous.is_some_and(|c| !c.is_whitespace());
    Some(Token::Delimiter(Delimiter {
        byte,
        left: index,
        right: index + run,
        can_open,
        can_close,
        written: run,
        used: Vec::new(),
    }))
}

/// `[inner](url)` or `[inner]{color=… highlight=…}`. Anything else leaves the `[` as text.
fn bracket(source: &str, content: &Range<usize>, start: usize) -> Option<Token> {
    let close_bracket = matching_bracket(source.as_bytes(), start, content.end)?;
    let after = close_bracket + 1;
    let rest = &source[after..content.end];
    let (style, close_end) = if let Some(url_and_rest) = rest.strip_prefix('(') {
        let url_end = after + 1 + find_unescaped(url_and_rest, b')')?;
        let url = unescape(&source[after + 1..url_end]);
        (BracketStyle::Link(LinkTarget::from_url(&url)), url_end + 1)
    } else {
        let attrs_and_rest = rest.strip_prefix('{')?;
        let attrs_end = after + 1 + attrs_and_rest.find('}')?;
        (parse_attributes(&source[after + 1..attrs_end])?, attrs_end + 1)
    };
    let inner = tokenize(source, start + 1..close_bracket);
    Some(Token::Bracket { open: start..start + 1, inner, close: close_bracket..close_end, style })
}

/// The `]` that closes the `[` at `start`, skipping escapes, code spans and nested brackets.
fn matching_bracket(bytes: &[u8], start: usize, end: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = start + 1;
    while index < end {
        match bytes[index] {
            b'\\' => index += 2,
            b'`' => {
                index = match code_span(bytes, index, end) {
                    Some(Token::Code { close, .. }) => close.end,
                    _ => index + bytes[index..end].iter().take_while(|&&b| b == b'`').count(),
                };
            }
            b'[' => {
                depth += 1;
                index += 1;
            }
            b']' if depth == 0 => return Some(index),
            b']' => {
                depth -= 1;
                index += 1;
            }
            _ => index += 1,
        }
    }
    None
}

fn find_unescaped(text: &str, target: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
        } else if bytes[index] == target {
            return Some(index);
        } else {
            index += 1;
        }
    }
    None
}

/// Removes `\` before escapable characters.
pub(crate) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|&next| is_escapable(next)) {
            continue;
        }
        out.push(c);
    }
    out
}

/// `color=red highlight=#ffee00 size=24 weight=700 family="Playfair Display" spacing=12 bold italic underline
/// strike`. Unknown words or values make the whole bracket plain text. A size, weight or spacing outside its range
/// is unknown too. The mark words exist so that any tree can be written (see `serialize.rs`); people use the delimiters.
fn parse_attributes(text: &str) -> Option<BracketStyle> {
    let mut style = SpanStyle::default();
    for word in attribute_words(text) {
        match word.split_once('=') {
            Some(("color", value)) => style.color = Some(ColorRef::parse(value)?),
            Some(("highlight", value)) => style.highlight = Some(ColorRef::parse(value)?),
            Some(("size", value)) => style.font_size = Some(whole_in(value, MIN_SPAN_FONT_SIZE, MAX_SPAN_FONT_SIZE)?),
            Some(("weight", value)) => {
                style.font_weight = Some(whole_in(value, MIN_SPAN_FONT_WEIGHT, MAX_SPAN_FONT_WEIGHT)?);
            }
            Some(("family", value)) => style.font_family = Some(clean_span_family(unquote(value))?),
            Some(("spacing", value)) => {
                style.letter_spacing = Some(signed_in(value, MIN_SPAN_LETTER_SPACING, MAX_SPAN_LETTER_SPACING)?);
            }
            Some(_) => return None,
            None => match word {
                "bold" => style.is_bold = true,
                "italic" => style.is_italic = true,
                "underline" => style.is_underlined = true,
                "strike" => style.is_struck = true,
                _ => return None,
            },
        }
    }
    if style == SpanStyle::default() {
        return None;
    }
    Some(BracketStyle::Attributes(style))
}

/// The words of an attribute list: split at whitespace, except inside double quotes (`family="Open Sans"` is one).
/// Shared with the editing functions in `span_edit.rs`, which rewrite a list word by word.
pub(crate) fn attribute_words(list: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut word_start: Option<usize> = None;
    let mut is_quoted = false;
    for (index, character) in list.char_indices() {
        if character == '"' {
            is_quoted = !is_quoted;
        }
        if character.is_whitespace() && !is_quoted {
            if let Some(start) = word_start.take() {
                words.push(&list[start..index]);
            }
        } else if word_start.is_none() {
            word_start = Some(index);
        }
    }
    if let Some(start) = word_start {
        words.push(&list[start..]);
    }
    words
}

/// `value` without one pair of surrounding double quotes.
fn unquote(value: &str) -> &str {
    value.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(value)
}

/// `value` as a whole number (a minus sign allowed) from `min` to `max`.
fn signed_in(value: &str, min: i16, max: i16) -> Option<i16> {
    value.parse::<i16>().ok().filter(|number| (min..=max).contains(number))
}

/// `value` as a whole number from `min` to `max`.
fn whole_in(value: &str, min: u16, max: u16) -> Option<u16> {
    value.parse::<u16>().ok().filter(|number| (min..=max).contains(number))
}

/// Emphasis constructs: which emphasis, and the content range it covers.
type Constructs = Vec<(Emphasis, Range<usize>)>;

/// Matches delimiters (CommonMark "process emphasis", bottom of the stack = start of the list).
fn process_emphasis(tokens: &mut [Token]) -> Constructs {
    let mut constructs = Vec::new();
    let positions: Vec<usize> =
        tokens.iter().enumerate().filter(|(_, token)| matches!(token, Token::Delimiter(_))).map(|(i, _)| i).collect();
    for (closer_at, &closer_index) in positions.iter().enumerate() {
        loop {
            let Token::Delimiter(closer) = &tokens[closer_index] else { unreachable!("positions are delimiters") };
            if !closer.can_close || closer.remaining() == 0 {
                break;
            }
            let Some(opener_at) = find_opener(tokens, &positions[..closer_at], closer) else { break };
            let opener_index = positions[opener_at];
            let use_len = match_length(tokens, opener_index, closer_index);
            let emphasis = emphasis_for(closer.byte, use_len);
            let (open_part, close_part) = take_parts(tokens, opener_index, closer_index, use_len);
            let construct = open_part.start..close_part.end;
            constructs.push((emphasis, open_part.end..close_part.start));
            push_used(tokens, opener_index, open_part, construct.clone());
            push_used(tokens, closer_index, close_part, construct);
            // Delimiters between a matched pair can't match anything any more.
            for &between in &positions[opener_at + 1..closer_at] {
                if let Token::Delimiter(delimiter) = &mut tokens[between] {
                    delimiter.can_open = false;
                    delimiter.can_close = false;
                }
            }
        }
    }
    constructs
}

fn find_opener(tokens: &[Token], before: &[usize], closer: &Delimiter) -> Option<usize> {
    before.iter().rposition(|&index| {
        let Token::Delimiter(opener) = &tokens[index] else { return false };
        let is_candidate = opener.byte == closer.byte && opener.can_open && opener.remaining() > 0;
        let is_long_enough = closer.byte == b'*' || (opener.remaining() >= 2 && closer.remaining() >= 2);
        is_candidate && is_long_enough && passes_rule_of_three(opener, closer)
    })
}

/// CommonMark: when either side can both open and close, the run lengths may not add up to a multiple of 3 unless
/// both are multiples of 3. This is what keeps `**a*b***` reading as bold `a`, bold italic `b`.
fn passes_rule_of_three(opener: &Delimiter, closer: &Delimiter) -> bool {
    if closer.byte != b'*' {
        return true;
    }
    let is_ambiguous = (opener.can_open && opener.can_close) || (closer.can_open && closer.can_close);
    if !is_ambiguous {
        return true;
    }
    let sum = opener.written + closer.written;
    !sum.is_multiple_of(3) || (opener.written.is_multiple_of(3) && closer.written.is_multiple_of(3))
}

fn match_length(tokens: &[Token], opener_index: usize, closer_index: usize) -> usize {
    let (Token::Delimiter(opener), Token::Delimiter(closer)) = (&tokens[opener_index], &tokens[closer_index]) else {
        unreachable!("both are delimiters")
    };
    if opener.byte != b'*' || (opener.remaining() >= 2 && closer.remaining() >= 2) { 2 } else { 1 }
}

fn emphasis_for(byte: u8, use_len: usize) -> Emphasis {
    match (byte, use_len) {
        (b'*', 1) => Emphasis::Italic,
        (b'*', _) => Emphasis::Bold,
        (b'~', _) => Emphasis::Strike,
        (b'+', _) => Emphasis::Underline,
        _ => Emphasis::Highlight,
    }
}

/// Takes `use_len` bytes from the inner side of both delimiters and returns those two ranges.
fn take_parts(
    tokens: &mut [Token],
    opener_index: usize,
    closer_index: usize,
    use_len: usize,
) -> (Range<usize>, Range<usize>) {
    let Token::Delimiter(opener) = &mut tokens[opener_index] else { unreachable!("opener is a delimiter") };
    opener.right -= use_len;
    let open_part = opener.right..opener.right + use_len;
    let Token::Delimiter(closer) = &mut tokens[closer_index] else { unreachable!("closer is a delimiter") };
    let close_part = closer.left..closer.left + use_len;
    closer.left += use_len;
    (open_part, close_part)
}

fn push_used(tokens: &mut [Token], index: usize, part: Range<usize>, construct: Range<usize>) {
    if let Token::Delimiter(delimiter) = &mut tokens[index] {
        delimiter.used.push((part, construct));
    }
}

fn style_at(inherited: &SpanStyle, constructs: &Constructs, range: &Range<usize>) -> SpanStyle {
    let mut style = inherited.clone();
    for (emphasis, content) in constructs {
        if content.start <= range.start && range.end <= content.end {
            emphasis.apply(&mut style);
        }
    }
    style
}

fn emit(mut tokens: Vec<Token>, inherited: &SpanStyle, out: &mut Vec<Run>) {
    let constructs = process_emphasis(&mut tokens);
    for token in tokens {
        let style = style_at(inherited, &constructs, &token.range());
        match token {
            Token::Text(range) => out.push(Run { range, style, role: RunRole::Text }),
            Token::Escape(range) => {
                let backslash = range.start..range.start + 1;
                let role = RunRole::Marker { construct: range.clone() };
                out.push(Run { range: backslash, style: style.clone(), role });
                out.push(Run { range: range.start + 1..range.end, style, role: RunRole::Text });
            }
            Token::Code { open, content, close } => {
                let construct = open.start..close.end;
                let role = RunRole::Marker { construct: construct.clone() };
                out.push(Run { range: open, style: style.clone(), role });
                if !content.is_empty() {
                    out.push(Run { range: content, style: style.clone(), role: RunRole::Code });
                }
                out.push(Run { range: close, style, role: RunRole::Marker { construct } });
            }
            Token::Mention { range, name } => out.push(Run { range, style, role: RunRole::Mention { name } }),
            Token::Hashtag { range, name } => out.push(Run { range, style, role: RunRole::Hashtag { name } }),
            Token::Delimiter(delimiter) => emit_delimiter(delimiter, inherited, &constructs, out),
            Token::Bracket { open, inner, close, style: bracket_style } => {
                let construct = open.start..close.end;
                let role = RunRole::Marker { construct: construct.clone() };
                out.push(Run { range: open, style: style.clone(), role });
                let mut inner_style = style.clone();
                bracket_style.apply(&mut inner_style);
                emit(inner, &inner_style, out);
                out.push(Run { range: close, style, role: RunRole::Marker { construct } });
            }
        }
    }
}

/// A delimiter run in source order: used parts are markers, the leftover is text.
fn emit_delimiter(delimiter: Delimiter, inherited: &SpanStyle, constructs: &Constructs, out: &mut Vec<Run>) {
    let mut pieces: Vec<(Range<usize>, RunRole)> =
        delimiter.used.into_iter().map(|(part, construct)| (part, RunRole::Marker { construct })).collect();
    if delimiter.left < delimiter.right {
        pieces.push((delimiter.left..delimiter.right, RunRole::Text));
    }
    pieces.sort_by_key(|(range, _)| range.start);
    for (range, role) in pieces {
        let style = style_at(inherited, constructs, &range);
        out.push(Run { range, style, role });
    }
}

fn merge_text_runs(runs: Vec<Run>) -> Vec<Run> {
    let mut merged: Vec<Run> = Vec::with_capacity(runs.len());
    for run in runs {
        if let Some(last) = merged.last_mut()
            && last.role == RunRole::Text
            && run.role == RunRole::Text
            && last.style == run.style
            && last.range.end == run.range.start
        {
            last.range.end = run.range.end;
            continue;
        }
        merged.push(run);
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(source: &str) -> Vec<(&str, RunRole)> {
        runs(source, 0..source.len()).into_iter().map(|run| (&source[run.range], run.role)).collect()
    }

    fn styled(source: &str) -> Vec<(&str, SpanStyle)> {
        runs(source, 0..source.len())
            .into_iter()
            .filter(|run| !matches!(run.role, RunRole::Marker { .. }))
            .map(|run| (&source[run.range], run.style))
            .collect()
    }

    fn bold() -> SpanStyle {
        SpanStyle { is_bold: true, ..Default::default() }
    }

    fn italic() -> SpanStyle {
        SpanStyle { is_italic: true, ..Default::default() }
    }

    #[test]
    fn runs_cover_the_content_exactly_and_in_order() {
        for source in ["plain", "**b** *i* ~~s~~ ++u++ ==h== `c` [l](u) [x]{color=red} @me #tag \\*", "***", "a**"] {
            let mut at = 0;
            for run in runs(source, 0..source.len()) {
                assert_eq!(run.range.start, at, "{source:?}");
                at = run.range.end;
            }
            assert_eq!(at, source.len(), "{source:?}");
        }
    }

    #[test]
    fn plain_text_is_one_text_run() {
        assert_eq!(roles("just some words, 2 + 2 = 4"), vec![("just some words, 2 + 2 = 4", RunRole::Text)]);
    }

    #[test]
    fn every_inline_mark_reads() {
        let source = "**b** *i* ++u++ ~~s~~ ==h==";
        let styles = styled(source);
        assert!(styles[0].1.is_bold);
        assert!(styles[2].1.is_italic);
        assert!(styles[4].1.is_underlined);
        assert!(styles[6].1.is_struck);
        assert_eq!(styles[8].1.highlight, Some(ColorRef::Palette { name: DEFAULT_HIGHLIGHT }));
    }

    #[test]
    fn markers_carry_their_construct_range() {
        let source = "a **b** c";
        let markers: Vec<Range<usize>> = runs(source, 0..source.len())
            .into_iter()
            .filter_map(|run| match run.role {
                RunRole::Marker { construct } => Some(construct),
                _ => None,
            })
            .collect();
        assert_eq!(markers, vec![2..7, 2..7]);
    }

    #[test]
    fn triple_stars_are_bold_italic_and_the_rule_of_three_splits_mixed_runs() {
        let both = SpanStyle { is_bold: true, is_italic: true, ..Default::default() };
        assert_eq!(styled("***x***"), vec![("x", both.clone())]);
        assert_eq!(styled("**a*b***"), vec![("a", bold()), ("b", both)]);
        assert_eq!(styled("*a***b**"), vec![("a", italic()), ("b", bold())]);
    }

    #[test]
    fn delimiters_next_to_spaces_stay_literal() {
        assert_eq!(styled("2 * 3 * 4"), vec![("2 * 3 * 4", SpanStyle::default())]);
        assert_eq!(styled("a ** b ** c"), vec![("a ** b ** c", SpanStyle::default())]);
        assert_eq!(styled("C++ and C++"), vec![("C++ and C++", SpanStyle::default())]);
    }

    #[test]
    fn emphasis_works_against_punctuation() {
        assert_eq!(styled("**Note:**text")[0], ("Note:", bold()));
    }

    #[test]
    fn code_spans_hide_markup_and_strip_one_padding_space() {
        assert_eq!(roles("`**x**`")[1], ("**x**", RunRole::Code));
        assert_eq!(roles("`` a`b ``")[1], ("a`b", RunRole::Code));
        assert_eq!(roles("`  `")[1], ("  ", RunRole::Code));
        assert_eq!(roles("`open"), vec![("`open", RunRole::Text)]);
    }

    #[test]
    fn links_and_colour_spans_style_their_content() {
        let styles = styled("[**go**](https://a.b/c\\)) [x]{color=red highlight=#ffee00}");
        assert_eq!(styles[0].1.link, Some(LinkTarget::Url { url: "https://a.b/c)".into() }));
        assert!(styles[0].1.is_bold);
        assert_eq!(styles[2].1.color, ColorRef::parse("red"));
        assert_eq!(styles[2].1.highlight, ColorRef::parse("#ffee00"));
    }

    #[test]
    fn internal_links_point_at_boards_and_items() {
        let styles = styled("[a](fc://board/12) [b](fc://item/3/45) [c](fc://board/x)");
        assert_eq!(styles[0].1.link, Some(LinkTarget::Board { board: 12 }));
        assert_eq!(styles[2].1.link, Some(LinkTarget::Item { board: 3, item: 45 }));
        assert_eq!(styles[4].1.link, Some(LinkTarget::Url { url: "fc://board/x".into() }));
    }

    #[test]
    fn unknown_attributes_and_bare_brackets_are_text() {
        assert_eq!(styled("[x]{size=big} [y] [z](").len(), 1);
        assert_eq!(styled("[x]{size=3} [y]{weight=950} [z]{weight=0}").len(), 1, "values out of range are text");
    }

    #[test]
    fn mentions_and_hashtags_need_a_word_start() {
        let source = "@isaac and #mood but mail@host.com, #1 and @{Isaac G} #{two words} me.";
        let tokens: Vec<RunRole> = runs(source, 0..source.len()).into_iter().map(|run| run.role).collect();
        let names: Vec<&str> = tokens
            .iter()
            .filter_map(|role| match role {
                RunRole::Mention { name } | RunRole::Hashtag { name } => Some(&source[name.clone()]),
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["isaac", "mood", "Isaac G", "two words"]);
    }

    #[test]
    fn a_mention_at_the_end_of_a_sentence_drops_the_full_stop() {
        let source = "thanks @ana.";
        let names: Vec<&str> = runs(source, 0..source.len())
            .into_iter()
            .filter_map(|run| match run.role {
                RunRole::Mention { name } => Some(&source[name]),
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["ana"]);
    }

    #[test]
    fn escapes_make_markup_literal() {
        let source = "\\*not italic\\*";
        let styles = styled(source);
        let text: String = styles.iter().map(|(text, _)| *text).collect();
        assert_eq!(text, "*not italic*");
        assert!(styles.iter().all(|(_, style)| *style == SpanStyle::default()));
        assert_eq!(styled("a\\b"), vec![("a\\b", SpanStyle::default())]);
    }

    #[test]
    fn size_and_weight_attributes_style_their_content() {
        let styles = styled("[big]{size=32 weight=700} [light]{weight=300 color=red} [**both**]{size=20}");
        assert_eq!(styles[0].1.font_size, Some(32));
        assert_eq!(styles[0].1.font_weight, Some(700));
        assert_eq!(styles[2].1.font_weight, Some(300));
        assert_eq!(styles[2].1.font_size, None);
        assert_eq!(styles[2].1.color, ColorRef::parse("red"));
        assert_eq!(styles[4].1.font_size, Some(20));
        assert!(styles[4].1.is_bold);
    }

    #[test]
    fn family_and_spacing_attributes_style_their_content_and_a_quoted_family_may_hold_spaces() {
        let styles = styled("[a]{family=\"Open Sans\" spacing=-4 size=20} [b]{family=Inter}");
        assert_eq!(styles[0].1.font_family.as_deref(), Some("Open Sans"));
        assert_eq!(styles[0].1.letter_spacing, Some(-4));
        assert_eq!(styles[0].1.font_size, Some(20));
        assert_eq!(styles[2].1.font_family.as_deref(), Some("Inter"));
        assert_eq!(styles[2].1.letter_spacing, None);
    }

    #[test]
    fn a_family_or_spacing_that_cannot_be_read_makes_the_bracket_text() {
        for source in ["[x]{family=\"\"}", "[x]{family=}", "[x]{spacing=-51}", "[x]{spacing=2.5}", "[x]{family=a\"b}"] {
            assert_eq!(styled(source).len(), 1, "{source}");
            assert_eq!(styled(source)[0].1, SpanStyle::default(), "{source}");
        }
    }

    #[test]
    fn attribute_words_split_outside_quotes_only() {
        assert_eq!(attribute_words(" a=1  family=\"x y\" b "), vec!["a=1", "family=\"x y\"", "b"]);
        assert!(attribute_words("   ").is_empty());
    }

    #[test]
    fn a_nested_size_replaces_the_outer_one() {
        let styles = styled("[a [b]{size=40} c]{size=20}");
        let sizes: Vec<Option<u16>> = styles.iter().map(|(_, style)| style.font_size).collect();
        assert_eq!(sizes, vec![Some(20), Some(40), Some(20)]);
    }
}
