//! A board's look and canvas settings (spec §1.1 Board, DR2.2.3–DR2.2.5, DR2.6).
//!
//! Board order: projects follow `Workspace::projects`, child boards follow the order of their cards
//! on the parent board. There is no separate order field, so the two can't disagree.

use crate::assets::AssetId;
use crate::color::ColorRef;
use crate::command::{CommandError, Outcome};
use crate::patch;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Grid cell of a new board (world units), on the 4 px grid.
pub const DEFAULT_GRID_SIZE: f32 = 24.0;
/// Grid cells a board accepts (world units). Values outside are refused.
pub const MIN_GRID_SIZE: f32 = 4.0;
pub const MAX_GRID_SIZE: f32 = 400.0;
/// Start zooms a board accepts (1 = 100 %), the same range as the canvas zoom.
pub const MIN_START_ZOOM: f32 = 0.05;
pub const MAX_START_ZOOM: f32 = 8.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardSettings {
    #[serde(default, skip_serializing_if = "is_default")]
    pub icon: CardIcon,
    /// Card accent colour (DR2.2.5). `None` = neutral.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub background: Background,
    #[serde(default)]
    pub grid: Grid,
    /// Zoom the board opens with the first time (DR2.6.4). `None` = 100 %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_zoom: Option<f32>,
    /// Ruler guides of a design space (`ruler_guide_*`, `crate::ruler_guides`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<crate::ruler_guides::RulerGuide>,
    /// The variable mode the board's items use unless a frame sets its own (`variables_mode_set`). `None`: the
    /// project's first mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable_mode: Option<String>,
    #[serde(default, skip_serializing_if = "crate::design_pages::PageSettings::is_default")]
    pub page: crate::design_pages::PageSettings,
}

impl Default for BoardSettings {
    fn default() -> Self {
        BoardSettings {
            icon: CardIcon::Auto,
            color: None,
            background: Background::Default,
            grid: Grid::default(),
            start_zoom: None,
            guides: Vec::new(),
            variable_mode: None,
            page: Default::default(),
        }
    }
}

/// The icon on a board card (DR2.2.3, DR2.2.4) or a page card (DR5.3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CardIcon {
    /// The app picks one from the board's name.
    #[default]
    Auto,
    /// An icon of the app's icon set, by name (such as "ghost").
    Library { name: String },
    /// Letters or digits drawn as the icon (from the name, or typed).
    Initials { text: String },
    /// An image the user added (an asset in `assets/`).
    Image { asset: AssetId },
}

/// What is behind the items (DR2.6.1).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Background {
    /// The theme's canvas colour.
    #[default]
    Default,
    Color { color: ColorRef },
    Image { asset: AssetId },
}

/// Grid display and snapping (DR2.6.2, DR2.6.3).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Grid {
    // ponytail: off by default, because the v3 board is flat grey (Milanote has no dot grid).
    #[serde(default)]
    pub is_shown: bool,
    /// Cell size in world units.
    #[serde(default = "default_grid_size")]
    pub size: f32,
    /// Moved and resized items land on the grid.
    #[serde(default)]
    pub snaps: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Grid { is_shown: false, size: DEFAULT_GRID_SIZE, snaps: false }
    }
}

fn default_grid_size() -> f32 {
    DEFAULT_GRID_SIZE
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Changes a board's settings: icon, colour, background, grid and start zoom (board settings menu).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardUpdate {
    pub board: BoardId,
    #[serde(default)]
    pub icon: Option<CardIcon>,
    /// `null` = neutral.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub color: Option<Option<ColorRef>>,
    #[serde(default)]
    pub background: Option<Background>,
    #[serde(default)]
    pub grid_shown: Option<bool>,
    /// 4–400 world units.
    #[serde(default)]
    pub grid_size: Option<f32>,
    #[serde(default)]
    pub snaps_to_grid: Option<bool>,
    /// 0.05–8 (1 = 100 %). `null` = 100 %.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub start_zoom: Option<Option<f32>>,
}

pub(crate) fn board_update(ws: &mut Workspace, update: &BoardUpdate) -> Result<Outcome, CommandError> {
    if let Some(size) = update.grid_size
        && !(MIN_GRID_SIZE..=MAX_GRID_SIZE).contains(&size)
    {
        return Err(CommandError(format!("grid_size must be {MIN_GRID_SIZE}–{MAX_GRID_SIZE}")));
    }
    if let Some(Some(zoom)) = update.start_zoom
        && !(MIN_START_ZOOM..=MAX_START_ZOOM).contains(&zoom)
    {
        return Err(CommandError(format!("start_zoom must be {MIN_START_ZOOM}–{MAX_START_ZOOM}")));
    }
    let Some(board) = ws.board_mut(update.board) else {
        return Err(CommandError(format!("board {} does not exist", update.board)));
    };
    let settings = &mut board.settings;
    patch::set(&mut settings.icon, &update.icon);
    patch::set(&mut settings.color, &update.color);
    patch::set(&mut settings.background, &update.background);
    patch::set(&mut settings.grid.is_shown, &update.grid_shown);
    patch::set(&mut settings.grid.size, &update.grid_size);
    patch::set(&mut settings.grid.snaps, &update.snaps_to_grid);
    patch::set(&mut settings.start_zoom, &update.start_zoom);
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_update_changes_only_the_given_settings_and_checks_ranges() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let update = BoardUpdate { board, grid_shown: Some(true), grid_size: Some(32.0), ..Default::default() };
        board_update(&mut ws, &update).unwrap();
        let settings = &ws.board(board).unwrap().settings;
        assert_eq!(settings.grid, Grid { is_shown: true, size: 32.0, snaps: false });
        assert_eq!(settings.icon, CardIcon::Auto);
        assert!(board_update(&mut ws, &BoardUpdate { board, grid_size: Some(1.0), ..Default::default() }).is_err());
        let zoom = BoardUpdate { board, start_zoom: Some(Some(20.0)), ..Default::default() };
        assert!(board_update(&mut ws, &zoom).is_err());
        assert!(board_update(&mut ws, &BoardUpdate { board: 99, ..Default::default() }).is_err());
    }
}
