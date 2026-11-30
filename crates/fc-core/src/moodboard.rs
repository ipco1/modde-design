//! What a Draft board (a mood board) holds for a design to start from: its colours (swatch cards), its images and
//! GIFs (by asset id, with their card sizes) and its fonts (font cards and the families its texts use). Read by
//! `moodboard_read` from any board of the workspace, so an agent in a design space can take a mood board's palette
//! into variables and its pictures into image nodes by asset reference (DA7). Nothing changes.

use crate::assets::MediaKind;
use crate::model::{Id, ItemKind};
use crate::query::BoardView;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most entries of each list one read returns; the answer says when one was cut.
pub const MAX_ENTRIES: usize = 500;

/// Reads a board's colours, images and fonts (Draft: what you see on the mood board), for a design to use: colours as
/// variables (`variables_set`), images as image nodes (`design_apply` `{"type": "image", "asset": …}`), fonts as text
/// families. Any board of the workspace; nothing changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MoodboardRead {
    pub board: BoardId,
}

/// The answer of `moodboard_read`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Moodboard {
    pub board: BoardId,
    pub name: String,
    pub colors: Vec<SourceColor>,
    pub images: Vec<SourceImage>,
    pub fonts: Vec<SourceFont>,
    /// A list had more than [`MAX_ENTRIES`]; the rest is left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_cut: bool,
}

/// A colour of the board: a swatch card's project colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SourceColor {
    /// The project colour's name, as written on the swatch.
    pub name: String,
    /// `#RRGGBB` (or `#RRGGBBAA`).
    pub hex: String,
    /// A variable name made from it: lower case, words joined by `-` (`"Wax red"` → `wax-red`).
    pub token: String,
    /// The swatch card.
    pub item: Id,
}

/// An image or GIF card of the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SourceImage {
    /// The asset id an image node takes as `asset`.
    pub asset: String,
    /// `image` or `gif`.
    pub media: String,
    pub item: Id,
    /// The card's size on the board (world units): its aspect ratio is the picture's (or its crop's).
    pub width: f32,
    pub height: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
}

/// A font family the board uses: a font card's, or a text's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SourceFont {
    pub family: String,
    /// The weights shown or used, smallest first.
    pub weights: Vec<u16>,
    /// The font card, if one shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Id>,
}

/// A variable name from a colour's name.
pub fn token_name(name: &str) -> String {
    let words: Vec<String> = name
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() { "color".into() } else { words.join("-") }
}

/// The colours, images and fonts of the board `view` shows, in its stacking order.
pub fn read(view: &BoardView) -> Moodboard {
    let mut board = Moodboard { board: view.id, name: view.name.clone(), ..Moodboard::default() };
    for item in &view.items {
        match &item.kind {
            ItemKind::Swatch(swatch) => {
                let Some(color) = view.project.colors.iter().find(|color| color.id == swatch.color) else { continue };
                if board.colors.iter().any(|known| known.hex == color.value.to_hex()) {
                    continue;
                }
                board.colors.push(SourceColor {
                    name: color.name.clone(),
                    hex: color.value.to_hex(),
                    token: token_name(&color.name),
                    item: item.id,
                });
            }
            ItemKind::Media { asset, media: media @ (MediaKind::Image | MediaKind::Gif) } => {
                let media = if *media == MediaKind::Gif { "gif" } else { "image" };
                board.images.push(SourceImage {
                    asset: asset.clone(),
                    media: media.into(),
                    item: item.id,
                    width: item.transform.size.x,
                    height: item.transform.size.y,
                    caption: item.caption.clone(),
                });
            }
            ItemKind::Font(sample) => {
                let Some(font) = view.project.fonts.iter().find(|font| font.id == sample.font) else { continue };
                let weights = if sample.weights.is_empty() { font.weights.clone() } else { sample.weights.clone() };
                add_font(&mut board.fonts, &font.family, &weights, Some(item.id));
            }
            ItemKind::Text { .. } => {
                let Some(typeface) = &item.typeface else { continue };
                let Some(family) = &typeface.family else { continue };
                add_font(&mut board.fonts, family, &[typeface.weight], None);
            }
            _ => {}
        }
    }
    let longest = board.colors.len().max(board.images.len()).max(board.fonts.len());
    board.is_cut = longest > MAX_ENTRIES;
    board.colors.truncate(MAX_ENTRIES);
    board.images.truncate(MAX_ENTRIES);
    board.fonts.truncate(MAX_ENTRIES);
    board
}

fn add_font(fonts: &mut Vec<SourceFont>, family: &str, weights: &[u16], item: Option<Id>) {
    let index = match fonts.iter().position(|font| font.family.eq_ignore_ascii_case(family)) {
        Some(index) => index,
        None => {
            fonts.push(SourceFont { family: family.to_owned(), weights: Vec::new(), item });
            fonts.len() - 1
        }
    };
    let font = &mut fonts[index];
    font.item = font.item.or(item);
    for weight in weights {
        if !font.weights.contains(weight) {
            font.weights.push(*weight);
        }
    }
    font.weights.sort_unstable();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_names_become_variable_names() {
        assert_eq!(token_name("Wax red"), "wax-red");
        assert_eq!(token_name("  Moss/Deep  "), "moss-deep");
        assert_eq!(token_name("Ñandú 2"), "ñandú-2");
        assert_eq!(token_name("—"), "color");
    }
}
