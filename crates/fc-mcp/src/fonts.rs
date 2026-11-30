//! Fonts on the server's side: naming a family is enough for an agent. When `design_apply`, `item_style` or
//! `variables_set` names a family that isn't bundled, the server gets its files (installed here, or downloaded
//! from Google Fonts on first use), hands them to fc-core's text measurement and to the PNG render, and copies
//! them into the project with `project_font_embed` so the project shows the same on any computer. Installed fonts
//! whose licence bits forbid copying are only named; `design_check` reports them where they are missing.
//!
//! Two passes per call ([`run_with_fonts`]):
//! 1. **Before** the tool runs, the families its arguments name, so the command measures text in the right face.
//! 2. **After**, every family the board's text and the project's text styles use, which catches families that
//!    came through variables or components. The answer gets a `fonts` field saying what was copied or is missing.
//!
//! The same works live (the embed command goes to the app) and offline (applied to the folder). Families that
//! failed (no network, unknown name) are not tried again in this process.

use crate::Server;
use fc_core::command::Command;
use fc_core::model::ItemKind;
use fc_core::project_info::{FontSource, ProjectCommand, ProjectFont};
use fc_core::query::BoardView;
use fc_core::remote::Request;
use fc_fonts::obtain::{self, Carried};
use fc_fonts::{Style, catalogue, installed};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Mutex, OnceLock};

/// Tools whose arguments can name a font family.
const TOOLS_THAT_NAME_FONTS: [&str; 3] = ["design_apply", "item_style", "variables_set"];
/// Families one call acts on at most, so a hostile argument can't start hundreds of downloads.
const MAX_FAMILIES_PER_CALL: usize = 16;

/// What a call did about fonts, in its answer's `fonts` field.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct FontReport {
    /// Copied into the project's assets this call.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub carried: Vec<CarriedFont>,
    /// Used, but only named by the project: each computer needs it installed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<NamedFont>,
    /// Not available here: drawn in Inter.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<NamedFont>,
}

impl FontReport {
    fn is_empty(&self) -> bool {
        self.carried.is_empty() && self.named.is_empty() && self.missing.is_empty()
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct CarriedFont {
    pub family: String,
    pub source: FontSource,
    pub styles: Vec<Style>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct NamedFont {
    pub family: String,
    pub reason: String,
}

/// Runs tool `name` with the font passes around it (see the module docs). Other tools just run.
pub fn run_with_fonts(
    server: &mut Server,
    name: &str,
    args: Value,
    run: fn(&mut Server, Value) -> Result<Value, String>,
) -> Result<Value, String> {
    if !TOOLS_THAT_NAME_FONTS.contains(&name) {
        return run(server, args);
    }
    // Read by key: every one of these tools has a `board`, and the tool itself checks its arguments.
    let Some(board) = args.get("board").and_then(Value::as_u64) else { return run(server, args) };
    let mut report = FontReport::default();
    if let Ok(view) = board_view(server, board) {
        let named = families_in_args(&args, &view);
        ensure_all(server, board, &view, named, &mut report);
    }
    let mut answer = run(server, args)?;
    if let Ok(view) = board_view(server, board) {
        let used = families_used(&view);
        ensure_all(server, board, &view, used, &mut report);
    }
    if !report.is_empty()
        && let Value::Object(fields) = &mut answer
    {
        fields.insert("fonts".to_owned(), serde_json::to_value(&report).map_err(|error| error.to_string())?);
    }
    Ok(answer)
}

/// The board with its project (fonts, variables, text styles), live or offline.
pub fn board_view(server: &mut Server, board: u64) -> Result<BoardView, String> {
    let view = server.query(&Request::Read { board }, |ws| {
        let view = fc_core::query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
        serde_json::to_value(view).map_err(|error| error.to_string())
    })?;
    serde_json::from_value(view).map_err(|error| format!("unexpected board view: {error}"))
}

/// Families and the styles wanted of each, by lower-case name.
type Wanted = BTreeMap<String, (String, BTreeSet<Style>)>;

fn want(wanted: &mut Wanted, family: &str, style: Style) {
    let family = family.trim();
    if family.is_empty() || family.starts_with('$') || is_bundled(family) {
        return;
    }
    let entry = wanted.entry(family.to_lowercase()).or_insert_with(|| (family.to_owned(), BTreeSet::new()));
    entry.1.insert(style);
}

fn is_bundled(family: &str) -> bool {
    fc_core::text_metrics::BUNDLED_FACES.iter().any(|(bundled, _, _)| bundled.eq_ignore_ascii_case(family))
}

/// The families a tool's arguments name. Read as raw JSON on purpose: the three tools nest text nodes, text styles
/// and variables in different shapes, and only the `font_family` strings (with the `font_weight` beside them)
/// matter here. A `"$name"` family is looked up in the project's string variables; in `variables_set`, a string
/// variable whose value is a known family counts too.
fn families_in_args(args: &Value, view: &BoardView) -> Wanted {
    let mut wanted = Wanted::new();
    collect_font_fields(args, view, &mut wanted, 0);
    if let Some(Value::Array(variables)) = args.get("variables") {
        for variable in variables {
            let mut strings = Vec::new();
            collect_strings(variable.get("value"), &mut strings);
            collect_strings(variable.get("values"), &mut strings);
            for value in strings {
                if is_known_family(value) {
                    want(&mut wanted, value, Style::upright(fc_core::typeface::DEFAULT_WEIGHT));
                }
            }
        }
    }
    wanted
}

/// Deepest JSON nesting walked; design trees are far shallower.
const MAX_JSON_DEPTH: usize = 64;

fn collect_font_fields(value: &Value, view: &BoardView, wanted: &mut Wanted, depth: usize) {
    if depth > MAX_JSON_DEPTH {
        return;
    }
    match value {
        Value::Object(fields) => {
            if let Some(Value::String(family)) = fields.get("font_family") {
                let weight = fields.get("font_weight").and_then(Value::as_u64);
                let weight = weight.and_then(|weight| u16::try_from(weight).ok());
                let style = Style::upright(weight.unwrap_or(fc_core::typeface::DEFAULT_WEIGHT));
                for family in resolve_family(family, view) {
                    want(wanted, &family, style);
                }
            }
            for child in fields.values() {
                collect_font_fields(child, view, wanted, depth + 1);
            }
        }
        Value::Array(list) => list.iter().for_each(|child| collect_font_fields(child, view, wanted, depth + 1)),
        _ => {}
    }
}

fn collect_strings<'a>(value: Option<&'a Value>, strings: &mut Vec<&'a str>) {
    match value {
        Some(Value::String(text)) => strings.push(text),
        Some(Value::Object(fields)) => fields.values().for_each(|child| collect_strings(Some(child), strings)),
        _ => {}
    }
}

/// `family`, or the values of the project's string variable it names (`"$font-display"`).
fn resolve_family(family: &str, view: &BoardView) -> Vec<String> {
    let Some(name) = family.strip_prefix('$') else { return vec![family.to_owned()] };
    let variable = view.project.variables.iter().find(|variable| variable.name == name);
    let values = variable.map(|variable| variable.values.values().collect::<Vec<_>>()).unwrap_or_default();
    values
        .into_iter()
        .filter_map(|value| match value {
            fc_core::variables::VariableValue::Text(text) if !text.starts_with('$') => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Whether `family` is bundled, a Google Fonts family or installed here.
fn is_known_family(family: &str) -> bool {
    is_bundled(family) || catalogue::catalogue().find(family).is_some() || installed::find(family).is_some()
}

/// Every family the board's text labels and the project's text styles use, with their styles.
pub fn families_used(view: &BoardView) -> Wanted {
    let mut wanted = Wanted::new();
    for item in &view.items {
        let ItemKind::Text { .. } = &item.kind else { continue };
        let Some(typeface) = &item.typeface else { continue };
        let Some(family) = &typeface.family else { continue };
        want(&mut wanted, family, Style::new(typeface.weight, typeface.typography.is_italic));
    }
    for style in &view.project.text_styles {
        if let Some(family) = &style.font_family {
            want(&mut wanted, family, Style::upright(style.font_weight));
        }
    }
    wanted
}

/// Families this process won't act on again (by lower-case name): their files couldn't be had (no network, an
/// unknown name), or the project may only name them. So a call doesn't retry a download that can't work, and a
/// named font is reported once.
fn settled() -> &'static Mutex<HashSet<String>> {
    static SETTLED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SETTLED.get_or_init(|| Mutex::new(HashSet::new()))
}

fn ensure_all(server: &mut Server, board: u64, view: &BoardView, wanted: Wanted, report: &mut FontReport) {
    for (key, (family, styles)) in wanted.into_iter().take(MAX_FAMILIES_PER_CALL) {
        let styles: Vec<Style> = styles.into_iter().collect();
        let project_font = view.project.fonts.iter().find(|font| font.family.eq_ignore_ascii_case(&family));
        if let Some(font) = project_font
            && covers(font, &styles)
        {
            register_project_faces(server, font);
            continue;
        }
        let is_settled = settled().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(&key);
        if is_settled {
            continue;
        }
        match ensure(server, board, &family, &styles, report) {
            Ok(Ensured::Copied) => {}
            Ok(Ensured::Named) => {
                settled().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key);
            }
            Err(reason) => {
                settled().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key);
                report.missing.push(NamedFont { family, reason });
            }
        }
    }
}

enum Ensured {
    Copied,
    Named,
}

/// Gets the files of `styles` of `family`, registers them and copies them into the project when it may.
fn ensure(
    server: &mut Server,
    board: u64,
    family: &str,
    styles: &[Style],
    report: &mut FontReport,
) -> Result<Ensured, String> {
    let files = obtain::obtain(family, styles).map_err(|error| error.to_string())?;
    for file in &files.files {
        register_bytes(file.bytes.clone());
    }
    let assets_dir = fc_core::project::assets_dir(server.root());
    let found_family = files.family.clone();
    match obtain::copy_into(&assets_dir, board, files)? {
        Carried::Copied(embed) => {
            let styles = embed.faces.iter().map(|face| Style::new(face.weight, face.is_italic)).collect();
            let source = embed.source.clone();
            server.apply(Command::Project(ProjectCommand::FontEmbed(embed)))?;
            report.carried.push(CarriedFont { family: found_family, source, styles });
            Ok(Ensured::Copied)
        }
        Carried::Named { family, reason } => {
            report.named.push(NamedFont { family, reason });
            Ok(Ensured::Named)
        }
    }
}

/// Whether the project font carries a face for every style in `styles`: the nearest style its source has (Google
/// Fonts or the installed family), or, when neither is known here, any face of the same slant.
fn covers(font: &ProjectFont, styles: &[Style]) -> bool {
    let available: Option<Vec<Style>> = match &font.source {
        FontSource::Library { .. } => catalogue::catalogue().find(&font.family).map(|family| family.styles.clone()),
        FontSource::System => installed::find(&font.family).map(|family| family.styles.clone()),
        FontSource::Uploaded { .. } => return true,
    };
    styles.iter().all(|wanted| {
        let snapped = available.as_deref().and_then(|available| fc_fonts::nearest_style(available, *wanted));
        match snapped {
            Some(snapped) => {
                font.faces.iter().any(|face| face.weight == snapped.weight && face.is_italic == snapped.is_italic)
            }
            None => font.faces.iter().any(|face| face.is_italic == wanted.is_italic),
        }
    })
}

/// Hands the project's copies of `font` to text measurement and the render, once per asset.
fn register_project_faces(server: &Server, font: &ProjectFont) {
    static REGISTERED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let registered = REGISTERED.get_or_init(|| Mutex::new(HashSet::new()));
    let assets_dir = fc_core::project::assets_dir(server.root());
    for face in &font.faces {
        let is_new = registered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(face.asset.clone());
        if !is_new {
            continue;
        }
        match std::fs::read(fc_core::assets::asset_path(&assets_dir, &face.asset)) {
            Ok(bytes) => register_bytes(bytes),
            Err(error) => eprintln!("fonts: the project's copy of {} is missing ({error})", font.family),
        }
    }
}

fn register_bytes(bytes: Vec<u8>) {
    crate::render::add_face(bytes.clone());
    fc_core::text_metrics::register_face(bytes);
}

/// Makes the faces of every family the board uses known to text measurement and the render: the project's copies
/// first, else the installed faces. Called before reads, checks and renders. Downloads nothing.
pub fn register_board(server: &mut Server, board: u64) {
    let Ok(view) = board_view(server, board) else { return };
    for (_, (family, styles)) in families_used(&view) {
        let project_font = view.project.fonts.iter().find(|font| font.family.eq_ignore_ascii_case(&family));
        if let Some(font) = project_font
            && !font.faces.is_empty()
        {
            register_project_faces(server, font);
            continue;
        }
        if fc_core::text_metrics::has_family(&family) {
            continue;
        }
        for style in styles {
            if let Some(face) = installed::face_file(&family, style) {
                register_bytes(face.bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::FontId;
    use fc_core::project_info::FontFace;
    use serde_json::json;

    fn view() -> BoardView {
        let mut view: BoardView = serde_json::from_value(json!({
            "id": 1, "name": "Screens", "kind": "Design", "path": [], "items": [], "links": [], "walls": [],
            "settings": {}, "project": {}, "people": []
        }))
        .unwrap();
        view.project.variables.push(fc_core::variables::Variable {
            name: "font-display".into(),
            kind: fc_core::variables::VariableKind::String,
            values: [("light".to_owned(), fc_core::variables::VariableValue::Text("Lora".into()))].into(),
            collection: None,
        });
        view
    }

    #[test]
    fn the_families_an_apply_names_are_found_with_their_weights_and_variables() {
        let args = json!({"board": 1, "ops": [{"op": "insert", "node": {"type": "frame", "children": [
            {"type": "text", "text": "Hi", "font_family": "Playfair Display", "font_weight": 700},
            {"type": "text", "text": "Hi", "font_family": "$font-display"},
            {"type": "text", "text": "Hi", "font_family": "Inter"}
        ]}}]});
        let wanted = families_in_args(&args, &view());
        let families: Vec<&str> = wanted.values().map(|(family, _)| family.as_str()).collect();
        assert_eq!(families, ["Lora", "Playfair Display"], "Inter is bundled");
        assert!(wanted["playfair display"].1.contains(&Style::upright(700)));
    }

    #[test]
    fn a_string_variable_holding_a_google_family_counts_in_variables_set() {
        let args = json!({"board": 1, "variables": [
            {"name": "font-display", "value": "Fraunces"},
            {"name": "label", "values": {"light": "Hello there"}}
        ]});
        let wanted = families_in_args(&args, &view());
        assert_eq!(wanted.keys().collect::<Vec<_>>(), ["fraunces"]);
    }

    #[test]
    fn deep_or_odd_arguments_do_not_panic() {
        let mut deep = json!({"font_family": "Lora"});
        for _ in 0..200 {
            deep = json!({ "children": [deep] });
        }
        let _ = families_in_args(&deep, &view());
        let odd = json!({"font_family": 5, "font_weight": "bold", "variables": "none"});
        assert!(families_in_args(&odd, &view()).is_empty());
    }

    #[test]
    fn a_google_font_is_covered_by_the_nearest_styles_it_carries() {
        let font = ProjectFont {
            id: FontId(1),
            family: "Playfair Display".into(),
            source: FontSource::google_fonts(),
            weights: vec![400, 700],
            faces: vec![
                FontFace { weight: 400, is_italic: false, asset: "a.ttf".into() },
                FontFace { weight: 700, is_italic: false, asset: "b.ttf".into() },
            ],
        };
        assert!(covers(&font, &[Style::upright(400), Style::upright(700)]));
        assert!(!covers(&font, &[Style::upright(600)]), "Playfair has a 600 of its own");
        assert!(!covers(&font, &[Style::new(400, true)]));
    }
}
