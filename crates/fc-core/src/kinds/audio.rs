//! Audio: a sound file or a streaming link with a cover and a player, and a region that loops (DR5.9).

use super::{error, is_web_url, kind_command, kind_mut, wrong_kind};
use crate::assets::AssetId;
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Audio {
    /// The sound file in `assets/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<AssetId>,
    /// A streaming link (`http` or `https`), used when there is no file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<AssetId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_region: Option<LoopRegion>,
}

/// A part of the sound that plays in a loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LoopRegion {
    pub start_ms: u64,
    /// After `start_ms`.
    pub end_ms: u64,
}

impl Audio {
    pub(super) fn check(&self) -> Result<(), CommandError> {
        check_url(&self.url)?;
        check_region(self.loop_region)
    }
}

fn check_url(url: &Option<String>) -> Result<(), CommandError> {
    match url {
        Some(url) if !is_web_url(url) => error(format!("`{url}` is not an http or https URL")),
        _ => Ok(()),
    }
}

fn check_region(region: Option<LoopRegion>) -> Result<(), CommandError> {
    match region {
        Some(region) if region.end_ms <= region.start_ms => error("a loop region must end after it starts"),
        _ => Ok(()),
    }
}

kind_command!(
    /// Edits an audio card.
    AudioCommand { Update(AudioUpdate) }
);

/// Edits an audio card: file or streaming link, title, cover, loop region.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioUpdate {
    pub board: BoardId,
    pub item: Id,
    /// `null` removes the file.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub asset: Option<Option<AssetId>>,
    /// `null` removes the link.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub url: Option<Option<String>>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub cover: Option<Option<AssetId>>,
    /// `null` stops looping.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub loop_region: Option<Option<LoopRegion>>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &AudioCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let audio = match kind_mut(doc, item)? {
        ItemKind::Audio(audio) => audio,
        other => return Err(wrong_kind(item, "audio card", other)),
    };
    match cmd {
        AudioCommand::Update(update) => {
            check_url(&update.url.clone().flatten())?;
            check_region(update.loop_region.flatten())?;
            patch::set(&mut audio.asset, &update.asset);
            patch::set(&mut audio.url, &update.url);
            patch::set(&mut audio.title, &update.title);
            patch::set(&mut audio.cover, &update.cover);
            patch::set(&mut audio.loop_region, &update.loop_region);
        }
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_regions_end_after_they_start() {
        let looping = |start_ms, end_ms| Audio { loop_region: Some(LoopRegion { start_ms, end_ms }), ..Default::default() };
        assert!(looping(0, 1000).check().is_ok());
        assert!(looping(1000, 1000).check().is_err());
    }
}
