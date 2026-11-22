//! Font card: a project font shown with sample text, its name and weights (DR5.12). The font is a
//! project font (`ProjectInfo::fonts`), the base of Design's text styles later. `command::apply`
//! checks that it exists.

use super::{kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::ids::FontId;
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontSample {
    /// The project font shown (create it with `project_font_create`).
    pub font: FontId,
    /// Text written in the font. Empty = the app's default sample.
    #[serde(default)]
    pub sample: String,
}

kind_command!(
    /// Edits a font card.
    FontCommand { Update(FontSampleUpdate) }
);

/// Changes which project font a font card shows, or its sample text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontSampleUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub font: Option<FontId>,
    #[serde(default)]
    pub sample: Option<String>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &FontCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let sample = match kind_mut(doc, item)? {
        ItemKind::Font(sample) => sample,
        other => return Err(wrong_kind(item, "font card", other)),
    };
    match cmd {
        FontCommand::Update(update) => {
            patch::set(&mut sample.font, &update.font);
            patch::set(&mut sample.sample, &update.sample);
        }
    }
    Ok(Outcome::default())
}
