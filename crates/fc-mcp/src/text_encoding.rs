//! The characters of a text file, whatever it was saved as.
//!
//! `file_read_text` reads what people send: a CSV that Excel saved as "CSV (comma delimited)" is Windows-1252 in most
//! of the world, one saved as "Unicode Text" is UTF-16, a Notepad file may start with a byte order mark. Read as
//! UTF-8 the first becomes `caf\u{fffd}` and the second looks like a binary file. [`decode`] finds out which it is
//! from what the file itself says (a byte order mark) or can't be (not valid UTF-8), and tells the caller what it
//! did, so an agent that sees odd characters knows why.

/// A text file's characters, and what had to be done to get them.
#[derive(Debug, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    /// Said when the file wasn't plain UTF-8, for the answer's `notes`.
    pub note: Option<&'static str>,
}

/// What a file that is not valid UTF-8 is read as.
const FALLBACK_NOTE: &str = "the file is not UTF-8, so it was read as Windows-1252; if accented letters look wrong \
                              it was saved in another encoding";

/// What Windows-1252 puts at bytes 0x80 to 0x9F, where it differs from Latin-1. The five bytes it leaves undefined
/// are the replacement character.
const WINDOWS_1252_HIGH: [char; 32] = [
    '\u{20ac}', '\u{fffd}', '\u{201a}', '\u{0192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02c6}',
    '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{fffd}', '\u{017d}', '\u{fffd}', '\u{fffd}', '\u{2018}',
    '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{02dc}', '\u{2122}', '\u{0161}',
    '\u{203a}', '\u{0153}', '\u{fffd}', '\u{017e}', '\u{0178}',
];

/// Whether `bytes` start with a UTF-16 byte order mark: `Some(true)` for little endian, `Some(false)` for big endian.
pub fn utf16_byte_order(bytes: &[u8]) -> Option<bool> {
    match bytes {
        [0xff, 0xfe, ..] => Some(true),
        [0xfe, 0xff, ..] => Some(false),
        _ => None,
    }
}

/// The characters of `bytes`: UTF-16 when it has a byte order mark, else UTF-8 (without its byte order mark), else
/// Windows-1252. `is_cut` says the file went on past `bytes`, so a character broken off at the end is dropped
/// instead of making the whole file look like Windows-1252. Never fails and never panics: an odd trailing byte of
/// UTF-16 is dropped and a broken pair is replaced.
pub fn decode(bytes: &[u8], is_cut: bool) -> Decoded {
    if let Some(is_little_endian) = utf16_byte_order(bytes) {
        // An odd byte left over at the end is not a unit and is dropped.
        let (pairs, _) = bytes[2..].as_chunks::<2>();
        let units = pairs.iter().map(|pair| {
            if is_little_endian { u16::from_le_bytes(*pair) } else { u16::from_be_bytes(*pair) }
        });
        let text = char::decode_utf16(units).map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
        return Decoded { text, note: Some("the file is UTF-16, which was converted to text") };
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => Decoded { text: text.to_owned(), note: None },
        // The cut came in the middle of a character: what is before it is UTF-8.
        Err(error) if is_cut && error.error_len().is_none() => {
            let whole = &bytes[..error.valid_up_to()];
            Decoded { text: String::from_utf8_lossy(whole).into_owned(), note: None }
        }
        Err(_) => Decoded { text: bytes.iter().map(|byte| windows_1252(*byte)).collect(), note: Some(FALLBACK_NOTE) },
    }
}

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9f => WINDOWS_1252_HIGH[usize::from(byte - 0x80)],
        // Everything else is the character with the same number, as in Latin-1.
        other => char::from(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str, is_little_endian: bool) -> Vec<u8> {
        let mut bytes = if is_little_endian { vec![0xff, 0xfe] } else { vec![0xfe, 0xff] };
        for unit in text.encode_utf16() {
            let pair = if is_little_endian { unit.to_le_bytes() } else { unit.to_be_bytes() };
            bytes.extend_from_slice(&pair);
        }
        bytes
    }

    #[test]
    fn utf8_is_kept_as_it_is_and_its_byte_order_mark_is_dropped() {
        assert_eq!(decode("añb😀".as_bytes(), false), Decoded { text: "añb😀".into(), note: None });
        assert_eq!(decode(b"\xef\xbb\xbfitem,cost", false).text, "item,cost");
        assert_eq!(decode(b"", false).text, "");
    }

    #[test]
    fn a_file_with_a_utf16_byte_order_mark_is_converted_either_way_round() {
        for is_little_endian in [true, false] {
            let decoded = decode(&utf16("café 😀\r\nnext", is_little_endian), false);
            assert_eq!(decoded.text, "café 😀\r\nnext");
            assert!(decoded.note.is_some_and(|note| note.contains("UTF-16")));
        }
    }

    #[test]
    fn broken_utf16_is_replaced_not_fatal() {
        // A lone high surrogate, then a half unit at the end.
        let decoded = decode(&[0xff, 0xfe, 0x00, 0xd8, 0x61, 0x00, 0x62], false);
        assert_eq!(decoded.text, "\u{fffd}a");
        assert_eq!(decode(&[0xff, 0xfe], false).text, "");
        assert_eq!(decode(&[0xfe, 0xff, 0x00], false).text, "");
    }

    #[test]
    fn a_file_that_is_not_utf8_is_read_as_windows_1252_and_says_so() {
        // What Excel's "CSV (comma delimited)" writes for "café €5, “quoted”".
        let decoded = decode(b"caf\xe9 \x805, \x93quoted\x94 \x99 \xff", false);
        assert_eq!(decoded.text, "café €5, “quoted” ™ ÿ");
        assert!(decoded.note.is_some_and(|note| note.contains("Windows-1252")));
        assert_eq!(decode(b"a\x81b", false).text, "a\u{fffd}b", "a byte Windows-1252 leaves undefined");
        assert_eq!(decode(b"caf\xe9", false).text, "café", "a lone byte at the end of an uncut file is a letter");
    }

    #[test]
    fn a_file_cut_in_the_middle_of_a_character_stays_utf8_and_loses_only_that_character() {
        let whole = "añb😀".as_bytes();
        for cut in 0..=whole.len() {
            let decoded = decode(&whole[..cut], true);
            assert_eq!(decoded.note, None, "cut at {cut} is still UTF-8");
            assert!("añb😀".starts_with(&decoded.text), "{:?} is a start of the text", decoded.text);
        }
        // Cut, but wrong before the cut too: it is not UTF-8 at all.
        assert!(decode(b"caf\xe9 and \xc3", true).note.is_some());
    }

    #[test]
    fn every_possible_byte_decodes_without_a_panic() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(decode(&all, false).text.chars().count(), 256);
        for first in 0..=255 {
            for second in [0, 0x80, 0xff] {
                for is_cut in [false, true] {
                    decode(&[first, second], is_cut);
                    decode(&[first, second, first], is_cut);
                }
            }
        }
    }
}
