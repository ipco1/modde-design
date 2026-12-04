//! Variables in from CSS custom properties (`css_import.rs`) and duplicated variables.

use super::*;
use crate::author::Author;
use crate::command::{self, Command};

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn run(ws: &mut Workspace, cmd: VariablesCommand) -> Result<Outcome, CommandError> {
    command::apply(ws, &Command::Variables(cmd), &stamp())
}

fn import(ws: &mut Workspace, board: BoardId, css: &str) -> Result<Outcome, CommandError> {
    run(ws, VariablesCommand::ImportCss(CssImport { board, css: css.into(), collection: None }))
}

fn text(value: &str) -> VariableValue {
    VariableValue::Text(value.into())
}

fn spec(name: &str, kind: VariableKind, values: &[(&str, VariableValue)]) -> VariableSpec {
    let values = values.iter().map(|(mode, value)| ((*mode).to_owned(), value.clone())).collect();
    VariableSpec { name: name.into(), values, kind: Some(kind), ..VariableSpec::default() }
}

fn variable<'a>(palette: &'a Palette, name: &str) -> &'a Variable {
    palette.variables.get(name).unwrap_or_else(|| panic!("no variable {name}"))
}

fn light(palette: &Palette, name: &str) -> VariableValue {
    variable(palette, name).values["light"].clone()
}

#[test]
fn what_variables_css_writes_comes_back_as_the_same_variables() {
    let mut ws = Workspace::default();
    let source = ws.add_project("Source");
    let specs = vec![
        spec("surface", VariableKind::Color, &[("light", text("#FFFFFF")), ("dark", text("#18181B"))]),
        spec("line", VariableKind::Color, &[("light", text("#CCCCCC")), ("dark", text("#CCCCCC"))]),
        spec("space-md", VariableKind::Number, &[("light", VariableValue::Number(16.0)), ("dark", VariableValue::Number(16.0))]),
        spec("opacity-muted", VariableKind::Number, &[("light", VariableValue::Number(0.6)), ("dark", VariableValue::Number(0.6))]),
        spec("font-sans", VariableKind::String, &[("light", text("Inter, sans-serif")), ("dark", text("Inter, sans-serif"))]),
        spec("fast", VariableKind::Duration, &[("light", VariableValue::Number(200.0)), ("dark", VariableValue::Number(200.0))]),
        spec("link", VariableKind::Color, &[("light", text("$surface")), ("dark", text("$surface"))]),
    ];
    run(&mut ws, VariablesCommand::Set(VariablesSet { board: source, variables: specs, ..Default::default() })).unwrap();
    let before = Palette::of(&ws, source);
    let css = css::to_css(&before, &[]).unwrap();

    let target = ws.add_project("Target");
    let outcome = import(&mut ws, target, &css).unwrap();
    assert_eq!(outcome.notes[0], "imported 7 variables", "{:?}", outcome.notes);
    let after = Palette::of(&ws, target);
    assert_eq!(after.variables.len(), before.variables.len());
    for (name, original) in &before.variables {
        let copy = variable(&after, name);
        assert_eq!(copy.kind, original.kind, "{name}");
        for mode in ["light", "dark"] {
            assert_eq!(copy.value_in(mode, &after.modes), original.value_in(mode, &before.modes), "{name} in {mode}");
        }
    }
}

#[test]
fn theme_blocks_and_color_scheme_queries_fill_the_modes() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let css = ":root { --bg: #fff; --fg: #111 }\n\
               [data-theme=\"dark\"] { --bg: #000 }\n\
               @media (prefers-color-scheme: dark) { :root { --fg: #EEE } }\n\
               .card { --ignored: 1 }";
    import(&mut ws, board, css).unwrap();
    let palette = Palette::of(&ws, board);
    assert_eq!(palette.modes, ["light", "dark"], "the CSS used the project's modes, so none was added");
    assert_eq!(variable(&palette, "bg").values["dark"], text("#000000"));
    assert_eq!(variable(&palette, "fg").values["dark"], text("#EEEEEE"));
    assert_eq!(light(&palette, "bg"), text("#FFFFFF"));
    assert!(!palette.variables.contains_key("ignored"), "only the page and theme blocks are tokens");
}

#[test]
fn a_theme_the_project_lacks_becomes_a_new_mode_and_a_class_names_a_theme() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let css = ":root { --bg: #fff } html.sepia { --bg: #F4ECD8 } .theme-night { --bg: #001 }";
    let outcome = import(&mut ws, board, css).unwrap();
    let palette = Palette::of(&ws, board);
    assert_eq!(palette.modes, ["light", "dark", "sepia", "night"]);
    assert_eq!(variable(&palette, "bg").values["sepia"], text("#F4ECD8"));
    assert_eq!(variable(&palette, "bg").values["night"], text("#000011"));
    assert!(outcome.notes.iter().any(|note| note.contains("modes are now")), "{:?}", outcome.notes);
}

#[test]
fn values_are_typed_by_what_they_look_like() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let css = ":root {\n  --brand: hsl(24 98% 49%);\n  --radius: 0.5rem; --gap: 12px; --z: 10;\n  --fast: 0.2s; --slow: 400ms;\n  --ease: cubic-bezier(0.2, 0, 0, 1);\n  --font: \"Inter\", sans-serif; --label: \"a;b}c\";\n  --pct: 50%; --calc: calc(1px + 2px);\n  --brand-2: var(--brand, red);\n}";
    import(&mut ws, board, css).unwrap();
    let palette = Palette::of(&ws, board);
    let kind = |name: &str| variable(&palette, name).kind;
    assert_eq!(kind("brand"), VariableKind::Color);
    assert_eq!(light(&palette, "radius"), VariableValue::Number(8.0));
    assert_eq!(light(&palette, "gap"), VariableValue::Number(12.0));
    assert_eq!(light(&palette, "z"), VariableValue::Number(10.0));
    assert_eq!((kind("fast"), light(&palette, "fast")), (VariableKind::Duration, VariableValue::Number(200.0)));
    assert_eq!(light(&palette, "slow"), VariableValue::Number(400.0));
    assert_eq!(kind("ease"), VariableKind::Easing);
    assert_eq!((kind("font"), light(&palette, "font")), (VariableKind::String, text("\"Inter\", sans-serif")));
    assert_eq!(light(&palette, "label"), text("a;b}c"), "a quoted `;` and `}}` stay in the value");
    assert_eq!(kind("pct"), VariableKind::String);
    assert_eq!(kind("calc"), VariableKind::String);
    assert_eq!((kind("brand-2"), light(&palette, "brand-2")), (VariableKind::Color, text("$brand")));
}

#[test]
fn comments_are_cut_and_a_later_declaration_wins() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    import(&mut ws, board, "/* --gone: 1 */ :root { --a: 1px; /* x */ --a: 2px; --b: 3px /* no semicolon */ }").unwrap();
    let palette = Palette::of(&ws, board);
    assert_eq!(light(&palette, "a"), VariableValue::Number(2.0));
    assert_eq!(light(&palette, "b"), VariableValue::Number(3.0));
    assert!(!palette.variables.contains_key("gone"));
}

#[test]
fn what_cannot_be_used_is_left_out_and_listed() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let long = "x".repeat(MAX_STRING_CHARS + 1);
    let css = format!(
        ":root {{ --ok: #fff; --two words: 1px; --lonely: var(--nowhere); --loop: var(--loop); --long: {long}; \
         --empty: ; }} [data-theme=dark] {{ --ok: 12px }}"
    );
    let outcome = import(&mut ws, board, &css).unwrap();
    let palette = Palette::of(&ws, board);
    assert_eq!(palette.variables.len(), 1, "only `ok` is usable");
    assert!(!variable(&palette, "ok").values.contains_key("dark"), "a number in dark can't join a colour");
    let notes = outcome.notes.join("\n");
    for expected in ["--lonely", "--loop", "--long", "--empty", "--ok in mode `dark`"] {
        assert!(notes.contains(expected), "{expected} missing from:\n{notes}");
    }
}

#[test]
fn an_alias_to_a_variable_the_project_has_is_kept() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let brand = spec("brand", VariableKind::Color, &[("light", text("#F25B02")), ("dark", text("#F25B02"))]);
    run(&mut ws, VariablesCommand::Set(VariablesSet { board, variables: vec![brand], ..Default::default() })).unwrap();
    import(&mut ws, board, ":root { --accent: var(--brand) }").unwrap();
    let palette = Palette::of(&ws, board);
    assert_eq!(light(&palette, "accent"), text("$brand"));
    assert_eq!(palette.color("accent", "light"), Some(Rgba::rgb(0xF2, 0x5B, 0x02)));
}

#[test]
fn a_collection_is_made_with_the_modes_of_the_css() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let css = ":root { --bg: #fff } [data-mode=dark] { --bg: #000 }";
    let request = CssImport { board, css: css.into(), collection: Some("Semantic".into()) };
    run(&mut ws, VariablesCommand::ImportCss(request)).unwrap();
    let palette = Palette::of(&ws, board);
    assert_eq!(palette.collections["Semantic"], ["light", "dark"]);
    assert_eq!(variable(&palette, "bg").collection.as_deref(), Some("Semantic"));
    // Importing the same name into the default collection is refused for that variable, not moved.
    let again = import_into_default(&mut ws, board);
    assert!(again.is_err(), "nothing left to import");
}

fn import_into_default(ws: &mut Workspace, board: BoardId) -> Result<Outcome, CommandError> {
    import(ws, board, ":root { --bg: #123456 }")
}

#[test]
fn hostile_text_is_refused_and_changes_nothing() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let too_big = format!(":root {{ --a: {} }}", "x".repeat(css_import::MAX_CSS_BYTES));
    let deep = ":root { ".repeat(css_import::MAX_BLOCK_DEPTH + 1);
    let many = ":root { --a: 1px }\n".repeat(css_import::MAX_BLOCKS + 1);
    let cases = [
        (too_big, "KB"),
        (":root { --a: 1px".to_owned(), "never closed"),
        (":root { --a: 1px } }".to_owned(), "no `{`"),
        (":root { --a: \u{0} }".to_owned(), "NUL"),
        (deep, "nest"),
        (many, "blocks"),
        ("body { color: red }".to_owned(), "no variables to import"),
        (String::new(), "no variables to import"),
    ];
    for (css, expected) in cases {
        let error = import(&mut ws, board, &css).unwrap_err();
        assert!(error.0.contains(expected), "{expected}: {error}");
    }
    assert!(ws.project_info(board).variables.is_empty());
}

#[test]
fn a_loop_of_aliases_refuses_the_whole_import() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let css = ":root { --a: #fff; --b: var(--a) } [data-theme=dark] { --a: var(--b) }";
    let error = import(&mut ws, board, css).unwrap_err();
    assert!(error.0.contains("loop"), "{error}");
    assert!(ws.project_info(board).variables.is_empty());
}

#[test]
fn importing_a_name_again_updates_its_value() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    import(&mut ws, board, ":root { --bg: #112233 }").unwrap();
    import(&mut ws, board, ":root { --bg: #445566 }").unwrap();
    assert_eq!(Palette::of(&ws, board).color("bg", "light"), Some(Rgba::rgb(0x44, 0x55, 0x66)));
}

// ------------------------------------------------------------------ duplicate

fn duplicate(board: BoardId, names: &[&str], to: Option<&str>) -> VariablesCommand {
    let names = names.iter().map(|name| (*name).to_owned()).collect();
    VariablesCommand::Duplicate(VariableDuplicate { board, names, to: to.map(str::to_owned) })
}

fn project_with_surface() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let surface = spec("surface", VariableKind::Color, &[("light", text("#FFFFFF")), ("dark", text("#18181B"))]);
    let link = spec("link", VariableKind::Color, &[("light", text("$surface")), ("dark", text("$surface"))]);
    let gap = VariableSpec { name: "gap".into(), value: Some(VariableValue::Number(8.0)), ..Default::default() };
    let set = VariablesSet { board, variables: vec![surface, link, gap], ..Default::default() };
    run(&mut ws, VariablesCommand::Set(set)).unwrap();
    (ws, board)
}

fn names(ws: &Workspace, board: BoardId) -> Vec<String> {
    ws.project_info(board).variables.iter().map(|variable| variable.name.clone()).collect()
}

#[test]
fn a_duplicate_has_the_values_of_every_mode_and_sits_after_the_original() {
    let (mut ws, board) = project_with_surface();
    let outcome = run(&mut ws, duplicate(board, &["surface"], None)).unwrap();
    assert_eq!(outcome.notes, ["`surface` copied as `surface-copy`"]);
    assert_eq!(names(&ws, board), ["surface", "surface-copy", "link", "gap"]);
    let palette = Palette::of(&ws, board);
    assert_eq!(variable(&palette, "surface-copy").values, variable(&palette, "surface").values);
    assert_eq!(variable(&palette, "surface-copy").kind, VariableKind::Color);
    let again = run(&mut ws, duplicate(board, &["$surface"], None)).unwrap();
    assert_eq!(again.notes, ["`surface` copied as `surface-copy-2`"]);
}

#[test]
fn several_variables_are_copied_in_one_step_and_an_alias_keeps_its_target() {
    let (mut ws, board) = project_with_surface();
    run(&mut ws, duplicate(board, &["link", "gap"], None)).unwrap();
    assert_eq!(names(&ws, board), ["surface", "link", "link-copy", "gap", "gap-copy"]);
    assert_eq!(light(&Palette::of(&ws, board), "link-copy"), text("$surface"));
}

#[test]
fn a_duplicate_can_be_named_and_a_bad_request_changes_nothing() {
    let (mut ws, board) = project_with_surface();
    run(&mut ws, duplicate(board, &["gap"], Some("space/md"))).unwrap();
    assert_eq!(names(&ws, board), ["surface", "link", "gap", "space/md"]);
    for (request, expected) in [
        (duplicate(board, &["gap"], Some("surface")), "exists already"),
        (duplicate(board, &["gap"], Some("two words")), "name has"),
        (duplicate(board, &["gap", "link"], Some("x")), "one variable"),
        (duplicate(board, &[], None), "name the variables"),
        (duplicate(board, &["surfce"], None), "no variable `$surfce`"),
        (duplicate(board, &["gap", "surfce"], None), "no variable"),
    ] {
        let error = run(&mut ws, request).unwrap_err();
        assert!(error.0.contains(expected), "{expected}: {error}");
    }
    assert_eq!(names(&ws, board), ["surface", "link", "gap", "space/md"]);
}

#[test]
fn a_copy_of_a_long_name_stays_a_valid_name() {
    let long = "n".repeat(MAX_NAME_CHARS);
    let variables = vec![Variable { name: long.clone(), kind: VariableKind::Number, values: BTreeMap::new(), collection: None }];
    let copy = duplicate_name(&variables, &long);
    assert_eq!(copy.chars().count(), MAX_NAME_CHARS);
    assert!(copy.ends_with("-copy") && check_name(&copy, "variable").is_ok());
}
