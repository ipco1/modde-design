//! The part of the Lottie JSON format the exporter writes, as serde types (the Lottie Animation Community's
//! schema, <https://lottie.github.io/lottie-spec/>, with the `hasMask` flag lottie-web reads). Key names are the
//! format's own one- and two-letter names; each field's doc says what it is.
//!
//! Every animated value is written by [`super::bake`], one key per frame where the value changes, so only linear
//! segments and holds are needed here.

use serde::Serialize;

/// The format version written in `v`. Players of the 5.x line (lottie-web and the players that follow the
/// community schema) read every key used here.
pub const VERSION: &str = "5.7.0";

/// The whole file.
#[derive(Clone, Debug, Serialize)]
pub struct Animation {
    /// Format version.
    pub v: &'static str,
    /// Frames per second.
    pub fr: f32,
    /// First frame.
    pub ip: f32,
    /// Frame after the last one.
    pub op: f32,
    /// Width and height.
    pub w: u32,
    pub h: u32,
    /// Name.
    pub nm: String,
    /// 3D layers: never.
    pub ddd: u8,
    pub assets: Vec<Asset>,
    /// Top layer first.
    pub layers: Vec<Layer>,
    /// Named instants and spans (the composition's markers).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    pub meta: Meta,
}

/// A marker: lottie-web's `playSegments` and `goToAndPlay` take its name.
#[derive(Clone, Debug, Serialize)]
pub struct Marker {
    /// Frame.
    pub tm: f32,
    /// Name.
    pub cm: String,
    /// Duration in frames.
    pub dr: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Meta {
    /// The program that wrote the file.
    pub g: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Asset {
    Image(ImageAsset),
    Precomposition(PrecompositionAsset),
}

/// A picture embedded in the file.
#[derive(Clone, Debug, Serialize)]
pub struct ImageAsset {
    pub id: String,
    /// The size it is drawn at, in layer units.
    pub w: u32,
    pub h: u32,
    /// Folder of an external file: empty, the picture is embedded.
    pub u: &'static str,
    /// A `data:image/png;base64,…` URI.
    pub p: String,
    /// Embedded: 1.
    pub e: u8,
}

/// Layers drawn together, so a precomposition layer fades them as one (a frame's opacity fades its content as one
/// picture, as SVG and Design do).
#[derive(Clone, Debug, Serialize)]
pub struct PrecompositionAsset {
    pub id: String,
    pub nm: String,
    pub layers: Vec<Layer>,
}

/// Layer types (`ty`).
pub const PRECOMPOSITION_LAYER: u8 = 0;
pub const SOLID_LAYER: u8 = 1;
pub const IMAGE_LAYER: u8 = 2;
pub const SHAPE_LAYER: u8 = 4;

/// One layer. The fields after `ks` belong to some layer types only and are left out of the others.
#[derive(Clone, Debug, Serialize)]
pub struct Layer {
    pub ty: u8,
    /// Index, unique in its layer list.
    pub ind: u32,
    pub nm: String,
    /// Frames it shows from and to.
    pub ip: f32,
    pub op: f32,
    /// Start time and time stretch.
    pub st: f32,
    pub sr: f32,
    pub ddd: u8,
    /// Auto-orient: off.
    pub ao: u8,
    /// Blend mode, in Design's order (`paint::BlendMode::ALL`).
    pub bm: u8,
    pub ks: Transform,
    #[serde(rename = "hasMask", skip_serializing_if = "std::ops::Not::not")]
    pub has_mask: bool,
    #[serde(rename = "masksProperties", skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<Mask>,
    /// The image or precomposition asset.
    #[serde(rename = "refId", skip_serializing_if = "Option::is_none")]
    pub ref_id: Option<String>,
    /// A precomposition's size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<u32>,
    /// A solid's colour (`#rrggbb`) and size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sw: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sh: Option<u32>,
    /// A shape layer's content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shapes: Option<Vec<ShapeItem>>,
    /// Track matte type: the layer right above it in the list mattes it (1 alpha, 2 alpha inverted, 3 luma, 4 luma
    /// inverted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tt: Option<u8>,
    /// 1 on a layer that is only a matte for the layer under it (not drawn itself).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub td: Option<u8>,
}

/// A layer's transform: anchor, position, scale (percent), rotation (degrees clockwise) and opacity (percent).
#[derive(Clone, Debug, Serialize)]
pub struct Transform {
    pub a: Property,
    pub p: Property,
    pub s: Property,
    pub r: Property,
    pub o: Property,
}

/// A clip on a layer, in the layer's own space.
#[derive(Clone, Debug, Serialize)]
pub struct Mask {
    pub nm: String,
    /// `a` adds the area, `i` keeps what is inside every mask so far.
    pub mode: &'static str,
    pub inv: bool,
    pub pt: Property,
    pub o: Property,
    /// Expansion (grows or shrinks the outline): always 0. lottie-web reads it on every mask and fails to build
    /// the layer without it.
    pub x: Property,
}

/// One entry of a shape layer's content (`ty` names it).
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "ty")]
pub enum ShapeItem {
    /// A group: shapes, then their stroke and fills (the first drawn on top), then the group's transform.
    #[serde(rename = "gr")]
    Group { nm: String, it: Vec<ShapeItem> },
    /// A rectangle centred on `p`, `s` wide and high, with corner radius `r`.
    #[serde(rename = "rc")]
    Rectangle { nm: String, p: Property, s: Property, r: Property },
    #[serde(rename = "el")]
    Ellipse { nm: String, p: Property, s: Property },
    /// A bezier path.
    #[serde(rename = "sh")]
    Path { nm: String, ks: Property },
    /// Colour (RGB, 0–1), opacity (percent), fill rule (1: non-zero).
    #[serde(rename = "fl")]
    Fill { nm: String, c: Property, o: Property, r: u8 },
    /// Colour, opacity, width; caps 1 butt, 2 round, 3 square; joins 1 miter, 2 round, 3 bevel; miter limit; dashes.
    #[serde(rename = "st")]
    Stroke {
        nm: String,
        c: Property,
        o: Property,
        w: Property,
        lc: u8,
        lj: u8,
        ml: f32,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        d: Vec<Dash>,
    },
    /// A group's own transform (always the group's last item).
    #[serde(rename = "tr")]
    GroupTransform { nm: String, a: Property, p: Property, s: Property, r: Property, o: Property },
}

/// One length of a dash pattern: `n` is `d` (dash) or `g` (gap).
#[derive(Clone, Debug, Serialize)]
pub struct Dash {
    pub n: &'static str,
    pub nm: &'static str,
    pub v: Property,
}

/// A value, still (`a: 0`) or animated (`a: 1`, keyframes).
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Property {
    Still { a: u8, k: Value },
    Animated { a: u8, k: Vec<Keyframe> },
}

impl Property {
    pub fn still(value: Value) -> Self {
        Property::Still { a: 0, k: value }
    }

    pub fn number(number: f64) -> Self {
        Property::still(Value::Number(number))
    }

    pub fn vector(numbers: Vec<f64>) -> Self {
        Property::still(Value::Numbers(numbers))
    }
}

/// What a property holds.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Value {
    Number(f64),
    Numbers(Vec<f64>),
    Path(Bezier),
    /// A keyframe's path, which players read as a list of one.
    Paths(Vec<Bezier>),
}

/// A value at a frame. Keyframe values are lists (`s: [12]`, `s: [x, y]`, `s: [path]`), as players read them.
#[derive(Clone, Debug, Serialize)]
pub struct Keyframe {
    pub t: f32,
    pub s: Value,
    /// How the value leaves this key and reaches the next (a cubic bezier; `None` on the last key).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub o: Option<Handle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i: Option<Handle>,
    /// 1: the value holds until the next key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<u8>,
}

/// One control point of a key's timing curve.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Handle {
    pub x: f64,
    pub y: f64,
}

/// The straight timing line from one key to the next.
pub const LEAVE_LINEAR: Handle = Handle { x: 0.0, y: 0.0 };
pub const ARRIVE_LINEAR: Handle = Handle { x: 1.0, y: 1.0 };

/// A bezier path: vertices, and each vertex's in and out tangents relative to it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bezier {
    pub c: bool,
    pub v: Vec<[f64; 2]>,
    pub i: Vec<[f64; 2]>,
    pub o: Vec<[f64; 2]>,
}
