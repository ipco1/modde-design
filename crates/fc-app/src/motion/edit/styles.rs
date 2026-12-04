//! The quick animation menu's styles (MO2.4, MO15) and the stagger dialog (MO8.5.2) as `animation_style_apply` and
//! `layers_stagger` operations. A style goes in, out or both, from the playhead or at the layer's in and out points;
//! "both" is two operations in one `motion_apply`, so it is one undo step.

use super::{active, node, run, selected_nodes};
use crate::app::FrankApp;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{AnimationStyleApply, LayerPoint, LayersSequence, LayersStagger, StaggerOrder, StyleList};
use fc_core::motion::easing::{Easing, EasingPreset};
use fc_core::motion::styles::{self, AnimationStyle, Side};

/// How long a quick style takes unless the options say otherwise (milliseconds).
pub const DEFAULT_DURATION_MS: f32 = styles::DEFAULT_DURATION_MS;
/// What a stagger puts between layers unless the dialog says otherwise (milliseconds).
pub const DEFAULT_STAGGER_MS: f32 = 100.0;
/// The longest a style the options window makes may take.
pub const MAX_DURATION_MS: f32 = 10_000.0;

/// The styles of the quick animation menu (spec MO15.1); each is an entrance and its exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleKind {
    Fade,
    Slide,
    Scale,
    Rotate,
    Bounce,
    Blur,
}

impl StyleKind {
    pub const ALL: [StyleKind; 6] =
        [StyleKind::Fade, StyleKind::Slide, StyleKind::Scale, StyleKind::Rotate, StyleKind::Bounce, StyleKind::Blur];

    pub fn label(self) -> &'static str {
        match self {
            StyleKind::Fade => "Fade",
            StyleKind::Slide => "Slide",
            StyleKind::Scale => "Scale",
            StyleKind::Rotate => "Rotate",
            StyleKind::Bounce => "Bounce",
            StyleKind::Blur => "Blur",
        }
    }

    /// The core style of this kind going in or out.
    fn style(self, is_exit: bool) -> AnimationStyle {
        let (entrance, exit) = match self {
            StyleKind::Fade => (AnimationStyle::FadeIn, AnimationStyle::FadeOut),
            StyleKind::Slide => (AnimationStyle::SlideIn, AnimationStyle::SlideOut),
            StyleKind::Scale => (AnimationStyle::ScaleIn, AnimationStyle::ScaleOut),
            StyleKind::Rotate => (AnimationStyle::RotateIn, AnimationStyle::RotateOut),
            StyleKind::Bounce => (AnimationStyle::BounceIn, AnimationStyle::BounceOut),
            StyleKind::Blur => (AnimationStyle::BlurIn, AnimationStyle::BlurOut),
        };
        if is_exit { exit } else { entrance }
    }
}

/// Whether the style brings layers in, takes them out, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    In,
    Out,
    Both,
}

/// Where the style is placed in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// An entrance starts at the playhead and an exit ends there.
    Playhead,
    /// An entrance starts at each layer's in point and an exit ends at its out point.
    LayerEnds,
}

/// Everything the quick animation menu and its options window choose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuickStyle {
    pub kind: StyleKind,
    pub direction: Direction,
    pub place: Place,
    /// The side a slide comes from or leaves to.
    pub side: Side,
    pub duration_ms: f32,
    /// `None`: the style's own easing.
    pub easing: Option<EasingPreset>,
    /// Fade along with a slide, scale, rotate, bounce or blur.
    pub with_fade: bool,
    /// Start after the layer's existing keys, so a second style follows the first (MO15.2.1).
    pub chain: bool,
    /// Degrees a rotate turns; positive arrives clockwise.
    pub angle: f32,
    /// Pixels of blur a blur style starts from or ends at.
    pub blur: f32,
}

impl Default for QuickStyle {
    fn default() -> Self {
        QuickStyle {
            kind: StyleKind::Fade,
            direction: Direction::In,
            place: Place::Playhead,
            side: Side::default(),
            duration_ms: DEFAULT_DURATION_MS,
            easing: None,
            with_fade: true,
            chain: false,
            angle: styles::DEFAULT_ANGLE,
            blur: styles::DEFAULT_BLUR,
        }
    }
}

impl QuickStyle {
    /// The place the style really takes: "both" has to sit at the layer's ends, since one playhead can't start the
    /// entrance and end the exit.
    pub fn effective_place(&self) -> Place {
        if self.direction == Direction::Both { Place::LayerEnds } else { self.place }
    }

    /// The styles that play together for one direction: the kind, and a fade along with it.
    fn styles(&self, is_exit: bool) -> Vec<AnimationStyle> {
        let main = self.kind.style(is_exit);
        if self.with_fade && self.kind != StyleKind::Fade {
            vec![StyleKind::Fade.style(is_exit), main]
        } else {
            vec![main]
        }
    }

    /// The `animation_style_apply` of one direction on `nodes`.
    fn operation(&self, nodes: &[fc_core::Id], is_exit: bool, playhead_ms: f32) -> MotionOp {
        let place = self.effective_place();
        let start_ms = match (place, is_exit) {
            (Place::Playhead, true) => Some((playhead_ms - self.duration_ms).max(0.0)),
            (Place::Playhead, false) => Some(playhead_ms),
            (Place::LayerEnds, _) => None,
        };
        let anchor = match (place, is_exit) {
            (Place::Playhead, _) => None,
            (Place::LayerEnds, true) => Some(LayerPoint::OutPoint),
            (Place::LayerEnds, false) => Some(LayerPoint::InPoint),
        };
        MotionOp::AnimationStyleApply(AnimationStyleApply {
            nodes: nodes.iter().copied().map(node).collect(),
            style: StyleList::Many(self.styles(is_exit)),
            side: Some(self.side),
            angle: Some(self.angle),
            blur: Some(self.blur),
            start_ms,
            anchor,
            chain: self.chain,
            duration_ms: Some(self.duration_ms.into()),
            easing: self.easing.map(|preset| Easing::Preset(preset).into()),
            ..Default::default()
        })
    }
}

/// Applies `style` to the selected layers in one undo step. `false` when nothing was selected or the core refused.
pub fn apply(app: &mut FrankApp, style: &QuickStyle) -> bool {
    let nodes = selected_nodes(app);
    if nodes.is_empty() {
        app.status = "Select layers in the viewer or the timeline to animate them".into();
        return false;
    }
    let playhead_ms = app.motion_ui.playhead_ms;
    let directions: &[bool] = match style.direction {
        Direction::In => &[false],
        Direction::Out => &[true],
        Direction::Both => &[false, true],
    };
    let mut ops: Vec<MotionOp> = directions.iter().map(|is_exit| style.operation(&nodes, *is_exit, playhead_ms)).collect();
    // Every operation names the composition the first one does.
    for op in &mut ops {
        if let MotionOp::AnimationStyleApply(apply) = op {
            apply.composition = active(app);
        }
    }
    run(app, ops)
}

/// What the stagger dialog chooses (MO8.5.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaggerDraft {
    pub interval_ms: f32,
    pub order: StaggerOrder,
    /// `None`: evenly spread.
    pub easing: Option<EasingPreset>,
}

impl Default for StaggerDraft {
    fn default() -> Self {
        StaggerDraft { interval_ms: DEFAULT_STAGGER_MS, order: StaggerOrder::Selection, easing: None }
    }
}

/// Chains the selected layers one after the other, each starting where the one before ends (`layers_sequence`).
pub fn sequence_selected(app: &mut FrankApp) -> bool {
    let nodes = selected_nodes(app);
    if nodes.len() < 2 {
        app.status = "Select two layers or more to chain them".into();
        return false;
    }
    let sequence = LayersSequence {
        composition: active(app),
        nodes: nodes.into_iter().map(node).collect(),
        overlap_ms: None,
        start_ms: None,
    };
    run(app, vec![MotionOp::LayersSequence(sequence)])
}

/// Staggers the selected layers as the dialog says (`layers_stagger`).
pub fn stagger_with(app: &mut FrankApp, draft: &StaggerDraft) -> bool {
    let nodes = selected_nodes(app);
    if nodes.len() < 2 {
        app.status = "Select two layers or more to stagger them".into();
        return false;
    }
    let stagger = LayersStagger {
        composition: active(app),
        nodes: nodes.into_iter().map(node).collect(),
        interval_ms: draft.interval_ms,
        start_ms: None,
        order: Some(draft.order),
        easing: draft.easing.map(Easing::Preset),
    };
    run(app, vec![MotionOp::LayersStagger(stagger)])
}
