//! Tokens in (H2.9): CSS custom properties become project variables, the reverse of [`super::css::to_css`].
//!
//! A `tokens.css` is read as data, never run, and treated as hostile: the text is capped, blocks nest at most
//! [`MAX_BLOCK_DEPTH`] deep, there are at most [`MAX_BLOCKS`] of them, and every name and value is checked the way
//! `variables_set` checks them. Only custom properties (`--name: value`) are read, from:
//!
//! - the base block (`:root`, `html`, `:host`, `body`, `*`): the collection's first mode;
//! - a theme block: `[data-mode="dark"]`, `[data-theme=dark]`, `:root[data-theme="dark"]`, `.dark`, `html.dark`: a
//!   mode of that name;
//! - `@media (prefers-color-scheme: dark)`, with the base block inside it: a mode of that name. `@layer` and
//!   `@supports` are read through; every other at-rule and every other selector is ignored.
//!
//! A value is typed by what it looks like: a CSS colour (`#fff`, `rgb()`, `hsl()`, a name) is a colour, `16px` and
//! `1rem` (16 px) and a plain number are numbers, `200ms` and `0.2s` are durations, `cubic-bezier()` and
//! `spring()` are easings, `var(--other)` is an alias of `other`, and anything else (a font stack, `calc()`, a
//! quoted string) is a string. A value that doesn't fit the type its variable got from its first mode is left out
//! and reported, not guessed.
//
// ponytail: `em` is read as `rem` (16 px) and slashes in names don't round-trip (`space/md` is written as
// `--space-md`). Add a root size and a name map if designers need either.

use super::{CollectionSpec, MAX_ALIAS_DEPTH, MAX_MODES, MAX_STRING_CHARS, MAX_VARIABLES, Variable, VariableKind};
use super::{VariableSpec, VariableValue, VariablesSet, check_name, modes_of, set_variables};
use crate::color::Color16;
use crate::command::{CommandError, Outcome};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Most bytes of CSS read; a bigger text is refused.
pub const MAX_CSS_BYTES: usize = 256 * 1024;
/// Deepest nesting of blocks (`@media { :root { … } }` is two), and most blocks in one text.
pub const MAX_BLOCK_DEPTH: usize = 4;
pub const MAX_BLOCKS: usize = 512;
/// Most reasons a result lists; `skipped_count` still counts all.
const MAX_REASONS: usize = 50;
/// What `rem` and `em` are in pixels.
const PX_PER_REM: f32 = 16.0;
/// Largest number a value may hold (a guard against `1e308`-sized hostile values).
const MAX_NUMBER: f32 = 10_000_000.0;
/// Selectors that are the page itself.
const ROOTS: [&str; 5] = [":root", "html", ":host", "body", "*"];

/// Adds variables from CSS custom properties (Design: the Variables window's Import CSS; paste a `tokens.css`). The
/// base block (`:root`) is the first mode, a theme block (`[data-mode="dark"]`, `[data-theme=dark]`, `.dark`) or
/// `@media (prefers-color-scheme: dark)` is a mode of that name, added to the collection when it has no such mode.
/// Values are typed by what they look like (colour, `16px` or `1rem` number, `200ms` duration, `cubic-bezier()`
/// easing, `var(--x)` alias, else string); one that doesn't fit is left out and listed in `notes`. A variable with
/// the same name is updated. Nothing is changed when the text can't be read (too big, braces that don't match).
/// Pass any board of the project. The reverse of `variables_css`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CssImport {
    pub board: BoardId,
    /// The CSS text, such as the content of a `tokens.css`. At most 256 KB.
    pub css: String,
    /// The collection to import into (made when the project has none by that name). Default: the project's default
    /// collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
}

/// Imports `import.css` (see [`CssImport`]); the outcome's `notes` say how many variables came in and what was left out.
pub(crate) fn apply(ws: &mut Workspace, import: &CssImport) -> Result<Outcome, CommandError> {
    if ws.board(import.board).is_none() {
        return Err(CommandError(format!("board {} does not exist", import.board)));
    }
    let collection = import.collection.as_deref().map(|name| check_name(name, "collection")).transpose()?;
    let info = ws.project_info(import.board);
    let default_modes = modes_of(&info.variable_modes);
    let found = collection.as_ref().and_then(|name| info.variable_collections.iter().find(|known| known.name == *name));
    let (modes, is_new_collection) = match (&collection, found) {
        (None, _) => (default_modes, false),
        (Some(_), Some(known)) => (known.modes.clone(), false),
        (Some(_), None) => (default_modes.into_iter().take(1).collect(), true),
    };
    let tokens = parse(&import.css, &modes, collection.as_deref(), &info.variables)?;
    if tokens.variables.is_empty() {
        let why = tokens.skipped.join("; ");
        let why = if why.is_empty() { "no `--name: value` in :root or a theme block".to_owned() } else { why };
        return Err(CommandError(format!("no variables to import: {why}")));
    }
    let imported = tokens.variables.len();
    let mut set = VariablesSet { board: import.board, variables: tokens.variables, ..VariablesSet::default() };
    let has_new_modes = tokens.modes != modes;
    match &collection {
        None if has_new_modes => set.modes = Some(tokens.modes.clone()),
        None => {}
        Some(name) if has_new_modes || is_new_collection => {
            set.collections.push(CollectionSpec { name: name.clone(), modes: Some(tokens.modes.clone()) });
        }
        Some(_) => {}
    }
    set_variables(ws, &set)?;
    let left_out = if tokens.skipped_count > 0 { format!(", left out {}", tokens.skipped_count) } else { String::new() };
    let mut notes = vec![format!("imported {imported} variables{left_out}")];
    if has_new_modes {
        notes.push(format!("modes are now {}", tokens.modes.join(", ")));
    }
    notes.extend(tokens.skipped);
    if tokens.skipped_count > MAX_REASONS {
        notes.push(format!("and {} more left out", tokens.skipped_count - MAX_REASONS));
    }
    Ok(Outcome { notes, ..Outcome::default() })
}

/// What a CSS text holds, ready for `variables_set`.
#[derive(Clone, Debug, PartialEq)]
pub struct CssTokens {
    /// The collection's modes after the import: its own, then the ones the CSS added.
    pub modes: Vec<String>,
    pub variables: Vec<VariableSpec>,
    /// Why some custom properties or blocks were left out, at most [`MAX_REASONS`].
    pub skipped: Vec<String>,
    /// Everything left out, listed or not.
    pub skipped_count: usize,
}

/// Reads `css` for the collection `collection` (`None`: the default one), whose modes are `modes` (the first is the
/// base) and that already has `existing` variables. An error means the text is unusable (too big, braces that don't
/// match, nesting too deep); a custom property that can't be used is reported in `skipped` instead.
pub fn parse(
    css: &str,
    modes: &[String],
    collection: Option<&str>,
    existing: &[Variable],
) -> Result<CssTokens, CommandError> {
    let items = Reader::new(css)?.read()?;
    let base = modes.first().cloned().unwrap_or_else(|| "value".to_owned());
    let mut collector = Collector { base, modes: modes.to_vec(), ..Collector::default() };
    collector.walk(&items, None);
    let (variables, typed_skips) = collector.typed(collection, existing);
    let skipped_count = typed_skips.len() + collector.skipped_count;
    let mut skipped = collector.skipped;
    skipped.extend(typed_skips);
    skipped.truncate(MAX_REASONS);
    Ok(CssTokens { modes: collector.modes, variables, skipped, skipped_count })
}

// ------------------------------------------------------------------ reading blocks

/// One thing inside a block: a rule `selector { … }` or a declaration `name: value`.
enum Item {
    Rule { prelude: String, items: Vec<Item> },
    Declaration { name: String, value: String },
}

struct Reader {
    chars: Vec<char>,
    at: usize,
    blocks: usize,
}

impl Reader {
    fn new(css: &str) -> Result<Reader, CommandError> {
        if css.len() > MAX_CSS_BYTES {
            let (size, limit) = (css.len().div_ceil(1024), MAX_CSS_BYTES / 1024);
            return Err(CommandError(format!("the CSS is {size} KB; at most {limit} KB are read")));
        }
        if css.contains('\0') {
            return Err(CommandError("that is not CSS text: it holds a NUL character".into()));
        }
        Ok(Reader { chars: without_comments(css).chars().collect(), at: 0, blocks: 0 })
    }

    fn read(mut self) -> Result<Vec<Item>, CommandError> {
        self.items(0)
    }

    /// The items up to the `}` that closes this block (or the end of the text, at the top level).
    fn items(&mut self, depth: usize) -> Result<Vec<Item>, CommandError> {
        let mut found = Vec::new();
        loop {
            while self.chars.get(self.at).is_some_and(|character| character.is_whitespace()) {
                self.at += 1;
            }
            let Some(&next) = self.chars.get(self.at) else {
                if depth == 0 {
                    return Ok(found);
                }
                return Err(CommandError("a `{` is never closed with `}`".into()));
            };
            if next == '}' {
                if depth == 0 {
                    return Err(CommandError("a `}` has no `{` before it".into()));
                }
                self.at += 1;
                return Ok(found);
            }
            if next == ';' {
                self.at += 1;
                continue;
            }
            let head = self.head();
            if self.chars.get(self.at) == Some(&'{') {
                self.at += 1;
                self.blocks += 1;
                if depth >= MAX_BLOCK_DEPTH {
                    return Err(CommandError(format!("blocks nest more than {MAX_BLOCK_DEPTH} deep")));
                }
                if self.blocks > MAX_BLOCKS {
                    return Err(CommandError(format!("more than {MAX_BLOCKS} blocks")));
                }
                let items = self.items(depth + 1)?;
                found.push(Item::Rule { prelude: head, items });
                continue;
            }
            // A `;`, a `}` (left for the loop to close the block) or the end ends a declaration.
            if self.chars.get(self.at) == Some(&';') {
                self.at += 1;
            }
            if let Some((name, value)) = head.split_once(':') {
                found.push(Item::Declaration { name: name.trim().to_owned(), value: value.trim().to_owned() });
            }
        }
    }

    /// The text up to the next `{`, `;` or `}` that is outside quotes and brackets, trimmed.
    fn head(&mut self) -> String {
        let start = self.at;
        let (mut quote, mut nesting) = (None::<char>, 0usize);
        while let Some(&character) = self.chars.get(self.at) {
            match quote {
                Some(open) => {
                    if character == '\\' {
                        self.at += 1;
                    } else if character == open {
                        quote = None;
                    }
                }
                None => match character {
                    '"' | '\'' => quote = Some(character),
                    '(' | '[' => nesting += 1,
                    ')' | ']' => nesting = nesting.saturating_sub(1),
                    '{' | ';' | '}' if nesting == 0 => break,
                    _ => {}
                },
            }
            self.at += 1;
        }
        let end = self.at.min(self.chars.len());
        self.chars[start..end].iter().collect::<String>().trim().to_owned()
    }
}

/// `css` with its `/* … */` comments cut out; quoted text keeps its slashes. An unterminated comment runs to the end.
fn without_comments(css: &str) -> String {
    let mut text = String::with_capacity(css.len());
    let mut characters = css.chars().peekable();
    let mut quote = None::<char>;
    while let Some(character) = characters.next() {
        if let Some(open) = quote {
            text.push(character);
            if character == '\\' {
                text.extend(characters.next());
            } else if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => {
                quote = Some(character);
                text.push(character);
            }
            '/' if characters.peek() == Some(&'*') => {
                characters.next();
                let mut previous = '\0';
                for inside in characters.by_ref() {
                    if previous == '*' && inside == '/' {
                        break;
                    }
                    previous = inside;
                }
                text.push(' ');
            }
            _ => text.push(character),
        }
    }
    text
}

// ------------------------------------------------------------------ which block is which mode

/// Where a block's declarations go.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    /// The collection's first mode.
    Base,
    Mode(String),
}

/// The targets of a selector list: `:root, .light` is two. Selectors that aren't a page or a theme give none.
fn targets_of(prelude: &str, scheme: Option<&str>) -> Vec<Target> {
    split_selectors(prelude).into_iter().filter_map(|selector| target_of(selector, scheme)).collect()
}

fn target_of(selector: &str, scheme: Option<&str>) -> Option<Target> {
    let selector = selector.trim();
    let after_root = ROOTS.iter().find_map(|root| {
        let rest = selector.strip_prefix(*root)?;
        let continues_a_name = rest.starts_with(|character: char| character.is_ascii_alphanumeric() || "-_".contains(character));
        if continues_a_name { None } else { Some(rest) }
    });
    let has_root = after_root.is_some();
    let rest = after_root.unwrap_or(selector).trim();
    if rest.is_empty() {
        return Some(scheme.map_or(Target::Base, |scheme| Target::Mode(scheme.to_owned())));
    }
    // Without a page selector in front, only names that talk about a theme count (`.dark`, not `.card`).
    let mode = attribute_mode(rest, has_root).or_else(|| class_mode(rest, has_root))?;
    Some(Target::Mode(mode))
}

fn is_theme_word(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["dark", "light", "theme", "mode", "scheme"].iter().any(|word| lower.contains(word))
}

/// `[data-theme="dark"]` → `dark`. Any `data-` attribute after a page selector; one that names a theme without it.
fn attribute_mode(rest: &str, has_root: bool) -> Option<String> {
    let inner = rest.strip_prefix('[')?.strip_suffix(']')?;
    let (name, value) = inner.split_once('=')?;
    let name = name.trim();
    if !name.starts_with("data-") || !(has_root || is_theme_word(name)) {
        return None;
    }
    let value = value.trim().trim_matches(|character| character == '"' || character == '\'');
    if value.is_empty() { None } else { Some(value.to_owned()) }
}

/// `.dark` → `dark`, `.theme-dark` → `dark`, `.dark-mode` → `dark`.
fn class_mode(rest: &str, has_root: bool) -> Option<String> {
    let name = rest.strip_prefix('.')?;
    let is_name = !name.is_empty() && name.chars().all(|character| character.is_ascii_alphanumeric() || "-_".contains(character));
    if !is_name || !(has_root || is_theme_word(name)) {
        return None;
    }
    let name = name.strip_prefix("theme-").unwrap_or(name);
    let name = ["-theme", "-mode", "-scheme"].iter().find_map(|suffix| name.strip_suffix(suffix)).unwrap_or(name);
    if name.is_empty() { None } else { Some(name.to_owned()) }
}

/// The parts of a selector list, split at the commas outside quotes and brackets.
fn split_selectors(prelude: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth, mut quote) = (Vec::new(), 0, 0usize, None::<char>);
    for (at, character) in prelude.char_indices() {
        if let Some(open) = quote {
            if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&prelude[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&prelude[start..]);
    parts
}

/// The scheme of `@media (prefers-color-scheme: dark)`: `dark`, `light`, or `None` for any other query.
fn color_scheme_of(media: &str) -> Option<String> {
    let lower = media.to_ascii_lowercase();
    let after = &lower[lower.find("prefers-color-scheme")? + "prefers-color-scheme".len()..];
    let word: String = after
        .trim_start_matches(|character: char| character == ':' || character.is_whitespace())
        .chars()
        .take_while(|character| character.is_ascii_alphabetic())
        .collect();
    if word.is_empty() { None } else { Some(word) }
}

// ------------------------------------------------------------------ collecting values

/// The raw values found, by variable (first appearance first) and mode.
#[derive(Default)]
struct Collector {
    base: String,
    /// The collection's modes: its own, then the ones the CSS adds.
    modes: Vec<String>,
    values: Vec<(String, BTreeMap<String, String>)>,
    index: HashMap<String, usize>,
    skipped: Vec<String>,
    /// Reasons dropped for the list's cap, plus the ones in `skipped`.
    skipped_count: usize,
}

impl Collector {
    fn skip(&mut self, reason: String) {
        self.skipped_count += 1;
        if self.skipped.len() < MAX_REASONS {
            self.skipped.push(reason);
        }
    }

    fn walk(&mut self, items: &[Item], scheme: Option<&str>) {
        for item in items {
            if let Item::Rule { prelude, items } = item {
                self.rule(prelude, items, scheme);
            }
        }
    }

    fn rule(&mut self, prelude: &str, items: &[Item], scheme: Option<&str>) {
        if let Some(at_rule) = prelude.strip_prefix('@') {
            let name: String = at_rule.chars().take_while(char::is_ascii_alphabetic).collect();
            match name.to_ascii_lowercase().as_str() {
                "media" => {
                    if let Some(found) = color_scheme_of(at_rule) {
                        self.walk(items, Some(&found));
                    }
                }
                "layer" | "supports" => self.walk(items, scheme),
                _ => {}
            }
            return;
        }
        for target in targets_of(prelude, scheme) {
            let mode = match target {
                Target::Base => self.base.clone(),
                Target::Mode(mode) => mode,
            };
            let Some(mode) = self.admit_mode(&mode) else { continue };
            for item in items {
                if let Item::Declaration { name, value } = item
                    && let Some(property) = name.strip_prefix("--")
                {
                    self.insert(&mode, property, value);
                }
            }
        }
    }

    /// The mode's name in this collection (an equal one that differs in case keeps its spelling), added when new.
    /// `None` for a name `variables_set` would refuse, or when the collection has all the modes it can.
    fn admit_mode(&mut self, mode: &str) -> Option<String> {
        if let Some(known) = self.modes.iter().find(|known| known.eq_ignore_ascii_case(mode)) {
            return Some(known.clone());
        }
        let checked = match check_name(mode, "mode") {
            Ok(checked) => checked,
            Err(error) => {
                self.skip(format!("block for mode `{mode}`: {}", error.0));
                return None;
            }
        };
        if self.modes.len() >= MAX_MODES {
            self.skip(format!("block for mode `{checked}`: a collection has at most {MAX_MODES} modes"));
            return None;
        }
        self.modes.push(checked.clone());
        Some(checked)
    }

    fn insert(&mut self, mode: &str, property: &str, value: &str) {
        let name = match check_name(property, "variable") {
            Ok(name) => name,
            Err(error) => return self.skip(format!("--{property}: {}", error.0)),
        };
        let value = value.trim();
        let value = value.strip_suffix("!important").map_or(value, str::trim_end);
        if value.is_empty() {
            return self.skip(format!("--{property}: has no value"));
        }
        if value.chars().count() > MAX_STRING_CHARS {
            return self.skip(format!("--{property}: the value is longer than {MAX_STRING_CHARS} characters"));
        }
        if value.chars().any(char::is_control) {
            return self.skip(format!("--{property}: the value holds control characters"));
        }
        let at = match self.index.get(&name) {
            Some(at) => *at,
            None if self.values.len() >= MAX_VARIABLES => {
                return self.skip(format!("--{property}: a project holds at most {MAX_VARIABLES} variables"));
            }
            None => {
                self.values.push((name.clone(), BTreeMap::new()));
                self.index.insert(name, self.values.len() - 1);
                self.values.len() - 1
            }
        };
        // The last declaration of a mode wins, as in the cascade.
        self.values[at].1.insert(mode.to_owned(), value.to_owned());
    }

    /// The variables the values make, and the reasons some were left out.
    fn typed(&self, collection: Option<&str>, existing: &[Variable]) -> (Vec<VariableSpec>, Vec<String>) {
        let mut skipped = Vec::new();
        // First pass: the kind each variable's own (non-alias) values give it, and the variable it first follows.
        let mut entries: HashMap<&str, Entry> = HashMap::new();
        for (name, per_mode) in &self.values {
            let mut entry = Entry::default();
            for mode in &self.modes {
                match per_mode.get(mode).map(|raw| typed(raw)) {
                    Some(Typed::Alias(target)) => {
                        entry.alias_target.get_or_insert(target);
                    }
                    Some(Typed::Value { kind, .. }) => {
                        entry.kind.get_or_insert(kind);
                    }
                    None => {}
                }
            }
            entries.insert(name.as_str(), entry);
        }
        let mut specs = Vec::new();
        for (name, per_mode) in &self.values {
            let in_collection = existing.iter().find(|known| known.name == *name).map(|known| known.collection.as_deref());
            if let Some(found) = in_collection
                && found != collection
            {
                let place = found.unwrap_or("the default collection");
                skipped.push(format!("--{name}: the project has a variable `{name}` in {place}"));
                continue;
            }
            let entry = &entries[name.as_str()];
            let own_kind = entry.kind.or_else(|| {
                entry.alias_target.as_deref().and_then(|target| kind_of(target, 1, &entries, existing))
            });
            let Some(kind) = own_kind else {
                let target = entry.alias_target.as_deref().unwrap_or_default();
                let why = format!("follows `--{target}`, which the CSS and the project don't define (or the aliases loop)");
                skipped.push(format!("--{name}: {why}"));
                continue;
            };
            let mut values = BTreeMap::new();
            for mode in &self.modes {
                let Some(raw) = per_mode.get(mode) else { continue };
                match value_in_kind(raw, kind, name, &entries, existing) {
                    Ok(value) => {
                        values.insert(mode.clone(), value);
                    }
                    Err(reason) => skipped.push(format!("--{name} in mode `{mode}`: {reason}")),
                }
            }
            if values.is_empty() {
                continue;
            }
            specs.push(VariableSpec {
                name: name.clone(),
                value: None,
                values,
                kind: Some(kind),
                collection: collection.map(str::to_owned),
            });
        }
        (specs, skipped)
    }
}

/// What the first pass learns about a variable.
#[derive(Default)]
struct Entry {
    /// The kind of its first value that isn't an alias.
    kind: Option<VariableKind>,
    /// The variable its first alias value follows.
    alias_target: Option<String>,
}

/// The kind of variable `name`, in the import or the project, following aliases up to `MAX_ALIAS_DEPTH`.
fn kind_of(name: &str, depth: usize, entries: &HashMap<&str, Entry>, existing: &[Variable]) -> Option<VariableKind> {
    if depth > MAX_ALIAS_DEPTH {
        return None;
    }
    match entries.get(name) {
        Some(entry) => entry
            .kind
            .or_else(|| entry.alias_target.as_deref().and_then(|target| kind_of(target, depth + 1, entries, existing))),
        None => existing.iter().find(|known| known.name == name).map(|known| known.kind),
    }
}

/// `raw` as a value of `kind`, or why it isn't one.
fn value_in_kind(
    raw: &str,
    kind: VariableKind,
    name: &str,
    entries: &HashMap<&str, Entry>,
    existing: &[Variable],
) -> Result<VariableValue, String> {
    match typed(raw) {
        Typed::Alias(target) => {
            if target == name {
                return Err("it follows itself".into());
            }
            match kind_of(&target, 1, entries, existing) {
                Some(found) if found == kind => Ok(VariableValue::Text(format!("${target}"))),
                Some(found) => Err(format!("follows `--{target}`, a {found:?} (this is a {kind:?})")),
                None => Err(format!("follows `--{target}`, which the CSS and the project don't define")),
            }
        }
        Typed::Value { kind: found, value, .. } if found == kind => Ok(value),
        Typed::Value { text, .. } if kind == VariableKind::String => Ok(VariableValue::Text(text)),
        Typed::Value { kind: found, .. } => Err(format!("`{raw}` is a {found:?}, not a {kind:?} like the first mode")),
    }
}

// ------------------------------------------------------------------ typing one value

enum Typed {
    /// `var(--other)`.
    Alias(String),
    Value {
        kind: VariableKind,
        value: VariableValue,
        /// The value as text without its quotes: what a string variable keeps.
        text: String,
    },
}

fn typed(raw: &str) -> Typed {
    let raw = raw.trim();
    if let Some(target) = alias_target(raw) {
        return Typed::Alias(target);
    }
    let text = unquoted(raw);
    let value = |kind: VariableKind, value: VariableValue| Typed::Value { kind, value, text: text.clone() };
    if let Some(color) = crate::color::css::parse(raw) {
        return value(VariableKind::Color, VariableValue::Text(Color16::from(color).to_hex()));
    }
    if let Some((number, unit)) = number_and_unit(raw) {
        match unit {
            "" | "px" => return value(VariableKind::Number, VariableValue::Number(number)),
            "rem" | "em" => return value(VariableKind::Number, VariableValue::Number(number * PX_PER_REM)),
            "ms" | "s" => {
                let duration_ms = if unit == "s" { number * 1_000.0 } else { number };
                if (0.0..=crate::motion::timing::MAX_DURATION_VALUE_MS).contains(&duration_ms) {
                    return value(VariableKind::Duration, VariableValue::Number(duration_ms));
                }
            }
            _ => {}
        }
    }
    let is_curve = raw.starts_with("cubic-bezier(") || raw.starts_with("spring(");
    if is_curve && crate::motion::timing::parse_easing(raw).is_ok() {
        return value(VariableKind::Easing, VariableValue::Text(raw.to_owned()));
    }
    let string = VariableValue::Text(text.clone());
    value(VariableKind::String, string)
}

/// `var(--brand)` and `var(--brand, #fff)` (the fallback is dropped) → `brand`. Anything longer isn't an alias.
fn alias_target(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix("var(")?.strip_suffix(')')?;
    let property = inner.split(',').next()?.trim().strip_prefix("--")?;
    let is_plain = !property.is_empty() && property.chars().all(|character| character.is_ascii_alphanumeric() || "-_".contains(character));
    if !is_plain {
        return None;
    }
    check_name(property, "variable").ok()
}

/// A leading number and what follows it: `16px` → `(16, "px")`, `-0.5` → `(-0.5, "")`. `None` for text that doesn't
/// start with a number, or a number that isn't finite or is beyond [`MAX_NUMBER`].
fn number_and_unit(raw: &str) -> Option<(f32, &str)> {
    let is_digit_end = |(at, character): (usize, char)| {
        let is_sign = at == 0 && (character == '-' || character == '+');
        !(character.is_ascii_digit() || character == '.' || is_sign)
    };
    let end = raw.char_indices().find(|pair| is_digit_end(*pair)).map_or(raw.len(), |(at, _)| at);
    let (digits, unit) = raw.split_at(end);
    let number: f32 = digits.parse().ok()?;
    if number.is_finite() && number.abs() <= MAX_NUMBER { Some((number, unit.trim())) } else { None }
}

/// `"Inter"` → `Inter`; text that isn't wrapped in matching quotes stays as it is.
fn unquoted(raw: &str) -> String {
    for quote in ['"', '\''] {
        if let Some(inner) = raw.strip_prefix(quote).and_then(|rest| rest.strip_suffix(quote)) {
            return inner.replace(&format!("\\{quote}"), &quote.to_string()).replace("\\\\", "\\");
        }
    }
    raw.to_owned()
}
