//! Swatch: a card that shows a project colour (DR5.11). The colour itself is a project colour
//! (`ProjectInfo::colors`), so renaming or changing it updates every swatch that shows it, and
//! Design can turn it into a style later. `command::apply` checks that the colour exists.

use super::{kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::ids::ColorId;
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Swatch {
    /// The project colour shown (create it with `project_color_create`).
    pub color: ColorId,
    /// How the value is written on the card.
    #[serde(default)]
    pub format: ColorFormat,
    #[serde(default)]
    pub style: SwatchStyle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Cmyk,
    /// No value on the card.
    Hidden,
}

/// Card layouts from Storyflow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SwatchStyle {
    /// A colour block with the name and value under it.
    #[default]
    Classic,
    /// A colour block with every format listed.
    Spec,
    /// A small pill.
    Chip,
}

kind_command!(
    /// Edits a swatch.
    SwatchCommand { Update(SwatchUpdate) }
);

/// Changes which project colour a swatch shows, the value format or the card style. To rename or
/// change the colour itself, use `project_color_update`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SwatchUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub color: Option<ColorId>,
    #[serde(default)]
    pub format: Option<ColorFormat>,
    #[serde(default)]
    pub style: Option<SwatchStyle>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &SwatchCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let swatch = match kind_mut(doc, item)? {
        ItemKind::Swatch(swatch) => swatch,
        other => return Err(wrong_kind(item, "swatch", other)),
    };
    match cmd {
        SwatchCommand::Update(update) => {
            patch::set(&mut swatch.color, &update.color);
            patch::set(&mut swatch.format, &update.format);
            patch::set(&mut swatch.style, &update.style);
        }
    }
    Ok(Outcome::default())
}
