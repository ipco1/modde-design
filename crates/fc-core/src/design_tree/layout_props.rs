//! The `design_apply` properties of grid layout, layout guides and constraints: a frame's `columns`, `rows` and
//! `row_gap`, its `guides`, and a child's cell (`grid_column`, `grid_row`, `column_span`, `row_span`,
//! `cell_align_x`, `cell_align_y`) and `constraints`.

use super::spec::{Align, NodeProps, NumberValue, TrackValue, TracksValue};
use crate::auto_layout::grid::{GridCell, MAX_TRACKS, Track};
use crate::auto_layout::{AutoLayout, ChildLayout, Direction, Place, track};
use crate::layout_guides::{GuideKind, LayoutGuide, MAX_GUIDES};
use crate::model::{Item, ItemKind};
use crate::variables::Palette;

type Result<T> = std::result::Result<T, String>;

/// Sets a frame's grid tracks and row gap. Tracks make the frame a grid.
pub(super) fn set_grid(item: &mut Item, props: &NodeProps, palette: &Palette) -> Result<()> {
    if props.columns.is_none() && props.rows.is_none() && props.row_gap.is_none() {
        return Ok(());
    }
    let ItemKind::Frame(data) = &mut item.kind else { return Err("only frames have grid columns and rows".into()) };
    let layout = data.layout.get_or_insert_with(|| AutoLayout {
        direction: Direction::Grid,
        gap: 0.0,
        line_gap: 0.0,
        padding: crate::auto_layout::Padding::default(),
        ..AutoLayout::default()
    });
    if let Some(columns) = &props.columns {
        layout.columns = tracks(columns)?;
        layout.direction = Direction::Grid;
    }
    if let Some(rows) = &props.rows {
        layout.rows = tracks(rows)?;
        layout.direction = Direction::Grid;
    }
    if let Some(gap) = &props.row_gap {
        let gap = match gap {
            NumberValue::Number(gap) => *gap,
            NumberValue::Variable(name) => {
                let name = name.trim().trim_start_matches('$');
                let variable = palette.get(name).map_err(|error| error.0)?;
                let mode = palette.board_mode.as_deref().unwrap_or_default();
                let value = variable.value_in(mode, &palette.modes);
                value.and_then(crate::variables::number_of).ok_or(format!("variable `${name}` is not a number"))?
            }
        };
        if !gap.is_finite() || !crate::auto_layout::GAP_RANGE.contains(&gap) {
            return Err("row_gap is out of range".into());
        }
        layout.line_gap = gap;
    }
    Ok(())
}

/// A frame's tracks from `12` (twelve `1fr` columns) or `[240, "1fr", "2fr", "hug"]`.
fn tracks(value: &TracksValue) -> Result<Vec<Track>> {
    let listed = match value {
        TracksValue::Count(count) => {
            let count = usize::from(*count);
            if count == 0 || count > MAX_TRACKS {
                return Err(format!("a grid has 1–{MAX_TRACKS} columns or rows"));
            }
            return Ok(vec![Track::Fraction(1.0); count]);
        }
        TracksValue::Tracks(listed) => listed,
    };
    if listed.is_empty() || listed.len() > MAX_TRACKS {
        return Err(format!("a grid has 1–{MAX_TRACKS} columns or rows"));
    }
    listed.iter().map(track).collect()
}

fn track(value: &TrackValue) -> Result<Track> {
    let size_ok = |size: f32| size.is_finite() && (0.0..=100_000.0).contains(&size);
    match value {
        TrackValue::Size(size) if size_ok(*size) => Ok(Track::Fixed(*size)),
        TrackValue::Size(size) => Err(format!("track size {size} is out of range")),
        TrackValue::Text(text) => {
            let text = text.trim().to_lowercase();
            if text == "hug" || text == "auto" {
                return Ok(Track::Hug);
            }
            if let Some(share) = text.strip_suffix("fr").and_then(|share| share.trim().parse::<f32>().ok())
                && share.is_finite()
                && share > 0.0
                && share <= 1_000.0
            {
                return Ok(Track::Fraction(share));
            }
            if let Some(size) = text.strip_suffix("px").and_then(|size| size.trim().parse::<f32>().ok())
                && size_ok(size)
            {
                return Ok(Track::Fixed(size));
            }
            Err(format!("`{text}` is not a track; use a number, \"1fr\" or \"hug\""))
        }
    }
}

/// Replaces a frame's layout guides.
pub(super) fn set_guides(item: &mut Item, props: &NodeProps) -> Result<()> {
    let Some(guides) = &props.guides else { return Ok(()) };
    let ItemKind::Frame(data) = &mut item.kind else { return Err("only frames have layout guides".into()) };
    if guides.len() > MAX_GUIDES {
        return Err(format!("a frame has at most {MAX_GUIDES} layout guides"));
    }
    for guide in guides {
        guide.check()?;
    }
    data.guides = guides.clone();
    Ok(())
}

/// Replaces a frame's export presets.
pub(super) fn set_exports(item: &mut Item, props: &NodeProps) -> Result<()> {
    let Some(presets) = &props.exports else { return Ok(()) };
    let ItemKind::Frame(data) = &mut item.kind else { return Err("only frames have export presets".into()) };
    crate::export::preset::check(presets).map_err(|error| error.0)?;
    data.exports = presets.clone();
    Ok(())
}

/// Whether `props` set anything about the node's cell or constraints in its parent frame.
pub(super) fn has_child_props(props: &NodeProps) -> bool {
    props.grid_column.is_some()
        || props.grid_row.is_some()
        || props.is_grid_cell_auto.is_some()
        || props.column_span.is_some()
        || props.row_span.is_some()
        || props.cell_align_x.is_some()
        || props.cell_align_y.is_some()
        || props.constraints.is_some()
}

/// Writes the node's cell and constraints into its settings in the parent frame. A reference to a layout guide band
/// is checked against the frame's `guides` first, so a refused one changes nothing.
pub(super) fn set_child(settings: &mut ChildLayout, guides: &[LayoutGuide], props: &NodeProps) -> Result<()> {
    if let Some(constraints) = &props.constraints {
        if let Some(reference) = constraints.horizontal_reference {
            track::check(guides, GuideKind::Columns, reference)?;
        }
        if let Some(reference) = constraints.vertical_reference {
            track::check(guides, GuideKind::Rows, reference)?;
        }
    }
    let has_cell = props.grid_column.is_some()
        || props.grid_row.is_some()
        || props.is_grid_cell_auto.is_some()
        || props.column_span.is_some()
        || props.row_span.is_some()
        || props.cell_align_x.is_some()
        || props.cell_align_y.is_some();
    if has_cell {
        let cell = settings.grid.get_or_insert_with(GridCell::default);
        if props.is_grid_cell_auto == Some(true) {
            cell.column = None;
            cell.row = None;
        }
        if let Some(column) = props.grid_column {
            cell.column = Some(column);
        }
        if let Some(row) = props.grid_row {
            cell.row = Some(row);
        }
        if let Some(span) = props.column_span {
            cell.column_span = span.max(1);
        }
        if let Some(span) = props.row_span {
            cell.row_span = span.max(1);
        }
        if let Some(align) = props.cell_align_x {
            cell.align_x = Some(place(align));
        }
        if let Some(align) = props.cell_align_y {
            cell.align_y = Some(place(align));
        }
    }
    if let Some(constraints) = &props.constraints {
        if let Some(horizontal) = constraints.horizontal {
            settings.constraints.horizontal = horizontal;
        }
        if let Some(vertical) = constraints.vertical {
            settings.constraints.vertical = vertical;
        }
        if let Some(reference) = constraints.horizontal_reference {
            settings.constraints.horizontal_reference = reference;
        }
        if let Some(reference) = constraints.vertical_reference {
            settings.constraints.vertical_reference = reference;
        }
    }
    Ok(())
}

fn place(align: Align) -> Place {
    match align {
        Align::Start | Align::Baseline => Place::Start,
        Align::Center => Place::Center,
        Align::End => Place::End,
    }
}

#[cfg(test)]
mod tests {
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, Outcome};
    use crate::design_tree::{DesignApply, DesignCommand, DesignRead, DesignTree, ReadField, read};
    use crate::workspace::{BoardId, Workspace};
    use serde_json::json;

    fn run(workspace: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
        let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        command::apply(workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp).map_err(|error| error.0)
    }

    fn tree(workspace: &Workspace, board: BoardId) -> DesignTree {
        let request = DesignRead { board, fields: vec![ReadField::Layout], ..Default::default() };
        read(&workspace.board(board).unwrap().doc, &request).unwrap()
    }

    fn card(span: u16) -> serde_json::Value {
        json!({ "type": "frame", "width": "fill", "height": 100, "column_span": span, "fill": "#FFFFFF" })
    }

    #[test]
    fn a_grid_frame_places_spanning_cards_on_its_columns_and_follows_a_new_width() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let children = vec![card(3), card(3), card(3), card(3), card(8), card(4)];
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "grid", "width": 1240, "columns": 12,
            "gap": 20, "row_gap": 24, "children": children }}]);
        let grid = run(&mut workspace, board, ops).unwrap().names["grid"];
        let nodes = tree(&workspace, board).nodes;
        let boxes: Vec<(f32, f32, f32)> = nodes[1..].iter().map(|node| (node.x, node.y, node.width)).collect();
        assert_eq!(boxes[0], (0.0, 0.0, 295.0));
        assert_eq!(boxes[3], (945.0, 0.0, 295.0));
        assert_eq!(boxes[4], (0.0, 124.0, 820.0));
        assert_eq!(boxes[5], (840.0, 124.0, 400.0));
        assert_eq!((nodes[0].height, nodes[0].layout.as_ref().unwrap().layout.as_str()), (224.0, "grid"));
        assert_eq!(nodes[1].cell.unwrap().column_span, 3);

        run(&mut workspace, board, json!([{ "op": "update", "node": grid, "width": 1000 }])).unwrap();
        let nodes = tree(&workspace, board).nodes;
        // (1000 - 220) / 12 = 65 a column.
        assert_eq!((nodes[2].x, nodes[2].width), (255.0, 235.0));
        assert_eq!((nodes[6].x, nodes[6].width), (680.0, 320.0));
    }

    #[test]
    fn a_pinned_grid_child_goes_back_to_the_next_free_cell_with_is_grid_cell_auto() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let cell = |key: &str| json!({ "type": "rect", "key": key, "width": 50, "height": 20 });
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "grid", "width": 200, "columns": 2,
            "gap": 0, "padding": 0, "children": [cell("first"), cell("second")] }}]);
        let names = run(&mut workspace, board, ops).unwrap().names;
        let x_of = |workspace: &Workspace, key: &str| {
            tree(workspace, board).nodes.into_iter().find(|node| node.id == names[key]).unwrap().x
        };
        assert_eq!((x_of(&workspace, "first"), x_of(&workspace, "second")), (0.0, 100.0));
        let pin = json!([{ "op": "update", "node": names["first"], "grid_column": 1, "grid_row": 1 }]);
        run(&mut workspace, board, pin).unwrap();
        assert_eq!(x_of(&workspace, "first"), 100.0);
        let unpin = json!([{ "op": "update", "node": names["first"], "is_grid_cell_auto": true }]);
        run(&mut workspace, board, unpin).unwrap();
        assert_eq!((x_of(&workspace, "first"), x_of(&workspace, "second")), (0.0, 100.0));
    }

    #[test]
    fn cards_that_fill_a_grid_row_all_take_the_tallest_cards_content_height() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let card = |key: &str, height: f32| json!({ "type": "frame", "key": key, "layout": "vertical",
            "width": "fill", "height": "fill", "padding": 10,
            "children": [{ "type": "rect", "width": 20, "height": height }] });
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "grid", "width": 400, "columns": 2,
            "gap": 10, "children": [card("short", 30.0), card("tall", 80.0)] }}]);
        let names = run(&mut workspace, board, ops).unwrap().names;
        let height = |workspace: &Workspace, key: &str| {
            tree(workspace, board).nodes.into_iter().find(|node| node.id == names[key]).unwrap().height
        };
        assert_eq!((height(&workspace, "short"), height(&workspace, "tall")), (100.0, 100.0));
        let tall_rect = tree(&workspace, board).nodes.iter().find(|node| node.parent == Some(names["tall"])).unwrap().id;
        run(&mut workspace, board, json!([{ "op": "update", "node": tall_rect, "height": 40 }])).unwrap();
        assert_eq!((height(&workspace, "short"), height(&workspace, "tall")), (60.0, 60.0), "the row shrinks back");
    }

    #[test]
    fn a_frame_keeps_its_layout_guides_and_bad_ones_are_refused() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let guides = json!([
            { "kind": "columns", "count": 12, "gutter": 20, "margin": 32 },
            { "kind": "grid", "size": 8 }
        ]);
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "width": 1440, "height": 900, "guides": guides }}]);
        run(&mut workspace, board, ops).unwrap();
        let guides = tree(&workspace, board).nodes[0].layout.clone().unwrap().guides;
        assert_eq!((guides.len(), guides[0].margin, guides[1].size), (2, 32.0, Some(8.0)));
        let bad = json!([{ "op": "insert", "node": { "type": "frame", "guides": [{ "count": 0 }] }}]);
        assert!(run(&mut workspace, board, bad).unwrap_err().contains("1–1000"));
    }

    #[test]
    fn an_absolute_child_of_an_auto_layout_frame_follows_its_constraints_when_the_frame_is_resized() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "bar", "width": 400, "height": 60,
            "layout": "horizontal", "children": [
                { "type": "rect", "width": 40, "height": 20 },
                { "type": "rect", "key": "badge", "absolute": true, "x": 350, "y": 10, "width": 40, "height": 20,
                  "constraints": { "horizontal": "end" } }
            ]}}]);
        let names = run(&mut workspace, board, ops).unwrap().names;
        run(&mut workspace, board, json!([{ "op": "update", "node": names["bar"], "width": 600 }])).unwrap();
        let badge = tree(&workspace, board).nodes.into_iter().find(|node| node.id == names["badge"]).unwrap();
        assert_eq!((badge.x, badge.width), (550.0, 40.0));
        assert_eq!(badge.constraints.unwrap().horizontal, crate::auto_layout::Constraint::End);
    }
}
