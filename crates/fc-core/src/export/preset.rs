//! Export presets (K1.4): the files a frame is meant to be exported as, kept on the frame so "Export" writes the
//! same set every time, as the Export section of Figma's and Pencil's panels does. Each preset is one format at one
//! scale (an optional suffix names the file); a frame has up to [`MAX_PRESETS`].
//!
//! The presets only describe the files. `fc-render` writes them (`export_presets`), the app's Export section and the
//! `frame_export_files` tool both call it, and `frame_exports` (`FrameCommand::Exports`) edits the list.
// ponytail: only PNG and SVG. JPG, WebP and PDF need an encoder fc-render doesn't depend on yet; add a variant to
// `ExportFormat` with its extension when one is added.

use crate::command::CommandError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most presets one frame keeps.
pub const MAX_PRESETS: usize = 8;
/// The scales a PNG preset takes (pixels per world unit); `fc-render` fits a bigger picture into its pixel budget.
pub const MIN_SCALE: f32 = 0.25;
pub const MAX_SCALE: f32 = 4.0;
/// The longest suffix of a file name.
const MAX_SUFFIX_CHARS: usize = 32;
/// The file name of a frame with no name.
const DEFAULT_STEM: &str = "export";

/// One file a frame exports to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExportPreset {
    pub format: ExportFormat,
    /// Pixels per world unit. Default 1. A vector format ignores it.
    #[serde(default = "one")]
    pub scale: f32,
    /// Added to the frame's name in the file name. Empty: `@2x` for a PNG at 2×, nothing at 1× and for SVG.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub suffix: String,
}

/// `2`, `0.5`, `1.25`: the scale without float noise.
fn scale_label(scale: f32) -> String {
    format!("{}", (scale * 100.0).round() / 100.0)
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Png,
    Svg,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 2] = [ExportFormat::Png, ExportFormat::Svg];

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Png => "png",
            ExportFormat::Svg => "svg",
        }
    }

    /// The name the panel shows.
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Png => "PNG",
            ExportFormat::Svg => "SVG",
        }
    }
}

impl ExportPreset {
    pub fn new(format: ExportFormat, scale: f32) -> ExportPreset {
        ExportPreset { format, scale, suffix: String::new() }
    }

    /// The file this preset writes for a frame called `name`: `Home@2x.png`, `Home.svg`. Characters a file name
    /// can't hold are dropped from the name.
    pub fn file_name(&self, name: &str) -> String {
        let stem: String = name.chars().filter(|character| !matches!(character, '/' | '\\' | ':' | '\0')).collect();
        let stem = stem.trim();
        let stem = if stem.is_empty() { DEFAULT_STEM } else { stem };
        let suffix = if !self.suffix.is_empty() {
            self.suffix.clone()
        } else if self.format == ExportFormat::Png && (self.scale - 1.0).abs() > f32::EPSILON {
            format!("@{}x", scale_label(self.scale))
        } else {
            String::new()
        };
        format!("{stem}{suffix}.{}", self.format.extension())
    }

    fn check(&self) -> Result<(), CommandError> {
        if !self.scale.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&self.scale) {
            return Err(CommandError(format!("an export scale goes from {MIN_SCALE} to {MAX_SCALE}")));
        }
        if self.suffix.chars().count() > MAX_SUFFIX_CHARS {
            return Err(CommandError(format!("an export suffix has at most {MAX_SUFFIX_CHARS} characters")));
        }
        if self.suffix.contains(['/', '\\', ':', '\0']) {
            return Err(CommandError("an export suffix can't hold `/`, `\\` or `:`".into()));
        }
        Ok(())
    }
}

/// Refuses a list that is too long, has a bad preset, or has two presets that would write the same file.
pub fn check(presets: &[ExportPreset]) -> Result<(), CommandError> {
    if presets.len() > MAX_PRESETS {
        return Err(CommandError(format!("a frame has at most {MAX_PRESETS} export presets")));
    }
    let mut names = std::collections::HashSet::new();
    for preset in presets {
        preset.check()?;
        if !names.insert(preset.file_name("frame")) {
            return Err(CommandError(format!(
                "two export presets write {}; give one a suffix",
                preset.file_name("frame")
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_take_the_frame_name_and_a_suffix_from_the_scale() {
        let png = |scale| ExportPreset::new(ExportFormat::Png, scale);
        assert_eq!(png(1.0).file_name("Home"), "Home.png");
        assert_eq!(png(2.0).file_name("Home"), "Home@2x.png");
        assert_eq!(png(0.5).file_name("Nav/Bar"), "NavBar@0.5x.png");
        assert_eq!(ExportPreset::new(ExportFormat::Svg, 3.0).file_name("  "), "export.svg");
        let named = ExportPreset { suffix: "-dark".into(), ..png(2.0) };
        assert_eq!(named.file_name("Home"), "Home-dark.png");
    }

    #[test]
    fn a_list_is_refused_when_a_scale_is_out_of_range_or_two_presets_write_one_file() {
        assert!(check(&[ExportPreset::new(ExportFormat::Png, 1.0), ExportPreset::new(ExportFormat::Svg, 1.0)]).is_ok());
        assert!(check(&[ExportPreset::new(ExportFormat::Png, 0.0)]).is_err());
        assert!(check(&[ExportPreset::new(ExportFormat::Png, 9.0)]).is_err());
        assert!(check(&[ExportPreset::new(ExportFormat::Png, f32::NAN)]).is_err());
        let twice = [ExportPreset::new(ExportFormat::Png, 1.0), ExportPreset::new(ExportFormat::Png, 1.0)];
        assert!(check(&twice).is_err());
        let slash = ExportPreset { suffix: "../x".into(), ..ExportPreset::new(ExportFormat::Png, 1.0) };
        assert!(check(&[slash]).is_err());
        let many: Vec<ExportPreset> = (0..9)
            .map(|index| ExportPreset { suffix: format!("-{index}"), ..ExportPreset::new(ExportFormat::Svg, 1.0) })
            .collect();
        assert!(check(&many).is_err());
    }

    mod command {
        use super::*;
        use crate::author::{Author, Stamp};
        use crate::command::{self, Command};
        use crate::design_tree::{DesignApply, DesignCommand, DesignRead};
        use crate::kinds::FrameCommand;
        use crate::kinds::frame::FrameExports;
        use crate::model::{Id, ItemKind};
        use crate::workspace::{BoardId, Workspace};
        use serde_json::json;

        fn stamp() -> Stamp {
            Stamp { by: Author::User, at_ms: 0 }
        }

        fn board_with_frame() -> (Workspace, BoardId, Id) {
            let mut workspace = Workspace::default();
            let board = workspace.add_project("Design");
            let ops = json!({ "board": board, "ops": [
                { "op": "insert", "node": { "type": "frame", "key": "home", "name": "Home", "width": 400, "height": 300 } },
                { "op": "insert", "node": { "type": "text", "key": "note", "text": "hi" } }
            ]});
            let apply: DesignApply = serde_json::from_value(ops).unwrap();
            let outcome =
                command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
            (workspace, board, outcome.names["home"])
        }

        fn set(workspace: &mut Workspace, board: BoardId, item: Id, presets: Vec<ExportPreset>) -> Result<(), String> {
            let exports = FrameExports { board, item, presets };
            command::apply(workspace, &Command::Frame(FrameCommand::Exports(exports)), &stamp())
                .map(|_| ())
                .map_err(|error| error.0)
        }

        fn presets_of(workspace: &Workspace, board: BoardId, item: Id) -> Vec<ExportPreset> {
            match &workspace.board(board).unwrap().doc.item(item).unwrap().kind {
                ItemKind::Frame(frame) => frame.exports.clone(),
                other => panic!("not a frame: {other:?}"),
            }
        }

        #[test]
        fn the_preset_list_is_set_whole_read_back_and_survives_a_save() {
            let (mut workspace, board, home) = board_with_frame();
            let wanted = vec![ExportPreset::new(ExportFormat::Png, 2.0), ExportPreset::new(ExportFormat::Svg, 1.0)];
            set(&mut workspace, board, home, wanted.clone()).unwrap();
            assert_eq!(presets_of(&workspace, board, home), wanted);
            let read = DesignRead { board, ..Default::default() };
            let tree = crate::design_tree::read(&workspace.board(board).unwrap().doc, &read).unwrap();
            let node = tree.nodes.iter().find(|node| node.id == home).unwrap();
            assert_eq!(node.exports, wanted);
            let saved = serde_json::to_string(&workspace.board(board).unwrap().doc).unwrap();
            let loaded: crate::model::Document = serde_json::from_str(&saved).unwrap();
            let ItemKind::Frame(frame) = &loaded.item(home).unwrap().kind else { panic!("not a frame") };
            assert_eq!(frame.exports, wanted);
            set(&mut workspace, board, home, Vec::new()).unwrap();
            assert!(presets_of(&workspace, board, home).is_empty());
            let cleared = serde_json::to_string(&workspace.board(board).unwrap().doc).unwrap();
            assert!(!cleared.contains("exports"), "an empty list isn't written, so old files stay as they were");
        }

        #[test]
        fn design_apply_sets_presets_and_a_bad_list_or_a_text_is_refused() {
            let (mut workspace, board, home) = board_with_frame();
            let ops = json!({ "board": board, "ops": [
                { "op": "update", "node": home, "exports": [{ "format": "png", "scale": 3 }, { "format": "svg" }] }
            ]});
            let apply: DesignApply = serde_json::from_value(ops).unwrap();
            command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
            let presets = presets_of(&workspace, board, home);
            assert_eq!(
                presets,
                vec![ExportPreset::new(ExportFormat::Png, 3.0), ExportPreset::new(ExportFormat::Svg, 1.0)]
            );
            assert!(set(&mut workspace, board, home, vec![ExportPreset::new(ExportFormat::Png, 50.0)]).is_err());
            assert_eq!(presets_of(&workspace, board, home), presets, "a refused list changes nothing");
            let text = workspace.board(board).unwrap().doc.items.iter().find(|item| item.name != "Home").unwrap().id;
            let message =
                set(&mut workspace, board, text, vec![ExportPreset::new(ExportFormat::Png, 1.0)]).unwrap_err();
            assert!(message.contains("frame"), "{message}");
        }

        #[test]
        fn a_frame_from_an_older_file_has_no_presets() {
            let frame: crate::kinds::frame::Frame = serde_json::from_str(r#"{ "clips_content": true }"#).unwrap();
            assert!(frame.exports.is_empty());
        }
    }
}
