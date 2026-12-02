//! What every node of the frame looks like at every frame of the file, read from the evaluator.
//!
//! The board is posed at each frame's instant by `motion::pose_cache::PosedBoard`, the same posing the viewer and
//! the video renders use (and equal to `motion::evaluate::frame_at`, a test says so), and each node's placement,
//! size, opacity, visibility, corner radius and fill are read off the posed copy. Nothing here knows about keys
//! or easing: whatever changes a frame's pose (curves, springs, nested animations) reaches the file.

use super::bake;
use super::tree::Tree;
use crate::kinds::frame;
use crate::math::{Aabb, V2};
use crate::model::{Document, Item, ItemKind, Rgba};
use crate::motion::composition::{Composition, Repeat};
use crate::motion::markers::TimeSpan;
use crate::motion::pose_cache::PosedBoard;

/// One node at one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    /// The centre, from the frame's top-left corner at rest (the file's origin).
    pub center: V2,
    pub rotation_degrees: f32,
    pub scale: f32,
    pub size: V2,
    pub opacity: f32,
    pub is_shown: bool,
    /// Corner radius of a rectangle or a frame.
    pub radius: f32,
    pub fill: Rgba,
}

impl Pose {
    fn of(item: &Item, origin: V2) -> Pose {
        let radius = match &item.kind {
            ItemKind::Rect { radius } => *radius,
            ItemKind::Frame(data) => data.radius,
            _ => 0.0,
        };
        Pose {
            center: item.transform.pos - origin,
            rotation_degrees: item.transform.rotation.to_degrees(),
            scale: item.transform.scale,
            size: item.transform.size,
            opacity: item.transform.opacity.clamp(0.0, 1.0),
            is_shown: !item.is_hidden,
            radius,
            fill: item.style.fill,
        }
    }

    /// The opacity it multiplies into what is drawn inside it: 0 while hidden.
    pub fn alpha(&self) -> f32 {
        if self.is_shown { self.opacity } else { 0.0 }
    }

    /// The node's placement as a map from its local space (centred on 0, 0) to the file's space.
    pub fn placement(&self) -> super::geometry::Affine {
        let scale = f64::from(self.scale);
        let center = [f64::from(self.center.x), f64::from(self.center.y)];
        super::geometry::Affine::placement(center, f64::from(self.rotation_degrees), [scale, scale], [0.0, 0.0])
    }
}

/// Every node at every frame: `frames[frame][node]`.
#[derive(Clone, Debug)]
pub(super) struct Poses {
    pub frames: Vec<Vec<Pose>>,
}

/// The composition instants the file's frames show, for the stretch `span` of the composition: one per frame from
/// its start to its end (the end included, so the player's last segment has a target), there and back again for a
/// ping-pong. The whole composition is the span 0 to its duration.
pub(super) fn frame_times(composition: &Composition, span: TimeSpan) -> Vec<f32> {
    let frame_ms = composition.frame_ms();
    let one_way = ((span.length_ms() / frame_ms).round() as u32).max(1);
    let count = if composition.repeat == Repeat::PingPong { one_way * 2 } else { one_way };
    (0..=count)
        .map(|frame| {
            let elapsed_ms = frame as f32 * frame_ms;
            match composition.repeat {
                Repeat::PingPong => span.time_at(Repeat::PingPong, elapsed_ms),
                Repeat::Once | Repeat::Loop => (span.start_ms + elapsed_ms).min(span.end_ms),
            }
        })
        .collect()
}

/// Poses every node of `tree` at each of `times`, relative to `area`'s top-left corner.
pub(super) fn sample(doc: &Document, composition: &Composition, tree: &Tree<'_>, times: &[f32], area: Aabb) -> Poses {
    let mut posed = PosedBoard::default();
    let mut frames: Vec<Vec<Pose>> = Vec::with_capacity(times.len());
    for &time_ms in times {
        posed.pose_at(doc, 0, composition, time_ms);
        let mut poses: Vec<Pose> = tree
            .nodes
            .iter()
            .map(|node| {
                let item = posed.doc.items.get(node.index).filter(|item| item.id == node.item.id).unwrap_or(node.item);
                Pose::of(item, area.min)
            })
            .collect();
        if let Some(before) = frames.last() {
            for (pose, previous) in poses.iter_mut().zip(before) {
                pose.rotation_degrees = unwrapped(pose.rotation_degrees, previous.rotation_degrees);
            }
        }
        frames.push(poses);
    }
    Poses { frames }
}

/// `degrees` plus the whole turns that bring it within half a turn of `previous`: a heading that crosses ±180°
/// (a node oriented along its path) keeps turning the short way, instead of the player spinning it back between two
/// frames.
fn unwrapped(degrees: f32, previous: f32) -> f32 {
    let turns = ((previous - degrees) / 360.0).round();
    degrees + turns * 360.0
}

impl Poses {
    /// The product of the opacities from `node` out to `stop` (not included), at `frame`, and whether all of
    /// them are shown.
    pub fn chain(&self, tree: &Tree<'_>, frame: usize, node: usize, stop: Option<usize>) -> (f32, bool) {
        let poses = &self.frames[frame];
        let mut alpha = 1.0;
        let mut is_shown = true;
        let mut current = Some(node);
        let mut steps = 0;
        while let Some(index) = current {
            if Some(index) == stop || steps > frame::MAX_DEPTH {
                break;
            }
            alpha *= poses[index].alpha();
            is_shown &= poses[index].is_shown;
            current = tree.nodes[index].parent;
            steps += 1;
        }
        (alpha, is_shown)
    }

    /// The opacity (percent) of what is drawn from `node` out to `stop`, at every frame, with a jump wherever it
    /// appears or disappears.
    pub fn opacity_samples(&self, tree: &Tree<'_>, node: usize, stop: Option<usize>) -> bake::Samples {
        let mut samples = bake::Samples::default();
        let chains: Vec<(f32, bool)> =
            (0..self.frames.len()).map(|frame| self.chain(tree, frame, node, stop)).collect();
        for (frame, (alpha, is_shown)) in chains.iter().enumerate() {
            let jumps = chains.get(frame + 1).is_some_and(|(_, next_shown)| next_shown != is_shown);
            samples.push(vec![bake::round(alpha * 100.0)], jumps);
        }
        samples
    }

    /// One value of `node` per frame, read by `read`.
    pub fn samples(&self, node: usize, read: impl Fn(&Pose) -> Vec<f64>) -> bake::Samples {
        let mut samples = bake::Samples::default();
        for poses in &self.frames {
            samples.push(read(&poses[node]), false);
        }
        samples
    }

    /// Whether `node`'s own opacity is ever below 1 or it is ever hidden: it then fades what is inside it as one.
    pub fn fades(&self, node: usize) -> bool {
        self.frames.iter().any(|poses| poses[node].alpha() < 1.0)
    }
}
