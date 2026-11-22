//! Map: a place from a maps link, with its name, address and coordinates (DR5.10).
// ponytail: no map tiles inside egui; the card shows the place and opens the link in the browser.

use super::{error, is_web_url, kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Place {
    /// The maps link (`http` or `https`). Empty when the place was typed in.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<GeoPoint>,
}

/// WGS 84 coordinates in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GeoPoint {
    /// −90 to 90.
    pub latitude: f64,
    /// −180 to 180.
    pub longitude: f64,
}

impl Place {
    pub(super) fn check(&self) -> Result<(), CommandError> {
        check_url(&self.url)?;
        check_location(self.location)
    }
}

fn check_url(url: &str) -> Result<(), CommandError> {
    if url.is_empty() || is_web_url(url) { Ok(()) } else { error(format!("`{url}` is not an http or https URL")) }
}

fn check_location(location: Option<GeoPoint>) -> Result<(), CommandError> {
    let Some(point) = location else { return Ok(()) };
    if (-90.0..=90.0).contains(&point.latitude) && (-180.0..=180.0).contains(&point.longitude) {
        Ok(())
    } else {
        error("latitude must be −90..90 and longitude −180..180")
    }
}

kind_command!(
    /// Edits a map card.
    MapCommand { Update(MapUpdate) }
);

/// Edits a map card: link, name, address or coordinates.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MapUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    /// `null` removes the coordinates.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub location: Option<Option<GeoPoint>>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &MapCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let place = match kind_mut(doc, item)? {
        ItemKind::Map(place) => place,
        other => return Err(wrong_kind(item, "map", other)),
    };
    match cmd {
        MapCommand::Update(update) => {
            check_url(update.url.as_deref().unwrap_or_default())?;
            check_location(update.location.flatten())?;
            patch::set(&mut place.url, &update.url);
            patch::set(&mut place.name, &update.name);
            patch::set(&mut place.address, &update.address);
            patch::set(&mut place.location, &update.location);
        }
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinates_must_be_on_earth() {
        let place = |latitude| Place { location: Some(GeoPoint { latitude, longitude: 2.0 }), ..Default::default() };
        assert!(place(41.4).check().is_ok());
        assert!(place(91.0).check().is_err());
    }
}
