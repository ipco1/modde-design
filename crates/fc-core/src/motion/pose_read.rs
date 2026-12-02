//! `composition_pose_read`: where nodes are at instants of a composition, as the viewer draws them and the
//! properties panel would read at the playhead (Motion: the posed layers in the viewer). Centres are measured from
//! the composition frame's top-left corner, so they compare with a render's pixels; rotation, scale and opacity
//! are what the node ends up with after its own keys, what carries it (its frame, group or parent), and its
//! orientation along its path.

use super::composition::Composition;
use super::{evaluate, target};
use crate::design_tree::{NodeRef, find};
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most node-instants one read returns (60 nodes over 300 frames).
pub const MAX_READ_POSES: usize = 18_000;
/// Most instants one read takes.
pub const MAX_READ_TIMES: usize = 1_200;

/// Reads where nodes are at instants of a composition (Motion: the viewer at the playhead): each node's centre
/// from the frame's top-left corner, its rotation in degrees, scale and opacity, after its keys, what carries it
/// (its frame, group or `parent`) and `orient_along_path`. Nothing changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PoseRead {
    pub board: BoardId,
    /// The composition (its frame). Default: the board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The nodes to read. Default: every layer of the composition.
    #[serde(default)]
    pub nodes: Option<Vec<NodeRef>>,
    /// The instants, in composition milliseconds (at most 1 200).
    pub time_ms: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PosesView {
    pub composition: Id,
    pub frames: Vec<PoseFrame>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PoseFrame {
    pub time_ms: f32,
    pub nodes: Vec<NodePlacement>,
}

/// One node at one instant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodePlacement {
    pub node: Id,
    pub path: String,
    /// Its centre, in pixels from the frame's top-left corner.
    pub x: f32,
    pub y: f32,
    /// Degrees clockwise, Design's rotation included.
    pub rotation: f32,
    pub scale: f32,
    /// Its own opacity; what holds it fades it too.
    pub opacity: f32,
    pub is_shown: bool,
}

/// The poses `read` asks for.
pub fn poses(doc: &Document, read: &PoseRead) -> Result<PosesView, String> {
    let composition = chosen(doc, &read.composition)?;
    let nodes = match &read.nodes {
        Some(references) => target::nodes(doc, composition.frame, references)?,
        None => composition.layers.iter().map(|layer| layer.node).filter(|node| doc.item(*node).is_some()).collect(),
    };
    if read.time_ms.is_empty() || read.time_ms.len() > MAX_READ_TIMES {
        return Err(format!("give 1 to {MAX_READ_TIMES} times"));
    }
    if nodes.len().saturating_mul(read.time_ms.len()) > MAX_READ_POSES {
        return Err(format!("one read returns at most {MAX_READ_POSES} node-instants; ask for fewer nodes or times"));
    }
    let origin = doc.item(composition.frame).ok_or("the composition's frame is gone")?.transform.aabb().min;
    let paths: Vec<String> = nodes.iter().map(|node| find::path_of(doc, *node).unwrap_or_default()).collect();
    let mut frames = Vec::with_capacity(read.time_ms.len());
    for &time_ms in &read.time_ms {
        let posed = evaluate::frame_at(doc, composition.frame, time_ms).map_err(|error| error.to_string())?;
        let placements = nodes
            .iter()
            .zip(&paths)
            .filter_map(|(node, path)| {
                let item = posed.item(*node)?;
                let center = item.transform.pos - origin;
                Some(NodePlacement {
                    node: *node,
                    path: path.clone(),
                    x: round(center.x),
                    y: round(center.y),
                    rotation: round(item.transform.rotation.to_degrees()),
                    scale: round(item.transform.scale),
                    opacity: round(item.transform.opacity),
                    is_shown: !item.is_hidden,
                })
            })
            .collect();
        frames.push(PoseFrame { time_ms: time_ms.clamp(0.0, composition.duration_ms), nodes: placements });
    }
    Ok(PosesView { composition: composition.frame, frames })
}

fn chosen<'a>(doc: &'a Document, reference: &Option<NodeRef>) -> Result<&'a Composition, String> {
    match reference {
        Some(reference) => {
            let frame = target::frame(doc, reference)?;
            doc.timeline.composition(frame).ok_or(format!("frame {frame} has no composition"))
        }
        None => match doc.timeline.compositions.as_slice() {
            [only] => Ok(only),
            [] => Err("this board has no composition; start with composition_create".into()),
            _ => Err("this board has several compositions; say which in `composition`".into()),
        },
    }
}

/// A thousandth: enough for a degree check at 0.001° and a pixel at 0.001 px, short enough to read.
fn round(value: f32) -> f32 {
    (value * 1_000.0).round() / 1_000.0
}
