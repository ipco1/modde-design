//! The agent-first Design tools: build with `design_apply` (many node edits, one undo step), look without a
//! picture with `design_read` and `design_check`, look with one with `design_render` (a PNG as an MCP image),
//! and find icons and tokens with `icon_search` and `variables_*`. `design_guide` explains the workflow.
//!
//! Nodes, relative positions and problems come from `fc_core::design_tree`; reads work live (the app's board) and
//! offline (the project on disk) alike.

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::command::{Command, Outcome};
use fc_core::design_tree::{self, DesignApply, DesignCommand, DesignMove, DesignRead, Node, Problem};
use fc_core::query::BoardView;
use fc_core::remote::Request;
use fc_core::variables::{
    CssImport, FontReplace, Variable, VariableDuplicate, VariableFromColor, VariableModeSet, VariablesCommand,
    VariablesSet,
};
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Scale of a render without one: one pixel per world unit (CSS pixel).
const DEFAULT_RENDER_SCALE: f32 = 1.0;
/// Icons `icon_search` returns without a limit.
const DEFAULT_ICON_RESULTS: usize = 20;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "design_apply",
            desc: Desc::Schema("Builds and changes a design in one call."),
            schema: || schemars::schema_for!(DesignApply),
            run: design_apply,
        },
        kind_tool!("design_move", Design, DesignCommand::Move, DesignMove),
        Tool {
            name: "design_read",
            desc: Desc::Schema("Reads a design space as a tree of nodes."),
            schema: || schemars::schema_for!(DesignRead),
            run: design_read,
        },
        Tool {
            name: "design_check",
            desc: Desc::Schema("Lists what looks wrong in a design."),
            schema: || schemars::schema_for!(DesignCheck),
            run: design_check,
        },
        Tool {
            name: "component_instances",
            desc: Desc::Schema("Lists every instance of a component."),
            schema: || schemars::schema_for!(ComponentInstances),
            run: component_instances,
        },
        Tool {
            name: "design_render",
            desc: Desc::Schema("Renders nodes to a PNG image."),
            schema: || schemars::schema_for!(DesignRender),
            run: design_render,
        },
        Tool {
            name: "design_guide",
            desc: Desc::Hand(
                "Explains how to build a screen with the Design tools: design_apply with nested nodes and auto \
                 layout, variables for colours, icons, then design_check and design_render. Read it once first.",
            ),
            schema: || schemars::schema_for!(super::NoArgs),
            run: |_, _| Ok(json!({ "guide": GUIDE })),
        },
        Tool {
            name: "icon_search",
            desc: Desc::Schema("Finds Phosphor icons by name."),
            schema: || schemars::schema_for!(IconSearch),
            run: icon_search,
        },
        kind_tool!("variables_set", Variables, VariablesCommand::Set, VariablesSet),
        kind_tool!("variables_mode_set", Variables, VariablesCommand::ModeSet, VariableModeSet),
        kind_tool!("variables_replace_font", Variables, VariablesCommand::ReplaceFont, FontReplace),
        kind_tool!("variables_from_color", Variables, VariablesCommand::FromColor, VariableFromColor),
        kind_tool!("variables_duplicate", Variables, VariablesCommand::Duplicate, VariableDuplicate),
        kind_tool!("variables_import_css", Variables, VariablesCommand::ImportCss, CssImport),
        Tool {
            name: "variables_css",
            desc: Desc::Schema("Writes variables as CSS custom properties."),
            schema: || schemars::schema_for!(VariablesCss),
            run: variables_css,
        },
        Tool {
            name: "moodboard_read",
            desc: Desc::Schema("Reads a board's colours, images and fonts."),
            schema: || schemars::schema_for!(fc_core::moodboard::MoodboardRead),
            run: moodboard_read,
        },
        Tool {
            name: "variables_read",
            desc: Desc::Schema("Reads the project's variables and modes."),
            schema: || schemars::schema_for!(VariablesRead),
            run: variables_read,
        },
    ]
}

/// MCP tool name of a design command.
pub(super) fn design_tool_name(cmd: &DesignCommand) -> &'static str {
    match cmd {
        DesignCommand::Apply(_) => "design_apply",
        DesignCommand::Move(_) => "design_move",
    }
}

/// MCP tool name of a variables command.
pub(super) fn variables_tool_name(cmd: &VariablesCommand) -> &'static str {
    match cmd {
        VariablesCommand::Set(_) => "variables_set",
        VariablesCommand::ModeSet(_) => "variables_mode_set",
        VariablesCommand::ReplaceFont(_) => "variables_replace_font",
        VariablesCommand::FromColor(_) => "variables_from_color",
        VariablesCommand::Duplicate(_) => "variables_duplicate",
        VariablesCommand::ImportCss(_) => "variables_import_css",
    }
}

// ------------------------------------------------------------------ design_apply

/// What `design_apply` answers: the outcome, the named nodes as `design_read` shows them (measured text sizes
/// included) and the problems in the trees the call touched.
#[derive(Serialize)]
struct Applied {
    #[serde(flatten)]
    outcome: Outcome,
    nodes: Vec<Node>,
    problems: Vec<Problem>,
}

fn design_apply(server: &mut Server, args: Value) -> Result<Value, String> {
    let apply = parse::<DesignApply>(args)?;
    let board = apply.board;
    let command = DesignCommand::Apply(apply);
    let changed = command.items();
    let outcome = server.apply(Command::Design(command))?;
    crate::fonts::register_board(server, board);
    let (doc, _) = server.board_doc(board)?;
    let named: Vec<Id> = outcome.names.values().copied().collect();
    let read = DesignRead { board, ids: Some(named.clone()), depth: Some(0), problems: Some(false), ..Default::default() };
    let nodes = design_tree::read(&doc, &read)?.nodes;
    // The trees the call made, and the nodes it changed (a mode switch on a screen checks the whole screen).
    let mut roots = roots_of(&doc, &outcome.items);
    roots.extend(changed.into_iter().filter(|id| doc.item(*id).is_some()));
    let problems = design_tree::check::problems(&doc, Some(&roots));
    to_json(Applied { outcome, nodes, problems })
}

/// The created items that aren't inside another created item.
fn roots_of(doc: &fc_core::Document, created: &[Id]) -> Vec<Id> {
    created
        .iter()
        .copied()
        .filter(|id| {
            let parent = doc.item(*id).and_then(design_tree::tree_parent);
            parent.is_none_or(|parent| !created.contains(&parent))
        })
        .collect()
}

// ------------------------------------------------------------------ reads

fn design_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<DesignRead>(args)?;
    crate::fonts::register_board(server, read.board);
    let (doc, _) = server.board_doc(read.board)?;
    to_json(design_tree::read(&doc, &read)?)
}

/// Finds problems in a design without a picture (Design: the warnings in the layers panel): text that overflows
/// its box, nodes clipped by their frame or outside their parent, siblings placed by hand that partly overlap,
/// missing fonts and icons, and text below WCAG AA contrast. Run it after `design_apply`; fix, then
/// `design_render` to look.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignCheck {
    pub board: BoardId,
    /// Check these nodes and what is inside them. Default: the whole board.
    #[serde(default)]
    pub ids: Option<Vec<Id>>,
}

#[derive(Serialize)]
struct Checked {
    problem_count: usize,
    problems: Vec<Problem>,
}

fn design_check(server: &mut Server, args: Value) -> Result<Value, String> {
    let check = parse::<DesignCheck>(args)?;
    crate::fonts::register_board(server, check.board);
    let (doc, _) = server.board_doc(check.board)?;
    if let Some(missing) = check.ids.iter().flatten().find(|id| doc.item(**id).is_none()) {
        return Err(format!("node {missing} does not exist on this board"));
    }
    let problems = design_tree::check::problems(&doc, check.ids.as_deref());
    to_json(Checked { problem_count: problems.len(), problems })
}

// ------------------------------------------------------------------ component_instances

/// Lists every instance of a component (Design: "Select all instances" in the context menu of a main or an
/// instance). Pass the main, its component set (the instances of any variant) or one of its instances. Nothing on
/// the board changes; follow with `selection_set` to select them in the app.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentInstances {
    pub board: BoardId,
    /// A main component, a component set, or an instance.
    pub node: Id,
}

#[derive(Serialize)]
struct InstancesOf {
    /// The main (or set) whose instances these are.
    component: Id,
    instance_count: usize,
    instances: Vec<Id>,
}

fn component_instances(server: &mut Server, args: Value) -> Result<Value, String> {
    let request = parse::<ComponentInstances>(args)?;
    let (doc, _) = server.board_doc(request.board)?;
    let Some(item) = doc.item(request.node) else {
        return Err(format!("node {} does not exist on this board", request.node));
    };
    let component = match fc_core::components::instance(item) {
        Some(instance) => instance.main,
        None if matches!(&item.component, Some(fc_core::components::ComponentRole::Main(_) | fc_core::components::ComponentRole::Set(_))) => item.id,
        None => return Err(format!("node {} is not a component, a component set or an instance", request.node)),
    };
    let instances = fc_core::components::instances_of(&doc, component);
    to_json(InstancesOf { component, instance_count: instances.len(), instances })
}

// ------------------------------------------------------------------ design_render

/// Renders nodes as a PNG image you can look at (Design: export as PNG): a frame with what is inside it, several
/// nodes, or every top-level node. Text uses the installed fonts and the bundled Inter. Returns the image as an MCP
/// image block, plus its size and the problems `design_check` finds in those nodes; `save_to` also writes the file.
/// Nothing on the board changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignRender {
    pub board: BoardId,
    /// The nodes to render, such as one frame. Default: every top-level node of the board.
    #[serde(default)]
    pub items: Option<Vec<Id>>,
    /// Pixels per world unit, 0.05–4. Default 1. Large renders are scaled down to at most 4096 × 4096 pixels.
    #[serde(default)]
    pub scale: Option<f32>,
    /// Also write the PNG to this absolute path (ending in `.png`).
    #[serde(default)]
    pub save_to: Option<String>,
}

#[derive(Serialize)]
struct Rendered {
    width: u32,
    height: u32,
    scale: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved_to: Option<String>,
    skipped: Vec<fc_core::export::svg::SkippedItem>,
    /// What `design_check` finds in the rendered nodes, so one call looks and checks.
    problem_count: usize,
    problems: Vec<Problem>,
    /// Turned into an MCP image block by `tool_result`.
    #[serde(rename = "_mcp_image")]
    image: crate::McpImage,
}

fn design_render(server: &mut Server, args: Value) -> Result<Value, String> {
    let render = parse::<DesignRender>(args)?;
    let save_to = render.save_to.as_deref().map(check_png_path).transpose()?;
    crate::fonts::register_board(server, render.board);
    let (doc, _) = server.board_doc(render.board)?;
    let items = match render.items {
        Some(items) => items,
        None => doc
            .items
            .iter()
            .filter(|item| {
                item.parent.is_none()
                    && design_tree::tree_parent(item).is_none()
                    && !matches!(&item.kind, fc_core::ItemKind::Frame(frame) if frame.role == fc_core::kinds::frame::FrameRole::Slice)
            })
            .map(|item| item.id)
            .collect(),
    };
    let assets_dir = fc_core::project::assets_dir(server.root());
    let scale = render.scale.unwrap_or(DEFAULT_RENDER_SCALE);
    let (png, skipped) = fc_render::raster::design_png(&doc, &items, &assets_dir, scale)?;
    if let Some(path) = &save_to {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|error| format!("can't create {}: {error}", folder.display()))?;
        }
        std::fs::write(path, &png.bytes).map_err(|error| format!("can't write {}: {error}", path.display()))?;
    }
    let problems = design_tree::check::problems(&doc, Some(&items));
    to_json(Rendered {
        problem_count: problems.len(),
        problems,
        width: png.width,
        height: png.height,
        scale: png.scale,
        saved_to: save_to.map(|path| path.display().to_string()),
        skipped,
        image: crate::McpImage { data: crate::base64::encode(&png.bytes), mime_type: "image/png".into() },
    })
}

pub(super) fn check_png_path(path: &str) -> Result<std::path::PathBuf, String> {
    let path = crate::media::expand_tilde(path);
    if !path.is_absolute() {
        return Err("save_to must be an absolute path".into());
    }
    let is_png = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !is_png {
        return Err("save_to must end in .png".into());
    }
    Ok(path)
}

// ------------------------------------------------------------------ icons and variables

/// Finds Phosphor regular icons (the only icon set; owner rule) by slug, common UI words (`search`, `settings`)
/// and near misses. Use a result as an icon node's `icon`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct IconSearch {
    /// Words of the icon: `user`, `caret down`, `chart`.
    pub query: String,
    /// At most this many (1–100). Default 20.
    #[serde(default)]
    pub limit: Option<usize>,
}

fn icon_search(_server: &mut Server, args: Value) -> Result<Value, String> {
    let search = parse::<IconSearch>(args)?;
    let icons = fc_core::kinds::icon::search(&search.query, search.limit.unwrap_or(DEFAULT_ICON_RESULTS));
    Ok(json!({ "library": "phosphor", "icons": icons }))
}

/// Reads the project's variables (tokens), collections, modes and text styles, and the mode the board uses.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariablesRead {
    /// Any board of the project.
    pub board: BoardId,
}

#[derive(Serialize)]
struct VariablesView {
    modes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    board_mode: Option<String>,
    variables: BTreeMap<String, Variable>,
    /// Collections besides the default one, with their modes (the first is each one's default).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    collections: Vec<fc_core::variables::VariableCollection>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    text_styles: Vec<fc_core::variables::TextStyle>,
}

/// "Copy as CSS" in the Variables window: the variables as CSS custom properties, the first mode in `:root` and the
/// others in `[data-mode="…"]`. Nothing on the board changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariablesCss {
    /// Any board of the project.
    pub board: BoardId,
    /// The variables to write, by name (with or without `$`). Default: every variable.
    #[serde(default)]
    pub names: Vec<String>,
}

fn variables_css(server: &mut Server, args: Value) -> Result<Value, String> {
    let request = parse::<VariablesCss>(args)?;
    let board = request.board;
    let view = server.query(&Request::Read { board }, |ws| {
        let view = fc_core::query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
        to_json(view)
    })?;
    let view: BoardView = serde_json::from_value(view).map_err(|error| format!("unexpected board view: {error}"))?;
    let palette = fc_core::variables::Palette::from_info(&view.project, view.settings.variable_mode);
    let css = fc_core::variables::css::to_css(&palette, &request.names).map_err(|error| error.0)?;
    Ok(json!({ "css": css }))
}

fn variables_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<VariablesRead>(args)?;
    let board = read.board;
    let view = server.query(&Request::Read { board }, |ws| {
        let view = fc_core::query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
        to_json(view)
    })?;
    let view: BoardView = serde_json::from_value(view).map_err(|error| format!("unexpected board view: {error}"))?;
    let variables = view.project.variables.into_iter().map(|variable| (variable.name.clone(), variable)).collect();
    to_json(VariablesView {
        modes: fc_core::variables::modes_of(&view.project.variable_modes),
        board_mode: view.settings.variable_mode,
        variables,
        collections: view.project.variable_collections,
        text_styles: view.project.text_styles,
    })
}

/// A mood board's colours, images and fonts (`fc_core::moodboard`), from any board, live or offline.
fn moodboard_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<fc_core::moodboard::MoodboardRead>(args)?;
    let board = read.board;
    let view = server.query(&Request::Read { board }, |ws| {
        let view = fc_core::query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
        to_json(view)
    })?;
    let view: BoardView = serde_json::from_value(view).map_err(|error| format!("unexpected board view: {error}"))?;
    to_json(fc_core::moodboard::read(&view))
}

// ------------------------------------------------------------------ the guide

/// The workflow `design_guide` explains (also summed up in the server's `instructions`).
pub const GUIDE: &str = r##"# Designing with Frankencanvas

A design space is a board created with `board_create` and `kind: "Design"`. Everything in it is a tree of
nodes: frames hold children, children are drawn in order (first = bottom layer, first in auto layout).

## 1. Tokens first (optional, 1 call)
`variables_set` with every colour and number of your system, one value per mode:
`{"board": B, "variables": [{"name": "surface", "values": {"light": "#FFFFFF", "dark": "#18181B"}},
{"name": "gap", "value": 16}]}`. Reference them anywhere as `"$surface"`. A frame's `mode` ("dark") switches what
is inside it. Colours are `#rrggbb[aa]`, `rgb(…)`, `hsl(…)` or a CSS name. `variables_from_color` makes a variable
from a layer's colour and binds the layer; `variables_css` writes variables as CSS custom properties and
`variables_import_css` reads them back (a project's `tokens.css`: `:root` is the first mode, `[data-theme=dark]` or
`@media (prefers-color-scheme: dark)` another); `variables_duplicate` copies variables. For a web page, the template
"Web UI kit" (`template_apply` with `{"system": "web_kit"}`) adds button, input, card and nav bar components with
tokens and text styles.

## 2. Build with design_apply (a few calls)
One call holds many operations; it is one undo step and all or nothing. Insert whole subtrees:
```json
{"board": B, "ops": [
 {"op": "insert", "node": {"type": "frame", "key": "screen", "name": "Customers", "width": 1440, "height": 1024,
   "layout": "horizontal", "fill": "$bg", "children": [
     {"type": "frame", "key": "sidebar", "width": 240, "height": "fill", "layout": "vertical", "padding": 16, "gap": 4,
      "fill": "$surface", "children": [
        {"type": "frame", "layout": "horizontal", "gap": 8, "align": "center", "width": "fill", "padding": [8, 12],
         "children": [{"type": "icon", "icon": "users", "color": "$fg"},
                      {"type": "text", "text": "Customers", "font_size": 14, "font_weight": 500, "color": "$fg"}]}]},
     {"type": "frame", "key": "main", "width": "fill", "height": "fill", "layout": "vertical", "padding": 32}]}},
 {"op": "insert", "parent": "@main", "node": {"type": "text", "text": "Customers", "font_size": 24, "font_weight": 600}}
]}
```
- Never compute coordinates: use auto layout (`layout`, `gap`, `padding`, `align` across, `justify` along).
- Sizes: a number, `"fill"` (take the parent's room) or `"hug"` (wrap the content). Frames with a layout hug by
  default. `x`/`y` are relative to the parent frame and only matter without auto layout (or with `absolute`).
- Text: plain `text`; `font_size`, `font_family` (default Inter), `font_weight` 400/500/600, `line_height` (×size),
  `letter_spacing` (px), `text_align`. Without a width it grows with its words; `width: "fill"` or a number wraps.
  The answer gives measured sizes.
- Words in different looks: `rich_text` instead of `text`, in the rich-text Markdown dialect: `**bold**`, `*italic*`,
  `[a word]{size=48 weight=800 color=red}` (size in world units 4–1000, weight 100–900),
  `[a word]{family="Playfair Display" spacing=-5}` (another family; letter spacing in percent of the size, −50–200),
  `[docs](https://…)`.
  `design_read` with `fields: ["text"]` returns `rich_text` for a text that has formatting; send it back as it is
  to rewrite the same words. The layer grows to its tallest span.
- Icons: `{"type": "icon", "icon": "magnifying-glass", "width": 16, "height": 16, "color": "$fg-2"}` (Phosphor;
  `icon_search` finds names).
- `key` names a node; later ops (and later inserts' `parent`) use `"@key"`. The answer maps keys to ids.
- `update` changes props, `move` re-parents (`parent`, `index`), `copy` duplicates a subtree with overrides
  (repeat a table row), `delete`, `replace`.
- `frame_selection` wraps free siblings in a frame; `fit_frame` resizes the wrapper without moving its content;
  `ungroup_frame` removes a free artboard and promotes its children in the same world positions and stack.
- New shapes have no stroke; give `stroke` (and `stroke_width`) when you want one.
- `radius` rounds the four corners alike (frames, rectangles and images); `corner_radii` gives each its own
  (`{"top_left": 12, "top_right": 12}`, the others stay). `stroke_widths` gives each side its own width
  (`{"bottom": 1}` is a divider line, drawn inside the box, like a CSS border).
- Several strokes, like Figma's stroke list: `stroke` and `stroke_width` are the bottom stroke, `strokes` the ones over
  it, bottom to top (`[{"color": [255, 0, 0, 255], "width": 8}]`; the colour's alpha is its opacity, `is_visible`
  false hides one). The top stroke covers the ones below it, so a wider stroke under a narrower one shows its excess.
  Every stroke has its own `width`; `paint_update` `stroke.align` (inside, center, outside), dashes, caps and joins
  are shared. `paint_update` `is_fill_visible` / `is_stroke_visible` are the eyes of `fill` and `stroke`; remove
  them with `item_style` (a transparent `fill`, a `stroke_width` of 0).

## 3. Check, then look (2 calls)
`design_check` lists text that overflows, nodes clipped or outside their parent, partial overlaps, missing fonts
or icons and low contrast. Fix with `update`. Then `design_render` (a frame id, `scale` 1) returns a PNG to look
at; `save_to` writes it. `design_read` gives the tree (compact; `fields: ["style", "layout", "text"]` for more).

## Edit by name, grids, hand-off
- `design_read` with `path` (`"Sidebar/Nav/Customers"`; `*` inside a name, `**` across) or `name` finds nodes;
  use the returned `path` (or the id) as `node` / `parent` in `design_apply`.
- Grid: a frame with `columns: 12` (or `[240, "1fr", "hug"]`), `gap`, `row_gap`; children `column_span`,
  `row_span`, `width: "fill"`. Layout guides: `guides: [{"kind": "columns", "count": 12, "gutter": 20,
  "margin": 32}]`. Resize a screen with `update` `width`: grid columns and fills follow.
- `design_export_code` gives HTML + CSS and Tailwind, and with `format: "react"` one `.tsx` per component the page
  uses (props from its component properties, a union per variant axis) plus the page (`save_to` writes a folder);
  `export_svg` gives SVG. Name
  layers for the tags: `Header`, `Nav`, `Main`, `Footer`, `Sidebar`, `Hero` (section), `Button/…`, `H1`–`H6` or
  `Heading`, and give images a description (`item_describe`) for their `alt`.
- Export presets: `frame_exports` sets a frame's files (`[{"format": "png", "scale": 2}, {"format": "svg"}]`, also
  `exports` in `design_apply`); `frame_export_files` writes them to a folder. `design_export_assets` lists a
  frame's images and logos (a frame named `Logo…` leaves as one file) and writes them as files with size and format
  presets.

Call `history_checkpoint` when the request is done: everything since the last one undoes as one step.

## Components: build a thing once, use it many times
- A `{"type": "component", "key": "row", …}` node is a main component (or `component_create` on a frame;
  `component_create_multiple` `{"nodes": [...]}` makes one of each frame).
  `{"type": "instance", "component": "@row", "width": "fill", "overrides": {"name": {"text": "Ada"}}}` shows it;
  `overrides` address the instance's descendants by `key` (else layer name), `"pill/label"` reaches into a nested
  instance. Keys inside a component come back named through it: `names["row/name"]`.
- An override lives on the part it changes: a part has its own values and a set of `overridden` groups (`text`,
  `typography`, `fill`, `stroke`, `text_color`, `effects`, `opacity`, `visible`, `name`, `corners`, `layout`, `size`,
  `sizing`, `clip`, `icon`, `media`, `mode`, `swap`, `variant`, `props`, `slot`); `design_read` lists them as
  `component.overridden`. Every other group follows the main. Any edit inside an instance (`update`, the panels, any
  command) is kept as an override when the value differs from the main's and cleared when it is set back to it.
  A part's place, rotation, constraints, absolute choice and layout direction can't change, nodes can't be added,
  moved or reordered inside an instance (`edit the main component, or detach the instance first`), and `delete` on
  a part hides it. An instance keeps at most 500 overridden groups (a larger edit is refused; reset some first). A text,
  visibility or swap that a component property drives is edited through the property.
- Change the main (`update` its nodes) and every instance follows, keeping its overrides; renaming a layer in the
  main changes nothing (parts follow ids, after a swap or variant switch the main's name path). `instance_reset`
  `{"node": <instance, part or nested instance>, "groups": ["fill"], "properties": ["label"]}` clears overrides (with
  neither it clears all of them and the property values; `reset_overrides` is the old name); `instance_push`
  `{"node": <instance or part>}` writes its overrides into the main (not size, swaps, properties or slots) and clears
  them; `detach` cuts the link; `main_restore` `{"node": <instance>}` rebuilds a deleted main from an instance so the
  others re-link; `component_instances` `{"board", "node": <main, set or instance>}` lists every instance (select all).
  `design_read` gives an instance's `component.main` (go to main).
- Variants: a `component_set` node whose children are `component`s with `variant` values (`{"state": "hover"}`),
  or `component_combine` on existing mains. The first variant is the default. An instance picks one with `variant`,
  also later with `instance_set`; a switch keeps an override only where the two variants agree (text always).
  `variant_set` `{"node": <main>, "make_default": true}` moves a variant to the first place. A `copy` of a variant in
  its set adds a variant; a `copy` of a main anywhere else makes an instance of it.
- Component properties: `property_definitions` on a component or set, `[{"name": "label", "kind": "text",
  "target": "label", "default": "Button"}, {"name": "has_icon", "kind": "boolean", "target": "icon", "default":
  true}, {"name": "icon", "kind": "instance_swap", "target": "icon", "default": <main id>, "preferred": [<main>]}]`;
  an instance sets `properties: {"label": "Save", "has_icon": false}`. A default is what the main's node shows:
  hiding the node or editing its text in the main changes it. `property_bind` `{"node": <layer in a main>, "field":
  "text" | "visible" | "swap", "property": "label", "unbind": false}` creates the property from the layer or binds the
  layer to an existing one. `instance_set` `{"node": <instance placed in a main>, "exposed": true}` shows its
  properties on every instance of that main, set as `"properties": {"Pill/label": "Paused"}` (the nested
  instance's name, a slash, the property).
- `copy` takes `overrides` too, for its descendants.
- After the component exists: `component_properties` `{"node": <main or set>, "add": […], "update": [{"name":
  "label", "rename": "text", "default": "Go", "preferred": [<main>]}], "delete": ["has_icon"]}` (renaming keeps
  the values instances and nested instances have); `variant_set` `{"node": <main>, "values": {"state": "hover"}}`,
  `variant_add` `{"node": <variant or set>, "property": "state", "beside": <variant>, "key": "new"}` (a copy beside
  `beside`, with the next free value of `property`: `Default 2`, `Default 3`), `variant_rename` `{"node": <set>,
  "property": "state", "to": "status", "values": {"hover": "on"}}`. `component_combine` gives plain frames
  `Property 1=Default`, `Variant2`… itself.
- A component on another page of the space: `{"op": "component_link", "page": <board>, "node": <main or set id>,
  "key": "btn"}`, then an instance of `"@btn"`. The copy is hidden and read-only; it follows the source, and so do its
  instances. `instance_set` `component` swaps an instance to another main (a linked copy too): property values with
  the same name and kind carry over, and so do overrides of parts the new main has by name path.
- A component can't hold, directly, through nested instances or through an instance-swap default, an instance of
  itself: the refusal names the loop (`Card → Button → Card`).
- Slots (a card or section with free content; `children` in React): inside a main, `{"op": "slot", "node": <empty
  frame of the main>, "slot": true}` marks the frame (`false` unmarks it); `design_read` gives it `slot: true`, also
  on its copy inside every instance. In an instance the slot's content is the instance's own: `insert` with the
  slot as `parent`, `move`, `copy`, `delete` and `replace` work on it, and `{"op": "slot", "node": <the slot inside
  the instance>, "children": [ … ]}` replaces everything in it (`[]` empties it; `instance_reset` with `"groups":
  ["slot"]` does too). It stays through every change to the main and through a variant switch while the new main has
  a slot of that name. `{"op": "slot", "node": <slot of a main>, "preferred": [<main>]}` lists the components a slot
  picker shows first. The slot's own layout (place, size, auto layout) follows the main: `update` refuses it on the
  slot in an instance, while its fill, stroke, opacity and radius can change per instance.
- Describe a component for whoever reads it next: `description` on a `component` or `component_set` node, or
  `component_properties` `{"node": <main or set>, "description": "…"}` (`""` removes it). `design_read` gives it as
  `component.description`, on the main and on its instances.
"##;
