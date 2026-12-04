//! A small SVG writer for the board picture: boxes, lines, text and pictures in the units of one card's local space,
//! with every number and every piece of outside text written the one safe way.

use crate::math::V2;
use crate::model::Rgba;
use std::fmt::Write;

/// A box in a card's local space: the card's top-left corner is (0, 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area { x, y, w, h }
    }

    /// The box with `by` taken off every side. Never negative in size.
    pub fn inset(self, by: f32) -> Area {
        Area {
            x: self.x + by,
            y: self.y + by,
            w: (self.w - by * 2.0).max(0.0),
            h: (self.h - by * 2.0).max(0.0),
        }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center(self) -> V2 {
        V2 {
            x: self.x + self.w * 0.5,
            y: self.y + self.h * 0.5,
        }
    }
}

/// How a shape is painted: a fill, a stroke, a dash.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Look {
    pub fill: Option<Rgba>,
    pub stroke: Option<Rgba>,
    pub stroke_width: f32,
    /// Dash and gap, in the stroke's width units; a solid line when `None`.
    pub dash: Option<f32>,
}

impl Look {
    pub fn fill(color: Rgba) -> Look {
        Look {
            fill: Some(color),
            ..Look::default()
        }
    }

    pub fn outline(color: Rgba, width: f32) -> Look {
        Look {
            stroke: Some(color),
            stroke_width: width,
            ..Look::default()
        }
    }

    pub fn stroked(self, color: Rgba, width: f32) -> Look {
        Look {
            stroke: Some(color),
            stroke_width: width,
            ..self
        }
    }

    pub fn dashed(self, dash: f32) -> Look {
        Look {
            dash: Some(dash),
            ..self
        }
    }
}

/// Where a line of text sits against its x.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Anchor {
    #[default]
    Start,
    Middle,
    End,
}

/// The face and colour of one line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Font<'a> {
    pub size: f32,
    pub weight: u16,
    pub color: Rgba,
    pub family: Option<&'a str>,
    pub anchor: Anchor,
    pub is_struck: bool,
    pub is_italic: bool,
}

impl<'a> Font<'a> {
    pub fn new(size: f32, weight: u16, color: Rgba) -> Font<'a> {
        Font {
            size,
            weight,
            color,
            family: None,
            anchor: Anchor::Start,
            is_struck: false,
            is_italic: false,
        }
    }

    pub fn family(self, family: Option<&'a str>) -> Font<'a> {
        Font { family, ..self }
    }

    pub fn anchored(self, anchor: Anchor) -> Font<'a> {
        Font { anchor, ..self }
    }

    pub fn struck(self, is_struck: bool) -> Font<'a> {
        Font { is_struck, ..self }
    }
}

/// The family text falls back to when a card names none.
const DEFAULT_FAMILY: &str = "Inter";

/// The markup written so far.
#[derive(Default)]
pub(super) struct Svg {
    out: String,
    ids: u32,
}

impl Svg {
    pub fn new() -> Svg {
        Svg::default()
    }

    pub fn finish(self) -> String {
        self.out
    }

    /// Markup the caller wrote with this module's helpers (numbers through [`number`], text through [`escape`]).
    pub fn raw(&mut self, markup: &str) {
        self.out.push_str(markup);
    }

    /// Opens `<g>` with these attributes; close it with [`Svg::close`].
    pub fn open(&mut self, attributes: &str) {
        let _ = write!(self.out, "<g {attributes}>");
    }

    pub fn close(&mut self) {
        self.out.push_str("</g>");
    }

    /// A name no other element of this picture has, for a clip path.
    fn next_id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    pub fn rect(&mut self, area: Area, radius: f32, look: Look) {
        let _ = write!(
            self.out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"{}/>"#,
            number(area.x),
            number(area.y),
            number(area.w.max(0.0)),
            number(area.h.max(0.0)),
            number(radius.min(area.w * 0.5).min(area.h * 0.5).max(0.0)),
            paint(look),
        );
    }

    pub fn ellipse(&mut self, area: Area, look: Look) {
        let center = area.center();
        let _ = write!(
            self.out,
            r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}"{}/>"#,
            number(center.x),
            number(center.y),
            number(area.w * 0.5),
            number(area.h * 0.5),
            paint(look),
        );
    }

    pub fn line(&mut self, from: V2, to: V2, color: Rgba, width: f32, dash: Option<f32>) {
        let look = Look {
            stroke: Some(color),
            stroke_width: width,
            dash,
            fill: None,
        };
        let _ = write!(
            self.out,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}"{}/>"#,
            number(from.x),
            number(from.y),
            number(to.x),
            number(to.y),
            paint(look),
        );
    }

    /// A polyline, or a polygon when `is_closed`.
    pub fn polyline(&mut self, points: &[V2], is_closed: bool, look: Look) {
        if points.len() < 2 {
            return;
        }
        let list: Vec<String> = points
            .iter()
            .map(|point| format!("{},{}", number(point.x), number(point.y)))
            .collect();
        let tag = if is_closed { "polygon" } else { "polyline" };
        let _ = write!(self.out, r#"<{tag} points="{}"{}/>"#, list.join(" "), paint(look));
    }

    /// A path from `data`, which the caller built with [`number`].
    pub fn path(&mut self, data: &str, look: Look) {
        let _ = write!(self.out, r#"<path d="{data}"{}/>"#, paint(look));
    }

    /// One line of text whose baseline is at `y`.
    pub fn text(&mut self, x: f32, y: f32, content: &str, font: &Font<'_>) {
        if content.trim().is_empty() {
            return;
        }
        let anchor = match font.anchor {
            Anchor::Start => "",
            Anchor::Middle => r#" text-anchor="middle""#,
            Anchor::End => r#" text-anchor="end""#,
        };
        let italic = if font.is_italic { r#" font-style="italic""# } else { "" };
        let strike = if font.is_struck {
            r#" text-decoration="line-through""#
        } else {
            ""
        };
        let _ = write!(
            self.out,
            r#"<text x="{}" y="{}" font-family="{}" font-size="{}" font-weight="{}" fill="{}"{}{anchor}{italic}{strike}>{}</text>"#,
            number(x),
            number(y),
            escape(font.family.unwrap_or(DEFAULT_FAMILY)),
            number(font.size),
            font.weight,
            hex(font.color),
            opacity_attribute("fill-opacity", font.color),
            escape(content),
        );
    }

    /// A picture (a `data:` URI) covering `area`, cut to the box with rounded corners.
    pub fn picture(&mut self, area: Area, radius: f32, uri: &str) {
        let clip = self.next_id("c");
        let _ = write!(
            self.out,
            r#"<clipPath id="{clip}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/></clipPath>"#,
            x = number(area.x),
            y = number(area.y),
            w = number(area.w),
            h = number(area.h),
            r = number(radius.min(area.w * 0.5).min(area.h * 0.5).max(0.0)),
        );
        let _ = write!(
            self.out,
            r#"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="xMidYMid slice" clip-path="url(#{clip})" href="{}"/>"#,
            number(area.x),
            number(area.y),
            number(area.w),
            number(area.h),
            escape(uri),
        );
    }

    /// A picture showing only `crop` (shares of its width and height) of the file, so the part fills `area`.
    pub fn cropped_picture(&mut self, area: Area, radius: f32, uri: &str, crop: (f32, f32, f32, f32)) {
        let (x, y, width, height) = crop;
        let clip = self.next_id("c");
        let whole = Area {
            x: area.x - x / width * area.w,
            y: area.y - y / height * area.h,
            w: area.w / width,
            h: area.h / height,
        };
        let _ = write!(
            self.out,
            r#"<clipPath id="{clip}"><rect x="{}" y="{}" width="{}" height="{}" rx="{}"/></clipPath>"#,
            number(area.x),
            number(area.y),
            number(area.w),
            number(area.h),
            number(radius.min(area.w * 0.5).min(area.h * 0.5).max(0.0)),
        );
        let _ = write!(
            self.out,
            r#"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" clip-path="url(#{clip})" href="{}"/>"#,
            number(whole.x),
            number(whole.y),
            number(whole.w),
            number(whole.h),
            escape(uri),
        );
    }
}

/// The paint attributes of a [`Look`]. A shape without a fill says so: SVG paints it black otherwise.
fn paint(look: Look) -> String {
    let mut attributes = String::new();
    match look.fill {
        Some(fill) => {
            let _ = write!(
                attributes,
                r#" fill="{}"{}"#,
                hex(fill),
                opacity_attribute("fill-opacity", fill)
            );
        }
        None => attributes.push_str(r#" fill="none""#),
    }
    if let Some(stroke) = look.stroke {
        let _ = write!(
            attributes,
            r#" stroke="{}" stroke-width="{}"{}"#,
            hex(stroke),
            number(look.stroke_width),
            opacity_attribute("stroke-opacity", stroke)
        );
        attributes.push_str(r#" stroke-linecap="round" stroke-linejoin="round""#);
        if let Some(dash) = look.dash {
            let unit = look.stroke_width.max(1.0);
            let _ = write!(
                attributes,
                r#" stroke-dasharray="{} {}""#,
                number(dash * unit),
                number(dash * unit)
            );
        }
    }
    attributes
}

/// `fill-opacity="0.5"` for a colour that isn't opaque, else nothing.
fn opacity_attribute(name: &str, color: Rgba) -> String {
    if color.0[3] == u8::MAX {
        return String::new();
    }
    format!(r#" {name}="{}""#, number(f32::from(color.0[3]) / 255.0))
}

/// `#RRGGBB`; the alpha goes in a separate opacity attribute.
pub(super) fn hex(color: Rgba) -> String {
    let [red, green, blue, _] = color.0;
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// A number with two decimals at most and no negative zero. Not finite numbers are 0, so a bad position in a file
/// can't break the markup.
pub(super) fn number(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 || !rounded.is_finite() {
        return "0".into();
    }
    let text = format!("{rounded:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Text safe inside an element or a double-quoted attribute. Control characters and the two code points XML 1.0
/// forbids (U+FFFE, U+FFFF) are dropped, so one odd character in a note can't make the whole picture unreadable.
pub(super) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\u{FFFE}' | '\u{FFFF}' => {}
            other if other.is_control() => {}
            other => escaped.push(other),
        }
    }
    escaped
}
