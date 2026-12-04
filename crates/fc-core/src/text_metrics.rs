//! Text measurement in fc-core, so a text label created by a command (an agent's `design_apply`, offline or live)
//! gets its real size at once, and layout, `design_check` and the SVG export all wrap lines the same way.
//!
//! **Fonts.** The faces the app bundles (Inter, Geist and Geist Mono, each Regular, Medium and SemiBold) are compiled in,
//! so every replica measures the same text the same way. A host can add more faces with [`register_face`] (fc-mcp
//! registers the installed fonts of the families a board asks for). A family nobody registered is measured with
//! Inter, and [`has_family`] says so, so `design_check` can report the missing font.
//!
//! **Why ttf-parser.** It is already in the tree (through resvg and egui's font stack), pure Rust and has no
//! dependencies; advances come straight from the font file, which is what the app (egui) and the PNG render
//! (resvg) draw with. Kerning pairs are not applied: shaped text (resvg) comes out a little narrower than
//! measured, never wider, so a box sized here never clips its text.
// ponytail: no kerning, no fallback faces for characters a font lacks (they measure as the font's .notdef). Good
// for Latin UI text; add shaping (rustybuzz) when a board needs other scripts.

use std::sync::{Mutex, OnceLock};

/// The faces compiled in: family, weight, file bytes. The same files the app bundles.
pub const BUNDLED_FACES: &[(&str, u16, &[u8])] = &[
    ("Inter", 400, include_bytes!("../../fc-app/assets/fonts/Inter-Regular.ttf")),
    ("Inter", 500, include_bytes!("../../fc-app/assets/fonts/Inter-Medium.ttf")),
    ("Inter", 600, include_bytes!("../../fc-app/assets/fonts/Inter-SemiBold.ttf")),
    ("Geist Mono", 400, include_bytes!("../../fc-app/assets/fonts/GeistMono-Regular.ttf")),
    ("Geist Mono", 500, include_bytes!("../../fc-app/assets/fonts/GeistMono-Medium.ttf")),
    ("Geist Mono", 600, include_bytes!("../../fc-app/assets/fonts/GeistMono-SemiBold.ttf")),
    ("Geist", 400, include_bytes!("../../fc-app/assets/fonts/Geist-Regular.ttf")),
    ("Geist", 500, include_bytes!("../../fc-app/assets/fonts/Geist-Medium.ttf")),
    ("Geist", 600, include_bytes!("../../fc-app/assets/fonts/Geist-SemiBold.ttf")),
];

/// The family used for a label without one, and for families nobody registered.
pub const DEFAULT_FAMILY: &str = "Inter";
/// Line height of a label without one, as a multiple of the font size (the app's body text, 20 px at 14 px).
pub const DEFAULT_LINE_HEIGHT: f32 = 1.43;
/// Most faces a host can register, so a bad font folder can't grow the list without end.
const MAX_REGISTERED_FACES: usize = 256;

/// One face: its family, weight, slant and parsed file.
struct Face {
    family: String,
    weight: u16,
    is_italic: bool,
    face: ttf_parser::Face<'static>,
}

fn faces() -> &'static Mutex<Vec<Face>> {
    static FACES: OnceLock<Mutex<Vec<Face>>> = OnceLock::new();
    FACES.get_or_init(|| {
        let bundled = BUNDLED_FACES
            .iter()
            .filter_map(|(family, weight, bytes)| {
                let face = ttf_parser::Face::parse(bytes, 0).ok()?;
                Some(Face { family: (*family).to_owned(), weight: *weight, is_italic: false, face })
            })
            .collect();
        Mutex::new(bundled)
    })
}

/// Adds a font file's first face under the family, weight and slant it names itself. Returns the family, or `None`
/// when the bytes aren't a font. A face already known (same family, weight and slant) is not added again, and its
/// bytes are dropped; the bytes of a new face live for the rest of the process.
pub fn register_face(bytes: Vec<u8>) -> Option<String> {
    let parsed = ttf_parser::Face::parse(&bytes, 0).ok()?;
    let family = family_name(&parsed)?;
    let weight = parsed.weight().to_number();
    let is_italic = parsed.is_italic();
    let mut faces = faces().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let is_known = faces.iter().any(|known| {
        known.family.eq_ignore_ascii_case(&family) && known.weight == weight && known.is_italic == is_italic
    });
    if is_known || faces.len() >= MAX_REGISTERED_FACES {
        return Some(family);
    }
    let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    faces.push(Face { family: family.clone(), weight, is_italic, face });
    Some(family)
}

/// The family a face names itself: its typographic family, else its family.
fn family_name(face: &ttf_parser::Face<'_>) -> Option<String> {
    let names = face.names();
    let named = |id: u16| names.into_iter().filter(|name| name.name_id == id).find_map(|name| name.to_string());
    named(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).or_else(|| named(ttf_parser::name_id::FAMILY))
}

/// Whether a face of `family` is known (bundled or registered), ignoring case.
pub fn has_family(family: &str) -> bool {
    let faces = faces().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    faces.iter().any(|face| face.family.eq_ignore_ascii_case(family.trim()))
}

/// How a text is set, in world units.
#[derive(Clone, Debug, PartialEq)]
pub struct TextSetting<'a> {
    /// `None`: the default family.
    pub family: Option<&'a str>,
    pub weight: u16,
    pub font_size: f32,
    /// Extra room after every letter (world units).
    pub letter_spacing: f32,
    /// Distance between baselines (world units).
    pub line_height: f32,
}

/// A measured text: its lines after wrapping, and the box they fill.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    pub lines: Vec<String>,
    /// The widest line.
    pub width: f32,
    /// Lines × line height.
    pub height: f32,
}

/// Measures plain `text` (lines split at `\n`), wrapping at `wrap_width` when given: at spaces, or inside a word
/// longer than the width.
pub fn measure(text: &str, setting: &TextSetting<'_>, wrap_width: Option<f32>) -> Measured {
    let faces = faces().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(face) = pick_face(&faces, setting.family, setting.weight) else {
        return Measured::default();
    };
    let scale = setting.font_size / f32::from(face.units_per_em().max(1));
    let advance = |character: char| -> f32 {
        let glyph = face.glyph_index(character).unwrap_or(ttf_parser::GlyphId(0));
        f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * scale + setting.letter_spacing
    };
    let width_of = |line: &str| -> f32 { line.chars().map(advance).sum() };
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        match wrap_width {
            Some(width) if width > 0.0 => wrap(paragraph, width, &width_of, &mut lines),
            _ => lines.push(paragraph.to_owned()),
        }
    }
    let width = lines.iter().map(|line| width_of(line)).fold(0.0, f32::max);
    let height = setting.line_height * lines.len().max(1) as f32;
    Measured { lines, width, height }
}

/// One piece of a paragraph set in its own size, weight, family and spacing (a span with its own font settings).
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    /// World units.
    pub font_size: f32,
    pub weight: u16,
    /// `None`: the paragraph's family (`base.family` of [`measure_runs`]).
    pub family: Option<String>,
    /// Extra room after every letter of this run (world units). `None`: the base spacing scaled to the run's size.
    pub letter_spacing: Option<f32>,
}

/// One row of a measured paragraph: which part of which runs it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The paragraph (index into the slice given to [`measure_runs`]).
    pub paragraph: usize,
    /// The row's pieces: the index of the run in its paragraph, and the text of that run on this row.
    pub pieces: Vec<(usize, String)>,
    /// Distance from this row's baseline to the next (world units): the base line height scaled by the biggest run.
    pub line_height: f32,
    pub width: f32,
}

/// Paragraphs of mixed runs, measured and wrapped: the rows and the box they fill.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunsMeasured {
    pub rows: Vec<Row>,
    /// The widest row.
    pub width: f32,
    /// The rows' line heights added up.
    pub height: f32,
}

/// One character of a paragraph with the run it belongs to and its width.
struct Glyph {
    character: char,
    run: usize,
    advance: f32,
}

/// Measures paragraphs of runs like [`measure`] measures plain text, each run in its own size, weight, family and spacing. `base`
/// gives the family, the line height of a run at `base.font_size` (other sizes scale it) and the letter spacing.
/// A row is as tall as its biggest run; an empty paragraph keeps the base line height.
pub fn measure_runs(paragraphs: &[Vec<Run>], base: &TextSetting<'_>, wrap_width: Option<f32>) -> RunsMeasured {
    let faces = faces().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut measured = RunsMeasured::default();
    let base_size = base.font_size.max(f32::EPSILON);
    for (paragraph_index, runs) in paragraphs.iter().enumerate() {
        let mut glyphs = Vec::new();
        for (run_index, run) in runs.iter().enumerate() {
            let family = run.family.as_deref().or(base.family);
            let Some(face) = pick_face(&faces, family, run.weight) else { continue };
            let scale = run.font_size / f32::from(face.units_per_em().max(1));
            let spacing = run.letter_spacing.unwrap_or(base.letter_spacing * run.font_size / base_size);
            for character in run.text.chars() {
                let glyph = face.glyph_index(character).unwrap_or(ttf_parser::GlyphId(0));
                let advance = f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * scale + spacing;
                glyphs.push(Glyph { character, run: run_index, advance });
            }
        }
        for range in wrap_glyphs(&glyphs, wrap_width) {
            let row = &glyphs[range];
            let width: f32 = row.iter().map(|glyph| glyph.advance).sum();
            let tallest = row.iter().map(|glyph| runs[glyph.run].font_size).fold(base.font_size, f32::max);
            let line_height = if row.is_empty() { base.line_height } else { base.line_height * tallest / base_size };
            let mut pieces: Vec<(usize, String)> = Vec::new();
            for glyph in row {
                match pieces.last_mut() {
                    Some((run, text)) if *run == glyph.run => text.push(glyph.character),
                    _ => pieces.push((glyph.run, glyph.character.to_string())),
                }
            }
            measured.width = measured.width.max(width);
            measured.height += line_height;
            measured.rows.push(Row { paragraph: paragraph_index, pieces, line_height, width });
        }
    }
    measured
}

/// The rows of one paragraph as ranges of `glyphs`, wrapped like [`wrap`]: at spaces, or inside a word longer than
/// the width. An empty paragraph is one empty row.
fn wrap_glyphs(glyphs: &[Glyph], wrap_width: Option<f32>) -> Vec<std::ops::Range<usize>> {
    let Some(width) = wrap_width.filter(|width| *width > 0.0) else {
        let whole_paragraph = 0..glyphs.len();
        return Vec::from([whole_paragraph]);
    };
    let advance_of = |range: std::ops::Range<usize>| -> f32 { glyphs[range].iter().map(|glyph| glyph.advance).sum() };
    let mut rows = Vec::new();
    let mut row_start = 0;
    let mut row_end = 0;
    let mut word_start = 0;
    while word_start <= glyphs.len() {
        let word_end = glyphs[word_start..]
            .iter()
            .position(|glyph| glyph.character == ' ')
            .map_or(glyphs.len(), |offset| word_start + offset);
        let word_width = advance_of(word_start..word_end);
        let has_word = row_end > row_start;
        // The space before the word is part of the row only when the word joins it.
        let space = if word_start > 0 { glyphs[word_start - 1].advance } else { 0.0 };
        let joined = advance_of(row_start..row_end) + space + word_width;
        if has_word && joined <= width {
            row_end = word_end;
        } else if !has_word && word_width <= width {
            // A row starts at its first word: spaces before it are dropped, as in plain text.
            row_start = word_start;
            row_end = word_end;
        } else {
            if has_word {
                rows.push(row_start..row_end);
            }
            row_start = word_start;
            row_end = word_start;
            if word_width <= width {
                row_end = word_end;
            } else {
                // A word longer than the row breaks between letters.
                for index in word_start..word_end {
                    if advance_of(row_start..index + 1) > width && row_end > row_start {
                        rows.push(row_start..row_end);
                        row_start = index;
                    }
                    row_end = index + 1;
                }
            }
        }
        word_start = word_end + 1;
    }
    rows.push(row_start..row_end);
    rows
}

/// The upright face of `family` nearest to `weight`, or the default family's. Italic faces measure only when the
/// family has nothing upright.
fn pick_face<'a>(faces: &'a [Face], family: Option<&str>, weight: u16) -> Option<&'a ttf_parser::Face<'static>> {
    let wanted = family.map(str::trim).filter(|family| has_face_of(faces, family)).unwrap_or(DEFAULT_FAMILY);
    faces
        .iter()
        .filter(|face| face.family.eq_ignore_ascii_case(wanted))
        .min_by_key(|face| (face.is_italic, face.weight.abs_diff(weight)))
        .map(|face| &face.face)
}

/// Distance from the top of a text's first line box down to its baseline (world units): half of the line's
/// leading (line height minus the font's ascent and descent) plus the ascent, as CSS sets a line. It is what
/// baseline alignment in a row lines children up on.
pub fn first_baseline(setting: &TextSetting<'_>) -> f32 {
    let faces = faces().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(face) = pick_face(&faces, setting.family, setting.weight) else {
        return setting.font_size;
    };
    let scale = setting.font_size / f32::from(face.units_per_em().max(1));
    let ascent = f32::from(face.ascender()) * scale;
    let descent = f32::from(face.descender()) * scale;
    let half_leading = (setting.line_height - (ascent - descent)) * 0.5;
    half_leading + ascent
}

fn has_face_of(faces: &[Face], family: &str) -> bool {
    faces.iter().any(|face| face.family.eq_ignore_ascii_case(family))
}

/// Greedy word wrap of one paragraph into `lines`.
fn wrap(paragraph: &str, width: f32, width_of: &dyn Fn(&str) -> f32, lines: &mut Vec<String>) {
    let mut line = String::new();
    for word in paragraph.split(' ') {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if width_of(&candidate) <= width || line.is_empty() && width_of(word) <= width {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if width_of(word) <= width {
            line = word.to_owned();
            continue;
        }
        // A word longer than the line breaks between letters.
        for character in word.chars() {
            let mut longer = line.clone();
            longer.push(character);
            if width_of(&longer) > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line.push(character);
            } else {
                line = longer;
            }
        }
    }
    lines.push(line);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inter(font_size: f32) -> TextSetting<'static> {
        TextSetting { family: None, weight: 400, font_size, letter_spacing: 0.0, line_height: font_size * 1.5 }
    }

    #[test]
    fn a_line_grows_with_its_text_and_its_font_size() {
        let short = measure("Customers", &inter(16.0), None);
        let long = measure("Customers and orders", &inter(16.0), None);
        let big = measure("Customers", &inter(32.0), None);
        assert!(short.width > 40.0 && short.width < 120.0, "{}", short.width);
        assert!(long.width > short.width);
        assert!((big.width - short.width * 2.0).abs() < 0.5);
        assert_eq!(short.height, 24.0);
    }

    #[test]
    fn wrapping_breaks_at_spaces_and_inside_words_too_long_for_the_line() {
        let measured = measure("one two three four", &inter(16.0), Some(80.0));
        assert!(measured.lines.len() >= 2, "{:?}", measured.lines);
        assert!(measured.width <= 80.0);
        let word = measure("Supercalifragilistic", &inter(16.0), Some(40.0));
        assert!(word.lines.len() > 2);
        assert_eq!(word.height, 24.0 * word.lines.len() as f32);
    }

    fn runs(pieces: &[(&str, f32, u16)]) -> Vec<Run> {
        let run = |(text, font_size, weight): &(&str, f32, u16)| Run {
            text: (*text).into(),
            font_size: *font_size,
            weight: *weight,
            family: None,
            letter_spacing: None,
        };
        pieces.iter().map(run).collect()
    }

    #[test]
    fn runs_of_one_size_measure_like_the_same_plain_text() {
        let setting = inter(16.0);
        let plain = measure("one two three four", &setting, Some(80.0));
        let split = runs(&[("one two ", 16.0, 400), ("three four", 16.0, 400)]);
        let measured = measure_runs(&[split], &setting, Some(80.0));
        let lines: Vec<String> =
            measured.rows.iter().map(|row| row.pieces.iter().map(|(_, text)| text.as_str()).collect()).collect();
        assert_eq!(lines, plain.lines);
        assert!((measured.width - plain.width).abs() < 0.01);
        assert!((measured.height - plain.height).abs() < 0.01);
    }

    #[test]
    fn a_bigger_run_widens_its_row_and_makes_it_taller() {
        let setting = inter(16.0);
        let plain = measure_runs(&[runs(&[("big word", 16.0, 400)])], &setting, None);
        let bigger = measure_runs(&[runs(&[("big ", 16.0, 400), ("word", 32.0, 400)])], &setting, None);
        assert!(bigger.width > plain.width);
        assert_eq!(plain.height, 24.0);
        assert_eq!(bigger.height, 48.0, "the row takes the 32 px run's line height (1.5 × 32)");
        let bolder = measure_runs(&[runs(&[("big ", 16.0, 400), ("word", 16.0, 600)])], &setting, None);
        assert!(bolder.width > plain.width);
        assert_eq!(bolder.height, 24.0);
    }

    #[test]
    fn paragraphs_and_empty_lines_each_keep_a_row() {
        let paragraphs = [runs(&[("a", 16.0, 400)]), Vec::new(), runs(&[("b", 16.0, 400)])];
        let rows = measure_runs(&paragraphs, &inter(16.0), Some(100.0));
        assert_eq!(rows.rows.len(), 3);
        assert_eq!(rows.rows[1].pieces, Vec::<(usize, String)>::new());
        assert_eq!(rows.height, 72.0);
    }

    #[test]
    fn a_word_longer_than_the_row_breaks_between_letters_in_runs_too() {
        let paragraph = runs(&[("Supercali", 16.0, 400), ("fragilistic", 16.0, 400)]);
        let word = measure_runs(&[paragraph], &inter(16.0), Some(40.0));
        assert!(word.rows.len() > 2);
        assert!(word.rows.iter().all(|row| row.width <= 40.0 + 0.01), "{:?}", word.rows);
    }

    #[test]
    fn semibold_is_wider_than_regular_and_an_unknown_family_measures_as_inter() {
        let regular = measure("Revenue", &inter(16.0), None);
        let semibold = measure("Revenue", &TextSetting { weight: 600, ..inter(16.0) }, None);
        assert!(semibold.width > regular.width);
        assert!(!has_family("No Such Family"));
        let unknown = measure("Revenue", &TextSetting { family: Some("No Such Family"), ..inter(16.0) }, None);
        assert_eq!(unknown.width, regular.width);
    }

    #[test]
    fn geist_and_geist_mono_are_bundled_in_three_weights_that_measure_apart() {
        assert!(has_family("Geist") && has_family("geist mono"));
        let geist = |weight| TextSetting { family: Some("Geist"), weight, ..inter(16.0) };
        let widths: Vec<f32> = [400, 500, 600].map(|weight| measure("Revenue", &geist(weight), None).width).into();
        assert!(widths[0] < widths[1] && widths[1] < widths[2], "{widths:?}");
        let inter_width = measure("Revenue", &inter(16.0), None).width;
        assert_ne!(widths[0], inter_width);
    }
}
