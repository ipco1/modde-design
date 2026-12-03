//! Design paint (D1, D7, D8, D9): what a shape has beyond its one fill colour and one stroke colour. Stacked fills
//! (solid, linear, radial and angular gradients, images), the stroke's position, dashes, caps and joins, effects (drop and
//! inner shadows, layer and background blur) and a blend mode.
//!
//! It lives in `Item::paint`, `None` for every item nobody styled this way, so Draft boards and old files carry
//! nothing. The item's `style.fill` stays its first fill and `style.stroke`/`stroke_width` its stroke colour and
//! width: [`Paint::fills`] are painted over `style.fill`, bottom to top, as Figma's fill list is.
//!
//! [`PaintCommand`] is wrapped by `Command::Paint` (`paint_update`). Each list is replaced whole, so two edits of
//! different lists never mix.
//!
//! **Variables in paint.** A gradient stop and a shadow can name a colour variable (`variable`). The colour next to
//! it is the value the variable had when last resolved: `variables::resolve` rewrites it after every board command
//! and every mode switch, so readers (canvas, SVG, checks) never look a variable up.

use crate::assets::AssetId;
use crate::command::{CommandError, Outcome};
use crate::kinds::{kind_command, wrong_kind};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, Rgba};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most fills or effects one item keeps.
pub const MAX_LAYERS: usize = 16;
/// Stops a gradient has, at least and at most.
pub const MIN_STOPS: usize = 2;
pub const MAX_STOPS: usize = 16;
/// Numbers a dash pattern has at most, and the longest dash or gap (world units).
pub const MAX_DASHES: usize = 8;
pub const MAX_DASH: f32 = 1_000.0;
/// The widest stroke on one side (world units); the same as a uniform stroke's.
pub const MAX_SIDE_WIDTH: f32 = 200.0;
/// The widest blur and the farthest shadow offset or spread (world units).
pub const MAX_BLUR: f32 = 250.0;
pub const MAX_OFFSET: f32 = 1_000.0;
/// What an image fill's `scale` can be (crop and tile).
pub const MIN_IMAGE_SCALE: f32 = 0.01;
pub const MAX_IMAGE_SCALE: f32 = 100.0;

/// An item's paint beyond its style. Every part is optional in JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Paint {
    /// Fills painted over the item's `style.fill`, bottom to top.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<Fill>,
    /// How the item's stroke (its `style.stroke` and `stroke_width`) is drawn.
    #[serde(default, skip_serializing_if = "StrokeStyle::is_default")]
    pub stroke: StrokeStyle,
    /// Effects, in the order of the properties panel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// How the item mixes with what is under it.
    #[serde(default, skip_serializing_if = "BlendMode::is_normal")]
    pub blend: BlendMode,
}

impl Paint {
    pub fn is_empty(&self) -> bool {
        self == &Paint::default()
    }

    /// The visible effects of one kind, in order.
    pub fn visible_effects(&self) -> impl Iterator<Item = &EffectKind> {
        self.effects.iter().filter(|effect| effect.is_visible).map(|effect| &effect.kind)
    }

    /// Every variable name a gradient stop or a shadow follows, in order (a name can repeat).
    pub fn variables(&self) -> impl Iterator<Item = &String> {
        let stops = self.fills.iter().filter_map(|fill| fill.kind.stops()).flatten();
        let shadows = self.effects.iter().filter_map(|effect| match &effect.kind {
            EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => Some(shadow),
            EffectKind::LayerBlur { .. } | EffectKind::BackgroundBlur { .. } => None,
        });
        stops.filter_map(|stop| stop.variable.as_ref()).chain(shadows.filter_map(|shadow| shadow.variable.as_ref()))
    }

    /// Every variable binding, to rename or resolve.
    pub fn variables_mut(&mut self) -> impl Iterator<Item = &mut Option<String>> {
        let stops = self.fills.iter_mut().filter_map(|fill| fill.kind.stops_mut()).flatten();
        let shadows = self.effects.iter_mut().filter_map(|effect| match &mut effect.kind {
            EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => Some(shadow),
            EffectKind::LayerBlur { .. } | EffectKind::BackgroundBlur { .. } => None,
        });
        stops.map(|stop| &mut stop.variable).chain(shadows.map(|shadow| &mut shadow.variable))
    }
}

/// One fill layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Fill {
    pub kind: FillKind,
    /// 0 to 1, on top of the colours' own alpha.
    #[serde(default = "one")]
    pub opacity: f32,
    /// The eye in the fill row: a hidden fill is kept but not painted.
    #[serde(default = "yes")]
    pub is_visible: bool,
}

impl Fill {
    pub fn solid(color: Rgba) -> Fill {
        Fill { kind: FillKind::Solid { color }, opacity: 1.0, is_visible: true }
    }
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

/// What a fill paints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FillKind {
    Solid {
        color: Rgba,
    },
    /// Colour changes along a line through the centre at `angle_degrees` (0 is left to right, 90 top to bottom),
    /// across the whole box.
    Linear {
        angle_degrees: f32,
        stops: Vec<GradientStop>,
    },
    /// Colour changes from the centre (stop 0) out to the box's edge (stop 1), stretched with the box.
    Radial {
        stops: Vec<GradientStop>,
    },
    /// Colour changes turning clockwise round the centre, from the direction `angle_degrees` (0 points right, 90
    /// down, as `Linear`'s; -90 is straight up, where CSS starts). The angle is true on screen, so a wide box does
    /// not stretch it. CSS `conic-gradient(from {angle_degrees + 90}deg, ...)`.
    Angular {
        #[serde(default)]
        angle_degrees: f32,
        stops: Vec<GradientStop>,
    },
    /// A picture from the project's assets.
    Image {
        asset: AssetId,
        fit: ImageFit,
        #[serde(default = "one")]
        scale: f32,
    },
}

impl FillKind {
    /// The stops of a gradient; `None` for solid colours and images.
    pub fn stops(&self) -> Option<&[GradientStop]> {
        match self {
            FillKind::Linear { stops, .. } | FillKind::Radial { stops } | FillKind::Angular { stops, .. } => {
                Some(stops)
            }
            FillKind::Solid { .. } | FillKind::Image { .. } => None,
        }
    }

    pub fn stops_mut(&mut self) -> Option<&mut Vec<GradientStop>> {
        match self {
            FillKind::Linear { stops, .. } | FillKind::Radial { stops } | FillKind::Angular { stops, .. } => {
                Some(stops)
            }
            FillKind::Solid { .. } | FillKind::Image { .. } => None,
        }
    }
}

/// A colour at a place along a gradient, 0 to 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GradientStop {
    pub at: f32,
    pub color: Rgba,
    /// A colour variable this stop follows (without the `$`). `color` is kept in step with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
}

impl GradientStop {
    /// A stop that follows no variable.
    pub const fn new(at: f32, color: Rgba) -> GradientStop {
        GradientStop { at, color, variable: None }
    }
}

/// How an image fill sits in the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    /// Covers the whole box, cut on the long side (CSS `cover`).
    #[default]
    Fill,
    /// Fits inside the box whole, leaving bands (CSS `contain`).
    Fit,
    /// At `scale` times its pixel size, centred, cut by the shape.
    Crop,
    /// Repeated at `scale` times its pixel size from the box's top-left corner.
    Tile,
}

/// Where a stroke sits on the outline, and how its line looks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StrokeStyle {
    /// `None`: the kind's own (inside for rectangles and frames, centre for the rest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<StrokeAlign>,
    /// Dash and gap lengths, repeated (world units). Empty is a solid line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dashes: Vec<f32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub cap: StrokeCap,
    #[serde(default, skip_serializing_if = "is_default")]
    pub join: StrokeJoin,
    /// A different width per side (CSS `border-top` and friends), drawn inside the box of a rectangle or frame.
    /// While it is set `style.stroke_width` mirrors the widest side, and dashes, caps, joins and `align` don't
    /// apply. `None`: one width on every side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<SideWidths>,
}

/// The stroke width of each side of a box (world units).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SideWidths {
    #[serde(default)]
    pub top: f32,
    #[serde(default)]
    pub right: f32,
    #[serde(default)]
    pub bottom: f32,
    #[serde(default)]
    pub left: f32,
}

/// Sides to change, by name; a side left out keeps its width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SideWidthsUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<f32>,
}

impl SideWidthsUpdate {
    /// `widths` with the sides named here replaced.
    pub fn over(&self, widths: SideWidths) -> SideWidths {
        SideWidths {
            top: self.top.unwrap_or(widths.top),
            right: self.right.unwrap_or(widths.right),
            bottom: self.bottom.unwrap_or(widths.bottom),
            left: self.left.unwrap_or(widths.left),
        }
    }
}

impl SideWidths {
    pub const fn uniform(width: f32) -> Self {
        SideWidths { top: width, right: width, bottom: width, left: width }
    }

    pub fn to_array(self) -> [f32; 4] {
        [self.top, self.right, self.bottom, self.left]
    }

    pub fn is_uniform(self) -> bool {
        self.top == self.right && self.right == self.bottom && self.bottom == self.left
    }

    pub fn largest(self) -> f32 {
        self.to_array().into_iter().fold(0.0, f32::max)
    }

    fn is_valid(self) -> bool {
        self.to_array().iter().all(|width| width.is_finite() && (0.0..=MAX_SIDE_WIDTH).contains(width))
    }
}

/// Sets an item's stroke widths: one width on every side when `sides` are equal, else a width per side. The
/// uniform `style.stroke_width` follows the widest side. The item must take stroke styles and, for different sides,
/// be a rectangle or frame.
pub fn set_side_widths(item: &mut crate::model::Item, sides: SideWidths) -> Result<(), CommandError> {
    if !sides.is_valid() {
        return refuse(format!("stroke widths are numbers from 0 to {MAX_SIDE_WIDTH}"));
    }
    if !sides.is_uniform() && !matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Frame(_)) {
        return refuse("only rectangles and frames take a different stroke width per side");
    }
    item.style.stroke_width = sides.largest();
    let mut stroke = item.paint.as_ref().map(|paint| paint.stroke.clone()).unwrap_or_default();
    stroke.sides = if sides.is_uniform() { None } else { Some(sides) };
    let mut paint = item.paint.take().unwrap_or_default();
    paint.stroke = stroke;
    item.paint = if paint.is_empty() { None } else { Some(paint) };
    Ok(())
}

/// Takes the per-side widths off an item (a single width was set).
pub fn clear_side_widths(item: &mut crate::model::Item) {
    let Some(paint) = &mut item.paint else { return };
    if paint.stroke.sides.take().is_some() && paint.is_empty() {
        item.paint = None;
    }
}

impl StrokeStyle {
    pub fn is_default(&self) -> bool {
        self == &StrokeStyle::default()
    }
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    value == &T::default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StrokeAlign {
    Inside,
    Center,
    Outside,
}

/// The ends of an open path's stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StrokeCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// The corners of a stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StrokeJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// One effect layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Effect {
    pub kind: EffectKind,
    #[serde(default = "yes")]
    pub is_visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EffectKind {
    /// A shadow under the shape.
    DropShadow(Shadow),
    /// A shadow inside the shape's edge.
    InnerShadow(Shadow),
    /// Blurs the shape itself by `radius` (world units).
    LayerBlur { radius: f32 },
    /// Blurs what is behind the shape by `radius`, for frosted glass (world units).
    BackgroundBlur { radius: f32 },
}

/// A shadow: offset, blur and spread in world units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Shadow {
    pub offset: V2,
    pub blur: f32,
    #[serde(default)]
    pub spread: f32,
    pub color: Rgba,
    /// A colour variable the shadow's colour follows (without the `$`). `color` is kept in step with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
}

impl Shadow {
    /// The properties panel's new drop shadow: Figma's 0, 4, blur 4, black 25 %.
    pub const fn new_drop() -> Shadow {
        Shadow { offset: v2(0.0, 4.0), blur: 4.0, spread: 0.0, color: Rgba([0, 0, 0, 64]), variable: None }
    }
}

/// How a layer mixes with what is under it (CSS `mix-blend-mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    pub const ALL: [BlendMode; 16] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
    ];

    pub fn is_normal(&self) -> bool {
        *self == BlendMode::Normal
    }

    /// The CSS name (`mix-blend-mode`), which the properties panel shows too.
    pub fn css_name(self) -> &'static str {
        match self {
            BlendMode::Normal => "normal",
            BlendMode::Multiply => "multiply",
            BlendMode::Screen => "screen",
            BlendMode::Overlay => "overlay",
            BlendMode::Darken => "darken",
            BlendMode::Lighten => "lighten",
            BlendMode::ColorDodge => "color-dodge",
            BlendMode::ColorBurn => "color-burn",
            BlendMode::HardLight => "hard-light",
            BlendMode::SoftLight => "soft-light",
            BlendMode::Difference => "difference",
            BlendMode::Exclusion => "exclusion",
            BlendMode::Hue => "hue",
            BlendMode::Saturation => "saturation",
            BlendMode::Color => "color",
            BlendMode::Luminosity => "luminosity",
        }
    }
}

/// The kinds that take fills and stroke styles: shapes, paths and frames.
pub fn takes_fills(kind: &ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Path { .. } | ItemKind::Polygon(_) | ItemKind::Frame(_)
    )
}

/// The kinds that take a list of fills: those that take fills and stroke styles, and text labels, whose glyphs are
/// painted with the fills (CSS `background-clip: text`; an image fill is left out there). A text has no stroke style.
pub fn takes_fill_layers(kind: &ItemKind) -> bool {
    takes_fills(kind) || matches!(kind, ItemKind::Text { .. })
}

/// The kinds that take effects and blend modes: the shapes plus text, images and groups.
pub fn takes_effects(kind: &ItemKind) -> bool {
    takes_fills(kind) || matches!(kind, ItemKind::Text { .. } | ItemKind::Media { .. } | ItemKind::Group(_))
}

kind_command!(
    /// Edits an item's design paint.
    PaintCommand { Update(PaintUpdate) }
);

/// Sets an item's extra fills, stroke style, effects or blend mode (Design properties panel: Fill, Stroke and
/// Effects sections). Each list given replaces the old one whole; leave a field out to keep it. Fills and stroke
/// styles are for rectangles, ellipses, polygons, paths and frames (a text label takes fills too, painted over its
/// glyphs: CSS `background-clip: text`, so a gradient fill makes a gradient headline; image fills are left out
/// there); effects and blend modes also for text labels, images and groups. The first fill and the stroke colour
/// and width stay `item_style`'s. A background blur is drawn on the canvas, the SVG export and `design_render`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PaintUpdate {
    pub board: BoardId,
    pub item: Id,
    /// Fills over the item's own fill, bottom to top (at most 16).
    #[serde(default)]
    pub fills: Option<Vec<Fill>>,
    #[serde(default)]
    pub stroke: Option<StrokeStyle>,
    /// At most 16.
    #[serde(default)]
    pub effects: Option<Vec<Effect>>,
    #[serde(default)]
    pub blend: Option<BlendMode>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &PaintCommand) -> Result<Outcome, CommandError> {
    let PaintCommand::Update(update) = cmd;
    let Some(item) = doc.item_mut(update.item) else {
        return Err(CommandError(format!("item {} does not exist on this board", update.item)));
    };
    if update.fills.is_some() && !takes_fill_layers(&item.kind) {
        return Err(wrong_kind(update.item, "shape, path, frame or text", &item.kind));
    }
    if update.stroke.is_some() && !takes_fills(&item.kind) {
        return Err(wrong_kind(update.item, "shape, path or frame", &item.kind));
    }
    let wants_effects = update.effects.is_some() || update.blend.is_some();
    if wants_effects && !takes_effects(&item.kind) {
        return Err(wrong_kind(update.item, "shape, text, image or group", &item.kind));
    }
    let fills = update.fills.as_deref().map(checked_fills).transpose()?;
    if let Some(stroke) = &update.stroke {
        check_stroke(stroke)?;
        if let Some(sides) = stroke.sides {
            check_sides(sides, &item.kind)?;
        }
    }
    let effects = update.effects.as_deref().map(checked_effects).transpose()?;
    let mut paint = item.paint.clone().unwrap_or_default();
    if let Some(fills) = fills {
        paint.fills = fills;
    }
    if let Some(stroke) = &update.stroke {
        paint.stroke = stroke.clone();
        if let Some(sides) = stroke.sides {
            item.style.stroke_width = sides.largest();
        }
    }
    if let Some(effects) = effects {
        paint.effects = effects;
    }
    if let Some(blend) = update.blend {
        paint.blend = blend;
    }
    item.paint = if paint.is_empty() { None } else { Some(paint) };
    Ok(Outcome::default())
}

/// Replaces an item's fills (`design_apply`'s `fills`), with the same checks as `paint_update`.
pub(crate) fn set_fills(item: &mut crate::model::Item, fills: &[Fill]) -> Result<(), CommandError> {
    if !takes_fill_layers(&item.kind) {
        return Err(wrong_kind(item.id, "shape, path, frame or text", &item.kind));
    }
    let mut paint = item.paint.take().unwrap_or_default();
    let result = checked_fills(fills).map(|fills| paint.fills = fills);
    item.paint = if paint.is_empty() { None } else { Some(paint) };
    result
}

/// Replaces an item's effects (`design_apply`'s `effects`), with the same checks as `paint_update`.
pub(crate) fn set_effects(item: &mut crate::model::Item, effects: &[Effect]) -> Result<(), CommandError> {
    if !takes_effects(&item.kind) {
        return Err(wrong_kind(item.id, "shape, text, image or group", &item.kind));
    }
    let mut paint = item.paint.take().unwrap_or_default();
    let result = checked_effects(effects).map(|effects| paint.effects = effects);
    item.paint = if paint.is_empty() { None } else { Some(paint) };
    result
}

fn refuse<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}

/// The fills as they are stored: checked, with their variable names cleaned.
fn checked_fills(fills: &[Fill]) -> Result<Vec<Fill>, CommandError> {
    check_fills(fills)?;
    let mut fills = fills.to_vec();
    for stop in fills.iter_mut().filter_map(|fill| fill.kind.stops_mut()).flatten() {
        clean_variable(&mut stop.variable)?;
    }
    Ok(fills)
}

/// The effects as they are stored: checked, with their variable names cleaned.
fn checked_effects(effects: &[Effect]) -> Result<Vec<Effect>, CommandError> {
    check_effects(effects)?;
    let mut effects = effects.to_vec();
    for effect in &mut effects {
        if let EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) = &mut effect.kind {
            clean_variable(&mut shadow.variable)?;
        }
    }
    Ok(effects)
}

/// A variable name without the `$` or spaces around it; an empty one means unbound.
fn clean_variable(variable: &mut Option<String>) -> Result<(), CommandError> {
    let Some(name) = variable.as_deref() else { return Ok(()) };
    let clean = name.trim().trim_start_matches('$').trim();
    if clean.chars().count() > crate::variables::MAX_NAME_CHARS {
        return refuse(format!("a variable name has at most {} characters", crate::variables::MAX_NAME_CHARS));
    }
    *variable = if clean.is_empty() { None } else { Some(clean.to_owned()) };
    Ok(())
}

fn check_fills(fills: &[Fill]) -> Result<(), CommandError> {
    if fills.len() > MAX_LAYERS {
        return refuse(format!("an item has at most {MAX_LAYERS} fills"));
    }
    for fill in fills {
        if !(fill.opacity.is_finite() && (0.0..=1.0).contains(&fill.opacity)) {
            return refuse("a fill's opacity is 0 to 1");
        }
        match &fill.kind {
            FillKind::Solid { .. } => {}
            FillKind::Linear { angle_degrees, stops } => {
                if !angle_degrees.is_finite() {
                    return refuse("a gradient's angle must be a number");
                }
                check_stops(stops)?;
            }
            FillKind::Radial { stops } => check_stops(stops)?,
            FillKind::Angular { angle_degrees, stops } => {
                if !angle_degrees.is_finite() {
                    return refuse("a gradient's angle must be a number");
                }
                check_stops(stops)?;
            }
            FillKind::Image { asset, scale, .. } => {
                if !crate::assets::is_asset_id(asset) {
                    return refuse(format!("{asset:?} is not an asset id; import the image with media_import first"));
                }
                if !(scale.is_finite() && (MIN_IMAGE_SCALE..=MAX_IMAGE_SCALE).contains(scale)) {
                    return refuse(format!("an image fill's scale is {MIN_IMAGE_SCALE} to {MAX_IMAGE_SCALE}"));
                }
            }
        }
    }
    Ok(())
}

fn check_stops(stops: &[GradientStop]) -> Result<(), CommandError> {
    if !(MIN_STOPS..=MAX_STOPS).contains(&stops.len()) {
        return refuse(format!("a gradient has {MIN_STOPS} to {MAX_STOPS} stops"));
    }
    if stops.iter().any(|stop| !(stop.at.is_finite() && (0.0..=1.0).contains(&stop.at))) {
        return refuse("a gradient stop is at 0 to 1");
    }
    Ok(())
}

fn check_stroke(stroke: &StrokeStyle) -> Result<(), CommandError> {
    if stroke.dashes.len() > MAX_DASHES {
        return refuse(format!("a dash pattern has at most {MAX_DASHES} numbers"));
    }
    if stroke.dashes.iter().any(|dash| !(dash.is_finite() && (0.0..=MAX_DASH).contains(dash))) {
        return refuse(format!("dashes and gaps are 0 to {MAX_DASH}"));
    }
    if !stroke.dashes.is_empty() && stroke.dashes.iter().all(|dash| *dash == 0.0) {
        return refuse("a dash pattern needs a length above 0");
    }
    Ok(())
}

fn check_sides(sides: SideWidths, kind: &ItemKind) -> Result<(), CommandError> {
    if !sides.is_valid() {
        return refuse(format!("stroke widths are numbers from 0 to {MAX_SIDE_WIDTH}"));
    }
    if !matches!(kind, ItemKind::Rect { .. } | ItemKind::Frame(_)) {
        return refuse("only rectangles and frames take a different stroke width per side");
    }
    Ok(())
}

fn check_effects(effects: &[Effect]) -> Result<(), CommandError> {
    if effects.len() > MAX_LAYERS {
        return refuse(format!("an item has at most {MAX_LAYERS} effects"));
    }
    let in_range = |value: f32, max: f32| value.is_finite() && value.abs() <= max;
    for effect in effects {
        let is_valid = match &effect.kind {
            EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => {
                in_range(shadow.offset.x, MAX_OFFSET)
                    && in_range(shadow.offset.y, MAX_OFFSET)
                    && in_range(shadow.spread, MAX_OFFSET)
                    && in_range(shadow.blur, MAX_BLUR)
                    && shadow.blur >= 0.0
            }
            EffectKind::LayerBlur { radius } | EffectKind::BackgroundBlur { radius } => {
                in_range(*radius, MAX_BLUR) && *radius >= 0.0
            }
        };
        if !is_valid {
            return refuse(format!("blur is 0 to {MAX_BLUR}; offset and spread at most {MAX_OFFSET} either way"));
        }
    }
    Ok(())
}

/// The colour of a gradient at `at` (0 to 1): the stops sorted, the ends held.
pub fn gradient_color(stops: &[GradientStop], at: f32) -> Rgba {
    // The canvas asks once per vertex, so the usual sorted list is read in place.
    if stops.windows(2).all(|pair| pair[0].at <= pair[1].at) {
        return color_in_order(stops, at);
    }
    let mut sorted: Vec<GradientStop> = stops.to_vec();
    sorted.sort_by(|a, b| a.at.total_cmp(&b.at));
    color_in_order(&sorted, at)
}

fn color_in_order(sorted: &[GradientStop], at: f32) -> Rgba {
    let Some(first) = sorted.first() else { return Rgba::TRANSPARENT };
    if at <= first.at {
        return first.color;
    }
    for pair in sorted.windows(2) {
        let (from, to) = (&pair[0], &pair[1]);
        if at <= to.at {
            let span = (to.at - from.at).max(1e-6);
            return mix(from.color, to.color, (at - from.at) / span);
        }
    }
    sorted.last().map_or(Rgba::TRANSPARENT, |last| last.color)
}

/// Flat-coloured wedges an angular gradient is drawn with, on the canvas and in SVG (2° each): neither can paint a
/// conic gradient directly, and 180 steps look smooth at any size on screen.
pub const ANGULAR_WEDGES: usize = 180;

/// The colour of angular wedge `index` (0 to [`ANGULAR_WEDGES`]): the gradient at the wedge's middle.
pub fn angular_wedge_color(stops: &[GradientStop], index: usize) -> Rgba {
    gradient_color(stops, (index as f32 + 0.5) / ANGULAR_WEDGES as f32)
}

/// The direction, in degrees, of the `edge`-th wedge edge (0 to [`ANGULAR_WEDGES`]) of a gradient that starts at
/// `start_degrees`. Wedge `index` runs from edge `index` to edge `index + 1`.
pub fn angular_edge_degrees(start_degrees: f32, edge: usize) -> f32 {
    start_degrees + 360.0 * edge as f32 / ANGULAR_WEDGES as f32
}

fn mix(a: Rgba, b: Rgba, amount: f32) -> Rgba {
    let channel = |index: usize| {
        let from = f32::from(a.0[index]);
        let to = f32::from(b.0[index]);
        (from + (to - from) * amount.clamp(0.0, 1.0)).round() as u8
    };
    Rgba([channel(0), channel(1), channel(2), channel(3)])
}

/// Where a point of the box (local, centred) sits along a gradient, 0 to 1 unclamped. Linear: along the line
/// through the centre at `angle_degrees`, the box's extent along it mapped to 0..1. Radial: the distance from the
/// centre with the box's half size as 1. Angular: the turn clockwise from the start direction, 0 to 1 (the box's
/// shape doesn't stretch it).
pub fn gradient_position(kind: &FillKind, size: V2, local: V2) -> f32 {
    let half = size * 0.5;
    match kind {
        FillKind::Linear { angle_degrees, .. } => {
            let angle = angle_degrees.to_radians();
            let direction = v2(angle.cos(), angle.sin());
            let reach = (half.x * direction.x).abs() + (half.y * direction.y).abs();
            let along = local.x * direction.x + local.y * direction.y;
            0.5 + along / (2.0 * reach.max(1e-3))
        }
        FillKind::Radial { .. } => {
            let scaled = v2(local.x / half.x.max(1e-3), local.y / half.y.max(1e-3));
            scaled.length()
        }
        FillKind::Angular { angle_degrees, .. } => {
            let turn = local.y.atan2(local.x).to_degrees() - angle_degrees;
            (turn / 360.0).rem_euclid(1.0)
        }
        FillKind::Solid { .. } | FillKind::Image { .. } => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn rect_board() -> (Workspace, BoardId, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let kind = ItemKind::Rect { radius: 0.0 };
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let item = command::apply(&mut workspace, &Command::ItemCreate(create), &stamp()).unwrap().items[0];
        (workspace, board, item)
    }

    fn stops() -> Vec<GradientStop> {
        vec![
            GradientStop::new(0.0, Rgba::rgb(0, 0, 0)),
            GradientStop::new(1.0, Rgba::rgb(255, 255, 255)),
        ]
    }

    #[test]
    fn paint_update_sets_fills_effects_and_blend_and_clearing_them_leaves_no_paint() {
        let (mut workspace, board, item) = rect_board();
        let gradient =
            Fill { kind: FillKind::Linear { angle_degrees: 90.0, stops: stops() }, opacity: 1.0, is_visible: true };
        let shadow = Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true };
        let update = PaintUpdate {
            board,
            item,
            fills: Some(vec![gradient.clone()]),
            effects: Some(vec![shadow]),
            blend: Some(BlendMode::Multiply),
            stroke: Some(StrokeStyle { dashes: vec![4.0, 2.0], ..Default::default() }),
        };
        command::apply(&mut workspace, &Command::Paint(PaintCommand::Update(update)), &stamp()).unwrap();
        let paint = workspace.board(board).unwrap().doc.item(item).unwrap().paint.clone().unwrap();
        assert_eq!(paint.fills, vec![gradient]);
        assert_eq!(paint.blend, BlendMode::Multiply);
        assert_eq!(paint.stroke.dashes, vec![4.0, 2.0]);
        let clear = PaintUpdate {
            board,
            item,
            fills: Some(Vec::new()),
            effects: Some(Vec::new()),
            blend: Some(BlendMode::Normal),
            stroke: Some(StrokeStyle::default()),
        };
        command::apply(&mut workspace, &Command::Paint(PaintCommand::Update(clear)), &stamp()).unwrap();
        assert_eq!(workspace.board(board).unwrap().doc.item(item).unwrap().paint, None);
    }

    #[test]
    fn paint_update_refuses_bad_gradients_paths_and_fills_on_a_note() {
        let (mut workspace, board, item) = rect_board();
        let one_stop = vec![GradientStop::new(0.0, Rgba::rgb(0, 0, 0))];
        let bad = Fill { kind: FillKind::Radial { stops: one_stop }, opacity: 1.0, is_visible: true };
        let update = PaintUpdate { board, item, fills: Some(vec![bad]), ..Default::default() };
        assert!(command::apply(&mut workspace, &Command::Paint(PaintCommand::Update(update)), &stamp()).is_err());
        let path = FillKind::Image { asset: "../secret.png".into(), fit: ImageFit::Fill, scale: 1.0 };
        let fill = Fill { kind: path, opacity: 1.0, is_visible: true };
        let update = PaintUpdate { board, item, fills: Some(vec![fill]), ..Default::default() };
        assert!(command::apply(&mut workspace, &Command::Paint(PaintCommand::Update(update)), &stamp()).is_err());
        let note = ItemCreate {
            board,
            kind: ItemKind::Note { text: String::new() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let note = command::apply(&mut workspace, &Command::ItemCreate(note), &stamp()).unwrap().items[0];
        let fill = Fill::solid(Rgba::rgb(1, 2, 3));
        let update = PaintUpdate { board, item: note, fills: Some(vec![fill]), ..Default::default() };
        assert!(command::apply(&mut workspace, &Command::Paint(PaintCommand::Update(update)), &stamp()).is_err());
    }

    #[test]
    fn gradients_interpolate_between_stops_and_hold_the_ends() {
        assert_eq!(gradient_color(&stops(), 0.5), Rgba([128, 128, 128, 255]));
        assert_eq!(gradient_color(&stops(), -1.0), Rgba::rgb(0, 0, 0));
        assert_eq!(gradient_color(&stops(), 2.0), Rgba::rgb(255, 255, 255));
        let linear = FillKind::Linear { angle_degrees: 0.0, stops: stops() };
        assert!((gradient_position(&linear, v2(100.0, 50.0), v2(50.0, 0.0)) - 1.0).abs() < 1e-4);
        let radial = FillKind::Radial { stops: stops() };
        assert!((gradient_position(&radial, v2(100.0, 50.0), v2(0.0, 25.0)) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn an_angular_gradient_turns_clockwise_from_its_start_and_wedges_follow_the_stops() {
        let angular = FillKind::Angular { angle_degrees: -90.0, stops: stops() };
        let at = |local: V2| gradient_position(&angular, v2(100.0, 50.0), local);
        assert!(at(v2(0.0, -10.0)).abs() < 1e-4, "starts straight up");
        assert!((at(v2(10.0, 0.0)) - 0.25).abs() < 1e-4, "a quarter turn clockwise is to the right");
        assert!((at(v2(0.0, 10.0)) - 0.5).abs() < 1e-4);
        assert!((at(v2(-10.0, 0.0)) - 0.75).abs() < 1e-4);
        assert!(angular_wedge_color(&stops(), 0).0[0] < 4, "black at the start");
        assert!(angular_wedge_color(&stops(), ANGULAR_WEDGES - 1).0[0] > 251, "white at the end");
        assert!((angular_edge_degrees(-90.0, ANGULAR_WEDGES) - 270.0).abs() < 1e-3);
    }

    #[test]
    fn reordering_fills_is_one_paint_update_that_keeps_every_stop_and_its_variable() {
        let (mut workspace, board, item) = rect_board();
        let mut bound = stops();
        bound[0].variable = Some("brand".into());
        let kind = FillKind::Angular { angle_degrees: 0.0, stops: bound };
        let angular = Fill { kind, opacity: 1.0, is_visible: true };
        let solid = Fill::solid(Rgba::rgb(9, 9, 9));
        let set_fills = |workspace: &mut Workspace, fills: Vec<Fill>| {
            let update = PaintUpdate { board, item, fills: Some(fills), ..Default::default() };
            command::apply(workspace, &Command::Paint(PaintCommand::Update(update)), &stamp()).unwrap();
        };
        set_fills(&mut workspace, vec![angular.clone(), solid.clone()]);
        set_fills(&mut workspace, vec![solid.clone(), angular.clone()]);
        let paint = workspace.board(board).unwrap().doc.item(item).unwrap().paint.clone().unwrap();
        assert_eq!(paint.fills, vec![solid, angular]);
        assert_eq!(paint.variables().collect::<Vec<_>>(), ["brand"]);
    }
}
