//! The Design values a layer's keys are added to, and the numbers the timeline shows for them.
//!
//! A key holds a value relative to the design (`x` 0 = where Design put the layer, `opacity` 1 = as designed). A
//! person reads and types the absolute number: the position in the frame, the angle, the opacity in per cent. This
//! maps one to the other, so a value dragged on a layer without keys (a Design edit that leaves the key at 0) shows
//! its new number.

use crate::app::FrankApp;
use fc_core::motion::composition::{Composition, Property};
use fc_core::{Id, ItemKind, V2};

/// Per cent in a shown scale or opacity: the key holds 1 for 100 %.
const PERCENT: f32 = 100.0;

/// What a layer's keys are relative to, read from its Design item.
#[derive(Clone, Copy, Debug)]
pub struct DesignBase {
    /// The layer's top-left corner relative to the composition's frame.
    left: f32,
    top: f32,
    rotation_degrees: f32,
    opacity: f32,
    radius: f32,
    width: f32,
    height: f32,
    /// The weight of the layer's first painted stroke (0 with none), what `stroke_width` keys add to.
    stroke_width: f32,
    /// The layer's still anchor, pixels from its centre.
    anchor: V2,
}

impl DesignBase {
    /// The base of `node`; a layer that is gone reads as a plain 0 × 0 layer at the frame's corner.
    pub fn of(app: &FrankApp, composition: &Composition, node: Id) -> Self {
        let mut base = DesignBase {
            left: 0.0,
            top: 0.0,
            rotation_degrees: 0.0,
            opacity: 1.0,
            radius: 0.0,
            width: 0.0,
            height: 0.0,
            stroke_width: 0.0,
            anchor: V2::ZERO,
        };
        let Some(item) = app.doc.item(node) else { return base };
        let frame_corner = app.doc.item(composition.frame).map(|frame| frame.transform.aabb().min).unwrap_or_default();
        let corner = item.transform.aabb().min;
        base.left = corner.x - frame_corner.x;
        base.top = corner.y - frame_corner.y;
        base.rotation_degrees = item.transform.rotation.to_degrees();
        base.opacity = item.transform.opacity;
        base.width = item.transform.size.x;
        base.height = item.transform.size.y;
        base.stroke_width = fc_core::paint::strokes(item).next().map_or(0.0, |stroke| stroke.width);
        base.radius = match &item.kind {
            ItemKind::Rect { radius } => *radius,
            ItemKind::Frame(frame) => frame.radius,
            _ => 0.0,
        };
        if let Some(layer) = composition.layer(node) {
            base.anchor = fc_core::v2(layer.anchor_x, layer.anchor_y);
        }
        base
    }

    /// The number a person reads for a key's `value`.
    pub fn shown(&self, property: Property, value: f32) -> f32 {
        match property {
            Property::X => self.left + value,
            Property::Y => self.top + value,
            Property::Rotation => self.rotation_degrees + value,
            Property::Opacity => self.opacity * value * PERCENT,
            Property::Width => self.width + value,
            Property::Height => self.height + value,
            Property::Radius => self.radius + value,
            Property::AnchorX => self.width * 0.5 + self.anchor.x + value,
            Property::AnchorY => self.height * 0.5 + self.anchor.y + value,
            Property::Scale | Property::ScaleX | Property::ScaleY | Property::StrokeOpacity => value * PERCENT,
            Property::StrokeWidth => self.stroke_width + value,
            Property::Fill
            | Property::StrokeColor
            | Property::Blur
            | Property::TrimStart
            | Property::TrimEnd
            | Property::TrimOffset
            | Property::GradientAngle
            | Property::ImageScale
            | Property::Visibility => value,
        }
    }

    /// The key value for a number a person typed or dragged to: the inverse of [`DesignBase::shown`].
    pub fn stored(&self, property: Property, shown: f32) -> f32 {
        match property {
            Property::X => shown - self.left,
            Property::Y => shown - self.top,
            Property::Rotation => shown - self.rotation_degrees,
            // A layer designed fully transparent has no factor to scale: the key shows it as designed.
            Property::Opacity if self.opacity > 0.0 => shown / PERCENT / self.opacity,
            Property::Opacity => 1.0,
            Property::Width => shown - self.width,
            Property::Height => shown - self.height,
            Property::Radius => shown - self.radius,
            Property::AnchorX => shown - self.width * 0.5 - self.anchor.x,
            Property::AnchorY => shown - self.height * 0.5 - self.anchor.y,
            Property::Scale | Property::ScaleX | Property::ScaleY | Property::StrokeOpacity => shown / PERCENT,
            Property::StrokeWidth => shown - self.stroke_width,
            Property::Fill
            | Property::StrokeColor
            | Property::Blur
            | Property::TrimStart
            | Property::TrimEnd
            | Property::TrimOffset
            | Property::GradientAngle
            | Property::ImageScale
            | Property::Visibility => shown,
        }
    }

    /// Whether the shown number is an absolute one (a position, an angle) and not an amount added to the design.
    pub fn is_absolute(property: Property) -> bool {
        matches!(
            property,
            Property::X
                | Property::Y
                | Property::Rotation
                | Property::Width
                | Property::Height
                | Property::Radius
                | Property::AnchorX
                | Property::AnchorY
                | Property::StrokeWidth
        )
    }
}
