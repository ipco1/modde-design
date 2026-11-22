//! Swatch: a card that shows a project colour (DR5.11). The colour itself is a project colour
//! (`ProjectInfo::colors`), so renaming or changing it updates every swatch that shows it, and
//! Design can turn it into a style later. `command::apply` checks that the colour exists.
//!
//! [`SwatchCreate`] adds one or more swatches at once, each with its project colour (named automatically, DR5.11.1).
//! It is how the app creates swatches ("New swatch", "Extract palette" on an image, DR5.11.3) and how an agent does.
//! The card layout numbers ([`card_height`] and the `CLASSIC_*`, `SPEC_*`, `CHIP_*` constants) live here so the
//! app paints the same boxes the core sizes.

use super::{kind_command, kind_mut, wrong_kind};
use crate::color::Color16;
use crate::color::names::readable_name;
use crate::command::{CommandError, Outcome, free_spot};
use crate::ids::ColorId;
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, Transform};
use crate::patch;
use crate::project_info::ProjectColor;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Width of a new Classic swatch card (world units).
pub const CARD_WIDTH: f32 = 160.0;
/// Width of a new Spec card: a format label and its value share a line, and `cmyk(84, 58, 0, 8)` needs it.
pub const SPEC_CARD_WIDTH: f32 = 208.0;
/// Width of a new Chip: the dot, a two-word name and `rgb(220, 38, 38)` on one line.
pub const CHIP_CARD_WIDTH: f32 = 256.0;
/// Gap between swatches created together in a row, and between an image and the palette under it (world units).
pub const ROW_GAP: f32 = 16.0;
/// Most colours one `swatch_create` takes.
pub const MAX_CREATE: usize = 16;
/// Colours "Extract palette" proposes (DR5.11.3: 5 to 8).
pub const PALETTE_SIZES: std::ops::RangeInclusive<usize> = 5..=8;
pub const DEFAULT_PALETTE_SIZE: usize = 6;

/// Inner padding of every swatch card (world units).
pub const CARD_PADDING: f32 = 12.0;
/// Classic: the colour block is this fraction of the card width tall.
pub const CLASSIC_BLOCK_RATIO: f32 = 0.875;
/// Spec: the colour block is this fraction of the card width tall.
pub const SPEC_BLOCK_RATIO: f32 = 0.5;
/// Height of the name line and of each value line (world units).
pub const NAME_ROW: f32 = 20.0;
pub const VALUE_ROW: f32 = 16.0;
/// Chip: the whole card is a pill this tall (world units).
pub const CHIP_HEIGHT: f32 = 40.0;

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

impl ColorFormat {
    /// The formats that write a value, in the order a Spec card lists them.
    pub const SHOWN: [ColorFormat; 4] = [ColorFormat::Hex, ColorFormat::Rgb, ColorFormat::Hsl, ColorFormat::Cmyk];

    /// Short label, such as "HEX".
    pub fn label(self) -> &'static str {
        match self {
            ColorFormat::Hex => "HEX",
            ColorFormat::Rgb => "RGB",
            ColorFormat::Hsl => "HSL",
            ColorFormat::Cmyk => "CMYK",
            ColorFormat::Hidden => "Hidden",
        }
    }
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

impl SwatchStyle {
    pub const ALL: [SwatchStyle; 3] = [SwatchStyle::Classic, SwatchStyle::Spec, SwatchStyle::Chip];

    pub fn label(self) -> &'static str {
        match self {
            SwatchStyle::Classic => "Classic",
            SwatchStyle::Spec => "Spec",
            SwatchStyle::Chip => "Chip",
        }
    }
}

/// The value of `color` written in `format`, as a designer would type it: `#2563EB`, `rgb(37, 99, 235)`,
/// `hsl(221, 83%, 53%)`, `cmyk(84, 58, 0, 8)`. Translucent colours add their alpha. `None` for `Hidden`.
pub fn value_text(color: Color16, format: ColorFormat) -> Option<String> {
    let alpha = color.alpha();
    let is_opaque = color.a == u16::MAX;
    let text = match format {
        ColorFormat::Hex => color.to_hex(),
        ColorFormat::Rgb => {
            let crate::model::Rgba([r, g, b, _]) = color.into();
            if is_opaque { format!("rgb({r}, {g}, {b})") } else { format!("rgba({r}, {g}, {b}, {alpha:.2})") }
        }
        ColorFormat::Hsl => {
            let hsl = color.to_hsl();
            let (h, s, l) = (hsl.hue.round() % 360.0, hsl.saturation.round(), hsl.lightness.round());
            if is_opaque { format!("hsl({h}, {s}%, {l}%)") } else { format!("hsla({h}, {s}%, {l}%, {alpha:.2})") }
        }
        ColorFormat::Cmyk => {
            let cmyk = color.to_cmyk();
            let (c, m, y, k) = (cmyk.cyan.round(), cmyk.magenta.round(), cmyk.yellow.round(), cmyk.key.round());
            format!("cmyk({c}, {m}, {y}, {k})")
        }
        ColorFormat::Hidden => return None,
    };
    Some(text)
}

/// Height of a swatch card `width` wide: the colour block plus the text rows its style and format show.
/// The card follows this height when its width changes.
pub fn card_height(style: SwatchStyle, format: ColorFormat, width: f32) -> f32 {
    let value_rows = if format == ColorFormat::Hidden { 0.0 } else { VALUE_ROW };
    match style {
        SwatchStyle::Classic => width * CLASSIC_BLOCK_RATIO + CARD_PADDING * 2.0 + NAME_ROW + value_rows,
        SwatchStyle::Spec => {
            let rows = VALUE_ROW * ColorFormat::SHOWN.len() as f32;
            width * SPEC_BLOCK_RATIO + CARD_PADDING * 2.0 + NAME_ROW + rows
        }
        SwatchStyle::Chip => CHIP_HEIGHT,
    }
}

/// Size of a new card of `style` and `format`; a card that changes style takes its new style's width.
pub fn card_size(style: SwatchStyle, format: ColorFormat) -> V2 {
    let width = match style {
        SwatchStyle::Classic => CARD_WIDTH,
        SwatchStyle::Spec => SPEC_CARD_WIDTH,
        SwatchStyle::Chip => CHIP_CARD_WIDTH,
    };
    v2(width, card_height(style, format, width))
}

/// Center of the first card of a row of swatches of `card_size` under `item` (its transform), left-aligned with it,
/// [`ROW_GAP`] below. Where "Extract palette" puts the palette of an image.
pub fn row_under(item: &Transform, card_size: V2) -> V2 {
    let bounds = item.aabb();
    v2(bounds.min.x + card_size.x * 0.5, bounds.max.y + ROW_GAP + card_size.y * 0.5)
}

kind_command!(
    /// Edits a swatch.
    SwatchCommand { Update(SwatchUpdate) }
);

/// Changes which project colour a swatch shows, the value format or the card style (swatch inspector).
/// To rename or change the colour itself, use `project_color_update`.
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
    let SwatchCommand::Update(update) = cmd;
    let is_new_style = update.style.is_some_and(|style| style != swatch.style);
    patch::set(&mut swatch.color, &update.color);
    patch::set(&mut swatch.format, &update.format);
    patch::set(&mut swatch.style, &update.style);
    let (style, format) = (swatch.style, swatch.format);
    if let Some(found) = doc.item_mut(item) {
        let width = if is_new_style { card_size(style, format).x } else { found.transform.size.x };
        found.transform.size = v2(width, card_height(style, format, width));
    }
    Ok(Outcome::default())
}

// ------------------------------------------------------------------ create

/// Adds swatch cards, one per colour, in a row from `at` (canvas "New swatch", "Extract palette" on an image,
/// the eyedropper). Each colour becomes a colour of the board's project, named automatically ("Royal Blue")
/// unless a name is given; a colour the project already has (same value) is reused, so its swatches stay
/// linked. Returns the new items, and in `colors` the project colours it created.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SwatchCreate {
    pub board: BoardId,
    /// 1–16 colours, left to right.
    pub colors: Vec<NewSwatch>,
    /// Center of the first card. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    #[serde(default)]
    pub format: ColorFormat,
    #[serde(default)]
    pub style: SwatchStyle,
    /// Also show the new colours in every colour picker of the project (Brand colours, DR5.11.4).
    #[serde(default)]
    pub is_in_palette: bool,
}

/// One colour of `swatch_create`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewSwatch {
    /// `#RRGGBB`, `#RGB` or `#RRGGBBAA`.
    pub hex: String,
    /// Default: a readable name for the colour. Ignored when the project already has this colour.
    #[serde(default)]
    pub name: Option<String>,
}

pub(crate) fn create(ws: &mut Workspace, create: &SwatchCreate) -> Result<Outcome, CommandError> {
    if create.colors.is_empty() || create.colors.len() > MAX_CREATE {
        return super::error(format!("pass 1 to {MAX_CREATE} colours, got {}", create.colors.len()));
    }
    let mut values = Vec::with_capacity(create.colors.len());
    for color in &create.colors {
        match Color16::from_hex(&color.hex) {
            Some(value) => values.push(value),
            None => return super::error(format!("`{}` is not a colour; use #RRGGBB", color.hex)),
        }
    }
    if ws.board(create.board).is_none() {
        return super::error(format!("board {} does not exist", create.board));
    }

    let mut outcome = Outcome::default();
    let mut shown = Vec::with_capacity(values.len());
    for (value, color) in values.into_iter().zip(&create.colors) {
        let existing = ws.project_info(create.board).colors.iter().find(|known| known.value == value).map(|c| c.id);
        if let Some(id) = existing {
            shown.push(id);
            continue;
        }
        let id = ColorId(ws.alloc_id());
        let name = color.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| readable_name(value)).to_owned();
        let project_color = ProjectColor { id, name, value, is_in_palette: create.is_in_palette };
        let info = ws.project_info_mut(create.board).expect("board checked above");
        info.colors.push(project_color);
        outcome.colors.push(id);
        shown.push(id);
    }

    let doc = &mut ws.board_mut(create.board).expect("board checked above").doc;
    let size = card_size(create.style, create.format);
    let first = create.at.unwrap_or_else(|| free_spot(doc) + size * 0.5);
    for (index, color) in shown.into_iter().enumerate() {
        let pos = first + v2(index as f32 * (size.x + ROW_GAP), 0.0);
        let swatch = Swatch { color, format: create.format, style: create.style };
        outcome.items.push(doc.add_item(ItemKind::Swatch(swatch), pos, size));
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Stamp;
    use crate::command::{self, Command};
    use crate::model::Rgba;

    fn new_swatch(hex: &str) -> NewSwatch {
        NewSwatch { hex: hex.into(), name: None }
    }

    fn swatch_create(board: BoardId, colors: Vec<NewSwatch>) -> Command {
        let create = SwatchCreate {
            board,
            colors,
            at: Some(v2(0.0, 0.0)),
            format: ColorFormat::Hex,
            style: SwatchStyle::Classic,
            is_in_palette: false,
        };
        Command::SwatchCreate(create)
    }

    #[test]
    fn values_are_written_the_way_designers_type_them() {
        let blue = Color16::from_hex("#2563EB").unwrap();
        assert_eq!(value_text(blue, ColorFormat::Hex).unwrap(), "#2563EB");
        assert_eq!(value_text(blue, ColorFormat::Rgb).unwrap(), "rgb(37, 99, 235)");
        assert_eq!(value_text(blue, ColorFormat::Hsl).unwrap(), "hsl(221, 83%, 53%)");
        assert_eq!(value_text(blue, ColorFormat::Cmyk).unwrap(), "cmyk(84, 58, 0, 8)");
        assert_eq!(value_text(blue, ColorFormat::Hidden), None);
        let glass = Color16::from_hex("#2563EB80").unwrap();
        assert_eq!(value_text(glass, ColorFormat::Rgb).unwrap(), "rgba(37, 99, 235, 0.50)");
    }

    #[test]
    fn a_new_classic_swatch_has_the_default_swatch_size() {
        let size = v2(CARD_WIDTH, card_height(SwatchStyle::Classic, ColorFormat::Hex, CARD_WIDTH));
        assert_eq!(size, command::default_size(&ItemKind::Swatch(Swatch {
            color: ColorId(0),
            format: ColorFormat::Hex,
            style: SwatchStyle::Classic,
        })));
    }

    #[test]
    fn swatch_create_names_new_colours_and_lines_the_cards_up() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let mut named = new_swatch("#16A34A");
        named.name = Some("Moss".into());
        let cmd = swatch_create(project, vec![new_swatch("#2563EB"), named]);
        let outcome = command::apply(&mut ws, &cmd, &Stamp::default()).unwrap();
        assert_eq!(outcome.items.len(), 2);
        let names: Vec<&str> = ws.project_info(project).colors.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Royal Blue", "Moss"]);
        let doc = &ws.board(project).unwrap().doc;
        let first = doc.item(outcome.items[0]).unwrap().transform.pos;
        let second = doc.item(outcome.items[1]).unwrap().transform.pos;
        assert_eq!(second - first, v2(CARD_WIDTH + ROW_GAP, 0.0));
        assert!(doc.item(outcome.items[1]).unwrap().created.is_some(), "new cards are stamped");
    }

    #[test]
    fn swatch_create_reuses_a_project_colour_with_the_same_value() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let first = command::apply(&mut ws, &swatch_create(project, vec![new_swatch("#2563eb")]), &Stamp::default());
        let first = first.unwrap();
        let again = command::apply(&mut ws, &swatch_create(project, vec![new_swatch("#2563EB")]), &Stamp::default());
        let again = again.unwrap();
        assert!(again.colors.is_empty());
        assert_eq!(ws.project_info(project).colors.len(), 1);
        let shown = |items: &[Id]| match &ws.board(project).unwrap().doc.item(items[0]).unwrap().kind {
            ItemKind::Swatch(swatch) => swatch.color,
            _ => panic!("not a swatch"),
        };
        assert_eq!(shown(&first.items), shown(&again.items));
        assert_eq!(Rgba::from(ws.project_info(project).colors[0].value), Rgba::rgb(0x25, 0x63, 0xEB));
    }

    #[test]
    fn swatch_create_refuses_bad_input_and_changes_nothing() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let bad = swatch_create(project, vec![new_swatch("#2563EB"), new_swatch("spooky")]);
        assert!(command::apply(&mut ws, &bad, &Stamp::default()).is_err());
        assert!(command::apply(&mut ws, &swatch_create(project, Vec::new()), &Stamp::default()).is_err());
        let too_many = vec![new_swatch("#000"); MAX_CREATE + 1];
        assert!(command::apply(&mut ws, &swatch_create(project, too_many), &Stamp::default()).is_err());
        assert!(command::apply(&mut ws, &swatch_create(999, vec![new_swatch("#000")]), &Stamp::default()).is_err());
        assert!(ws.project_info(project).colors.is_empty());
        assert!(ws.board(project).unwrap().doc.items.is_empty());
    }

    #[test]
    fn changing_the_style_resizes_the_card_to_its_layout() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let outcome = command::apply(&mut ws, &swatch_create(project, vec![new_swatch("#000")]), &Stamp::default());
        let item = outcome.unwrap().items[0];
        let update = SwatchUpdate { board: project, item, style: Some(SwatchStyle::Chip), ..Default::default() };
        command::apply(&mut ws, &Command::Swatch(SwatchCommand::Update(update)), &Stamp::default()).unwrap();
        let card = ws.board(project).unwrap().doc.item(item).unwrap();
        assert_eq!(card.transform.size, v2(CHIP_CARD_WIDTH, CHIP_HEIGHT));
        let update = SwatchUpdate { board: project, item, format: Some(ColorFormat::Hidden), ..Default::default() };
        command::apply(&mut ws, &Command::Swatch(SwatchCommand::Update(update)), &Stamp::default()).unwrap();
        let card = ws.board(project).unwrap().doc.item(item).unwrap();
        assert_eq!(card.transform.size.x, CHIP_CARD_WIDTH, "only a new style resets the width");
    }

    #[test]
    fn a_row_under_an_item_is_left_aligned_below_it() {
        let image = Transform::new(v2(100.0, 100.0), v2(200.0, 100.0));
        let at = row_under(&image, v2(160.0, 200.0));
        assert_eq!(at, v2(0.0 + 80.0, 150.0 + ROW_GAP + 100.0));
    }
}
