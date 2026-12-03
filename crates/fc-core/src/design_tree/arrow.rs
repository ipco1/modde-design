use crate::{Document, Id, PathPoint, Rgba, V2, v2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const MIN_LENGTH: f32 = 2.0;
const MAX_COORDINATE: f32 = 1_000_000.0;
const HEAD_LENGTH: f32 = 12.0;
const STROKE_WIDTH: f32 = 2.0;
const INK: Rgba = Rgba::rgb(24, 24, 27);

/// Draws an arrow in world coordinates, from its tail to its tip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ArrowOp {
    pub start: V2,
    pub end: V2,
    pub key: Option<String>,
}

/// The shaft and two open wings, shared by the drag preview and the committed path.
pub fn points(start: V2, end: V2) -> Option<[V2; 5]> {
    if [start.x, start.y, end.x, end.y].into_iter().any(|value| !value.is_finite() || value.abs() > MAX_COORDINATE) {
        return None;
    }
    let delta = end - start;
    let length = delta.length();
    if length < MIN_LENGTH {
        return None;
    }
    let forward = delta * (1.0 / length);
    // ponytail: store a normal editable path with a baked-in open arrowhead, not a parametric stroke cap.
    let depth = HEAD_LENGTH.min(length / 3.0);
    let wing = v2(-forward.y, forward.x) * (depth * 0.5);
    let base = end - forward * depth;
    Some([start, end, base + wing, end, base - wing])
}

pub(super) fn insert(doc: &mut Document, request: &ArrowOp) -> Result<Id, String> {
    let points = points(request.start, request.end)
        .ok_or_else(|| "an arrow needs two finite positions at least 2 units apart".to_owned())?;
    let points = points.into_iter().map(|p| PathPoint { p, handle: V2::ZERO }).collect();
    let id = doc.add_path(points, false).expect("arrow has five points");
    let item = doc.item_mut(id).expect("new arrow");
    item.name = "Arrow".into();
    item.style.stroke = INK;
    item.style.stroke_width = STROKE_WIDTH;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Command, ItemKind, Stamp, Workspace, command};
    use crate::design_tree::{DesignApply, DesignCommand, DesignOp};

    #[test]
    fn design_arrow_batches_create_one_editable_path_and_reject_degenerate_arrows() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Design");
        let stamp = Stamp::now(Author::User);
        let command = |end| Command::Design(DesignCommand::Apply(DesignApply {
            board, ops: vec![DesignOp::Arrow(ArrowOp { start: V2::ZERO, end, key: Some("arrow".into()) })],
        }));
        let result = command::apply(&mut ws, &command(v2(60.0, 0.0)), &stamp).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        let arrow = doc.item(result.names["arrow"]).unwrap();
        let ItemKind::Path { points, closed, .. } = &arrow.kind else { panic!("expected an editable path") };
        assert!(!closed);
        assert_eq!(points.len(), 5);
        assert_eq!(points[1], points[3]);
        assert!(points[2].p.y > points[4].p.y);
        assert!(command::apply(&mut ws, &command(V2::ZERO), &stamp).is_err());
        assert_eq!(ws.board(board).unwrap().doc.items.len(), 1);
    }
}
