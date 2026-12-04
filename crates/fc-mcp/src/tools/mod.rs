//! The tool registry: one table drives both `tools/list` and `tools/call`.
//!
//! Tools are grouped by family, one file each: `core.rs` (projects, boards, items, history,
//! queries, media, live view), `versions.rs` (version history), `links.rs`, one file per command sub-enum (`project.rs`,
//! `board.rs`, `items.rs`, `arrange.rs`) and one file per item kind with its own edits (`todo.rs`,
//! `table.rs`, ...). Each family lists its tools in `tools()`; sub-enum and kind families also have
//! an exhaustive `tool_name` for their command enum. Such a command's tool is named `<type>_<op>`
//! (`todo_task_add`, `board_move_items`).

mod arrange;
mod audio;
mod board;
mod branch;
mod bookmark;
mod collab;
mod comment;
mod core;
mod design;
mod design_import;
mod design_import_layers;
mod design_tree;
mod design_pages;
mod design_output;
mod draft_guide;
mod drawing;
mod file;
mod font;
mod free_wall;
mod guide;
mod image;
mod image_bank;
mod image_stack;
mod items;
mod kanban;
mod layout;
mod link_activation;
mod links;
mod map;
mod motion;
mod motion_output;
mod motion_view;
mod organisation;
mod output;
mod page;
mod people;
mod place;
mod project;
mod rich_text;
mod search;
mod swatch;
mod table;
mod task;
mod template;
mod todo;
mod trash;
mod tray_clip;
mod vector;
mod versions;
mod video;
mod vision;

use crate::Server;
use fc_core::command::Command;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Arguments of tools that take none.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NoArgs {}

/// Where a tool's description comes from.
pub enum Desc {
    /// The args struct's doc comment; the string is used if the struct has none.
    Schema(&'static str),
    /// A hand-written description (the struct's doc is about arguments, not the action).
    Hand(&'static str),
}

pub struct Tool {
    pub name: &'static str,
    pub desc: Desc,
    pub schema: fn() -> schemars::Schema,
    pub run: fn(&mut Server, Value) -> Result<Value, String>,
}

impl Tool {
    /// The `tools/list` entry.
    pub fn listing(&self) -> Value {
        let mut schema = serde_json::to_value((self.schema)()).unwrap_or_else(|_| json!({}));
        let from_schema = schema.get("description").and_then(Value::as_str).map(str::to_owned);
        let description = match self.desc {
            Desc::Hand(d) => d.to_owned(),
            Desc::Schema(fallback) => from_schema.unwrap_or_else(|| fallback.to_owned()),
        };
        let description = if draft_guide::carries_manners(self.name) {
            format!("{description} {}", draft_guide::MANNERS)
        } else {
            description
        };
        if let Some(obj) = schema.as_object_mut() {
            // Keep `$defs`; drop the metadata that duplicates the tool's own fields.
            for k in ["$schema", "title", "description"] {
                obj.remove(k);
            }
            fold_one_of_into_one_object(obj);
            obj.insert("type".into(), json!("object"));
            obj.entry("properties").or_insert_with(|| json!({}));
            // Every tool takes the idempotency key; the server strips it before the tool runs (`limits.rs`).
            if let Some(properties) = obj.get_mut("properties").and_then(Value::as_object_mut) {
                let key = json!({ "type": ["string", "null"], "description": crate::limits::KEY_DESCRIPTION });
                properties.entry(crate::limits::KEY_ARGUMENT).or_insert(key);
            }
        }
        json!({ "name": self.name, "description": description, "inputSchema": schema })
    }
}

/// Folds a top-level `oneOf` of objects into one object. A tool whose arguments are a tagged enum
/// (`document_tabs`: `{"op": "open", "board": 3}`) has one, and hosts take a tool's arguments as one object with
/// `properties`: some refuse a combinator at the top of the schema (Gemini's and OpenAI's function formats do, and
/// so do strict validators), and a `oneOf` next to the `idempotency_key` property every tool gets would refuse that
/// key. The folded object lists every property of every branch. A property that is a constant in each branch (the
/// tag) becomes a string with an `enum` of them and a description of what each does. Only what every branch
/// requires stays required: a call that lacks a field of its own branch is refused when the tool reads it, with the
/// field named.
fn fold_one_of_into_one_object(schema: &mut serde_json::Map<String, Value>) {
    let Some(Value::Array(branches)) = schema.get("oneOf") else { return };
    let Some(folded) = fold_branches(branches) else { return };
    schema.remove("oneOf");
    let properties = schema.entry("properties").or_insert_with(|| json!({}));
    if let Some(properties) = properties.as_object_mut() {
        for (name, property) in folded.properties {
            properties.entry(name).or_insert(property);
        }
    }
    schema.insert("required".into(), Value::Array(folded.required));
}

/// What the branches of a `oneOf` have together.
struct FoldedBranches {
    properties: serde_json::Map<String, Value>,
    required: Vec<Value>,
}

/// A property that is a constant in each branch (the tag), with the constants it takes.
struct Tag {
    property: String,
    values: Vec<TagValue>,
}

/// One constant of a tag and the description of the branch it picks.
struct TagValue {
    value: String,
    branch_description: Option<String>,
}

/// The properties and the common requirements of `branches`, or `None` when a branch isn't an object with
/// properties (then the schema is left as it is).
fn fold_branches(branches: &[Value]) -> Option<FoldedBranches> {
    let mut properties = serde_json::Map::new();
    let mut tags: Vec<Tag> = Vec::new();
    let mut required: Option<Vec<Value>> = None;
    for branch in branches {
        let own = branch.get("properties")?.as_object()?;
        let description = branch.get("description").and_then(Value::as_str).map(str::to_owned);
        for (name, property) in own {
            let Some(constant) = property.get("const").and_then(Value::as_str) else {
                properties.entry(name.clone()).or_insert_with(|| property.clone());
                continue;
            };
            let tag_value = TagValue { value: constant.to_owned(), branch_description: description.clone() };
            match tags.iter_mut().find(|tag| tag.property == *name) {
                Some(tag) => tag.values.push(tag_value),
                None => tags.push(Tag { property: name.clone(), values: vec![tag_value] }),
            }
        }
        let own_required: Vec<Value> = branch.get("required").and_then(Value::as_array).cloned().unwrap_or_default();
        required = Some(match required {
            None => own_required,
            Some(common) => common.into_iter().filter(|name| own_required.contains(name)).collect(),
        });
    }
    for tag in tags {
        let names: Vec<&str> = tag.values.iter().map(|tag_value| tag_value.value.as_str()).collect();
        let explained: Vec<String> = tag
            .values
            .iter()
            .map(|tag_value| match &tag_value.branch_description {
                Some(text) => format!("`{}`: {text}", tag_value.value),
                None => format!("`{}`", tag_value.value),
            })
            .collect();
        let property = json!({ "type": "string", "enum": names, "description": explained.join("; ") });
        properties.insert(tag.property, property);
    }
    Some(FoldedBranches { properties, required: required.unwrap_or_default() })
}

/// Every tool, in `tools/list` order.
pub fn tools() -> Vec<Tool> {
    let families = [
        core::tools(),
        project::tools(),
        board::tools(),
        items::tools(),
        arrange::tools(),
        links::tools(),
        link_activation::tools(),
        page::tools(),
        bookmark::tools(),
        map::tools(),
        file::tools(),
        image::tools(),
        vision::tools(),
        image_stack::tools(),
        swatch::tools(),
        font::tools(),
        todo::tools(),
        table::tools(),
        kanban::tools(),
        drawing::tools(),
        comment::tools(),
        audio::tools(),
        place::tools(),
        rich_text::tools(),
        video::tools(),
        people::tools(),
        search::tools(),
        organisation::tools(),
        trash::tools(),
        tray_clip::tools(),
        versions::tools(),
        branch::tools(),
        task::tools(),
        template::tools(),
        guide::tools(),
        image_bank::tools(),
        design::tools(),
        design_tree::tools(),
        design_import::tools(),
        design_pages::tools(),
        design_import_layers::tools(),
        design_output::tools(),
        draft_guide::tools(),
        free_wall::tools(),
        output::tools(),
        layout::tools(),
        vector::tools(),
        motion::tools(),
        motion_output::tools(),
        motion_view::tools(),
        collab::tools(),
    ];
    families.into_iter().flatten().collect()
}

/// MCP tool name of a command. Exhaustive on purpose: a new `Command` variant doesn't compile
/// until it has a tool here and in its family's `tools()`.
pub fn tool_name(c: &Command) -> &'static str {
    match c {
        Command::ProjectCreate(_) => "project_create",
        Command::BoardCreate(_) => "board_create",
        Command::BoardRename(_) => "board_rename",
        Command::BoardDelete(_) => "board_delete",
        Command::BoardMove(_) => "board_move",
        Command::ItemCreate(_) => "item_create",
        Command::PathCreate(_) => "path_create",
        Command::ItemUpdate(_) => "item_update",
        Command::ItemTransform(_) => "item_transform",
        Command::ItemsMove(_) => "items_move",
        Command::ItemStyle(_) => "item_style",
        Command::ItemsDuplicate(_) => "items_duplicate",
        Command::ItemsDelete(_) => "items_delete",
        Command::ItemsReorder(_) => "items_reorder",
        Command::WallInsert(_) => "wall_insert",
        Command::WallDetach(_) => "wall_detach",
        Command::LinkCreate(_) => "link_create",
        Command::LinkUpdate(_) => "link_update",
        Command::LinkDelete(_) => "link_delete",
        Command::KeySet(_) => "key_set",
        Command::KeyRemove(_) => "key_remove",
        Command::Project(c) => project::tool_name(c),
        Command::Board(c) => board::tool_name(c),
        Command::Items(c) => items::tool_name(c),
        Command::Arrange(c) => arrange::tool_name(c),
        Command::LineCreate(_) => "line_create",
        Command::FrameCreate(_) => "frame_create",
        Command::LinkStyle(_) => "link_style",
        Command::ImageStackCreate(_) => "image_stack_create",
        Command::ImageStackSplit(_) => "image_stack_split",
        Command::Page(c) => page::tool_name(c),
        Command::Bookmark(c) => bookmark::tool_name(c),
        Command::Map(c) => map::tool_name(c),
        Command::File(c) => file::tool_name(c),
        Command::Swatch(c) => swatch::tool_name(c),
        Command::Font(c) => font::tool_name(c),
        Command::Todo(c) => todo::tool_name(c),
        Command::Table(c) => table::tool_name(c),
        Command::Kanban(c) => kanban::tool_name(c),
        Command::Drawing(c) => drawing::tool_name(c),
        Command::Comment(c) => comment::tool_name(c),
        Command::Audio(c) => audio::tool_name(c),
        Command::Link(c) => links::tool_name(c),
        Command::Image(c) => image::tool_name(c),
        Command::ImageStack(c) => image_stack::tool_name(c),
        Command::Place(c) => place::tool_name(c),
        Command::RichText(c) => rich_text::tool_name(c),
        Command::SwatchCreate(_) => "swatch_create",
        Command::People(c) => people::tool_name(c),
        Command::ItemDescribe(_) => "item_describe",
        Command::Label(c) => organisation::label_tool_name(c),
        Command::Tray(c) => organisation::tray_tool_name(c),
        Command::Reaction(c) => organisation::reaction_tool_name(c),
        Command::Favourite(c) => organisation::favourite_tool_name(c),
        Command::Trash(c) => trash::tool_name(c),
        Command::Branch(c) => branch::tool_name(c),
        Command::Task(c) => task::tool_name(c),
        Command::Template(c) => template::tool_name(c),
        Command::Guide(c) => guide::tool_name(c),
        Command::Frame(c) => design::frame_tool_name(c),
        Command::Layer(c) => design::layer_tool_name(c),
        Command::FreeWall(c) => free_wall::free_wall_tool_name(c),
        Command::Zone(c) => free_wall::zone_tool_name(c),
        Command::TextTypography(_) => "text_typography",
        Command::Layout(c) => layout::layout_tool_name(c),
        Command::RulerGuide(c) => layout::ruler_guide_tool_name(c),
        Command::Group(c) => vector::group_tool_name(c),
        Command::Polygon(c) => vector::polygon_tool_name(c),
        Command::Paint(c) => vector::paint_tool_name(c),
        Command::Vector(c) => vector::vector_tool_name(c),
        Command::Variables(c) => design_tree::variables_tool_name(c),
        Command::Design(c) => design_tree::design_tool_name(c),
        Command::DesignPages(c) => design_pages::tool_name(c),
        Command::Motion(c) => motion::tool_name(c),
    }
}

pub fn parse<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|e| format!("invalid arguments: {e}"))
}

pub(crate) fn to_json(v: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// A tool that wraps its args (type `$args`) into `Command::$variant` and applies it.
macro_rules! command_tool {
    ($name:literal, $variant:ident, $args:ty) => {
        $crate::tools::Tool {
            name: $name,
            desc: $crate::tools::Desc::Schema(concat!("Applies `", $name, "`.")),
            schema: || schemars::schema_for!($args),
            run: |server, args| {
                let cmd = fc_core::command::Command::$variant($crate::tools::parse::<$args>(args)?);
                debug_assert_eq!($crate::tools::tool_name(&cmd), $name);
                server.apply(cmd).and_then($crate::tools::to_json)
            },
        }
    };
}
pub(crate) use command_tool;

/// A tool for one op of a command sub-enum (a kind's or an area's): `Command::$variant($inner::$op(args))`.
macro_rules! kind_tool {
    ($name:literal, $variant:ident, $inner:ident :: $op:ident, $args:ty) => {
        $crate::tools::Tool {
            name: $name,
            desc: $crate::tools::Desc::Schema(concat!("Applies `", $name, "`.")),
            schema: || schemars::schema_for!($args),
            run: |server, args| {
                let cmd = fc_core::command::Command::$variant($inner::$op($crate::tools::parse::<$args>(args)?));
                debug_assert_eq!($crate::tools::tool_name(&cmd), $name);
                server.apply(cmd).and_then($crate::tools::to_json)
            },
        }
    };
}
pub(crate) use kind_tool;
