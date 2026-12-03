//! Which tools a server lists: all of them, or fewer for a host that takes fewer.
//!
//! `fc-mcp` has more than 300 tools, which a host puts in the model's context as about 800 KB of schemas (some
//! 200 000 tokens). Hosts have limits of their own: VS Code's Copilot refuses a request with more than 128 tools,
//! Cursor warns past 40. A server started with `--toolset draft` lists the mood board's tools only (no Design, no
//! Motion), `--only-tools` keeps the tools whose names start with a prefix, and `--without-tools` drops them. A
//! tool that isn't listed doesn't exist for the agent: calling it is an unknown tool.

use std::fmt;

/// A named group of tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Toolset {
    /// Every tool.
    #[default]
    All,
    /// The mood board: everything except the tools of Design and Motion.
    Draft,
}

impl Toolset {
    /// The toolset a `--toolset` value names.
    pub fn parse(name: &str) -> Result<Toolset, String> {
        match name {
            "all" => Ok(Toolset::All),
            "draft" => Ok(Toolset::Draft),
            other => Err(format!("unknown toolset `{other}`: use `all` or `draft`")),
        }
    }
}

impl fmt::Display for Toolset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Toolset::All => "all",
            Toolset::Draft => "draft",
        })
    }
}

/// The tools of Design and Motion, by the start of their names, so a tool added later to one of these families
/// is left out of `draft` too. A new tool that matches none of these stays in.
const DESIGN_AND_MOTION_PREFIXES: [&str; 18] = [
    "design_",
    "motion_",
    "composition_",
    "keys_",
    "key_",
    "layer_",
    "layers_",
    "layout_",
    "vector_",
    "variables_",
    "ruler_guide_",
    "frame_",
    "group_",
    "polygon_",
    "paint_",
    "render_queue_",
    "marker_",
    "work_area_",
];

/// The tools of Design and Motion that no prefix above covers.
const DESIGN_AND_MOTION_NAMES: [&str; 12] = [
    "text_typography",
    "variant_transition",
    "animation_style_apply",
    "export_svg",
    "icon_search",
    "timeline_read",
    "moodboard_read",
    "items_design_paste",
    "items_paste_properties",
    "items_copy_properties",
    "arrange_smart_read",
    "arrange_smart_reflow",
];

/// Which tools a server lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolFilter {
    pub toolset: Toolset,
    /// When not empty, only tools whose name starts with one of these.
    pub only: Vec<String>,
    /// Never tools whose name starts with one of these.
    pub without: Vec<String>,
}

impl ToolFilter {
    /// Whether the tool called `name` is listed.
    pub fn allows(&self, name: &str) -> bool {
        let starts = |prefixes: &[String]| prefixes.iter().any(|prefix| name.starts_with(prefix.as_str()));
        let is_in_toolset = match self.toolset {
            Toolset::All => true,
            Toolset::Draft => {
                let is_design_or_motion = DESIGN_AND_MOTION_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
                    || DESIGN_AND_MOTION_NAMES.contains(&name);
                !is_design_or_motion
            }
        };
        is_in_toolset && (self.only.is_empty() || starts(&self.only)) && !starts(&self.without)
    }

    /// Whether this filter lists everything.
    pub fn is_everything(&self) -> bool {
        *self == ToolFilter::default()
    }
}

/// The prefixes a `--only-tools` or `--without-tools` value lists, separated by commas.
pub fn parse_prefixes(value: &str) -> Result<Vec<String>, String> {
    let listed = value.split(',').map(str::trim).filter(|prefix| !prefix.is_empty());
    let prefixes: Vec<String> = listed.map(str::to_owned).collect();
    if prefixes.is_empty() {
        return Err("a list of tool name prefixes was expected, such as `board_,items_`".into());
    }
    let is_name_char = |ch: char| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-';
    match prefixes.iter().find(|prefix| !prefix.chars().all(is_name_char)) {
        Some(bad) => Err(format!("`{bad}` is not part of a tool name (letters, digits, `_` and `-`)")),
        None => Ok(prefixes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(toolset: Toolset, only: &[&str], without: &[&str]) -> ToolFilter {
        let own = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        ToolFilter { toolset, only: own(only), without: own(without) }
    }

    #[test]
    fn the_default_filter_lists_everything() {
        let everything = ToolFilter::default();
        assert!(everything.is_everything());
        for name in ["board_read", "design_apply", "motion_apply", "anything_new"] {
            assert!(everything.allows(name), "{name}");
        }
    }

    #[test]
    fn draft_drops_design_and_motion_and_keeps_the_mood_board_and_new_tools() {
        let draft = filter(Toolset::Draft, &[], &[]);
        let kept = [
            "board_read",
            "items_create",
            "media_import",
            "page_update",
            "table_cell_set",
            "arrange_layout",
            "board_render",
            "space_preview_read",
            "a_tool_added_later",
        ];
        for name in kept {
            assert!(draft.allows(name), "{name} stays");
        }
        let dropped = [
            "design_apply",
            "design_page_create",
            "motion_apply",
            "composition_create",
            "keys_set",
            "key_set",
            "layout_set",
            "vector_edit",
            "variables_set",
            "frame_create",
            "export_svg",
            "text_typography",
            "items_design_paste",
            "arrange_smart_reflow",
        ];
        for name in dropped {
            assert!(!draft.allows(name), "{name} goes");
        }
    }

    #[test]
    fn only_keeps_the_prefixes_named_and_without_drops_them_after() {
        let some = filter(Toolset::All, &["board_", "items_create"], &["board_export"]);
        assert!(some.allows("board_read") && some.allows("items_create") && some.allows("board_render"));
        assert!(!some.allows("board_export"), "without wins over only");
        assert!(!some.allows("item_create") && !some.allows("media_import"), "not in only");
        let draft_without_tables = filter(Toolset::Draft, &[], &["table_", "kanban_"]);
        assert!(draft_without_tables.allows("board_read") && !draft_without_tables.allows("table_sort"));
        assert!(!draft_without_tables.allows("design_apply"), "the toolset still applies");
    }

    #[test]
    fn toolset_names_and_prefix_lists_are_checked() {
        assert_eq!(Toolset::parse("draft"), Ok(Toolset::Draft));
        assert_eq!(Toolset::parse("all"), Ok(Toolset::All));
        assert!(Toolset::parse("design").unwrap_err().contains("use `all` or `draft`"));
        assert_eq!(parse_prefixes("board_, items_create ,,"), Ok(vec!["board_".to_owned(), "items_create".to_owned()]));
        assert!(parse_prefixes(" , ").is_err());
        assert!(parse_prefixes("board_;rm").unwrap_err().contains("is not part of a tool name"));
        assert_eq!(Toolset::Draft.to_string(), "draft");
    }
}
