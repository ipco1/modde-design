//! Snapping of moved and resized items (DR3.5.2 grid, DR3.5.3 smart guides).
//!
//! - **Grid:** when the board snaps to its grid (`BoardSettings::grid.snaps`), a moved item's top-left corner and a
//!   resized item's size land on whole cells. Holding the snap modifier (Ctrl, ⌘ on a Mac) while dragging inverts
//!   the board setting for that drag, so snapping can be turned on (or off) for one move.
//! - **Smart guides:** when the grid doesn't snap (in a design space: `design::guides`, to siblings and parent), a
//!   moved item's edges and centre snap to the edges and centres of
//!   the items on screen within [`GUIDE_SNAP_DISTANCE`], and `overlays.rs` draws a line along each match. A resized
//!   item's moving edges snap to the same lines ([`snap_resized_to_items`]). Settings › Canvas › Snap to other items
//!   (`ViewPrefs::snaps_to_items`) turns them off on mood boards.
//!
//! The move drag snaps the first dragged item with [`snap_item`] and moves the rest of the selection by the same
//! amount; the resize drag snaps the new size with [`snap_size`] on the grid, else its edges to the guides.
//! Snapping only changes where the pointer puts things, so the commands (and MCP's `items_move`, `item_transform`)
//! carry exact positions: UI-only by design.

use super::camera::visible_world;
use crate::app::FrankApp;
use fc_core::{Aabb, Id, V2, v2};
use std::collections::HashSet;

/// An edge or centre this close to another one (screen points) snaps to it.
const GUIDE_SNAP_DISTANCE: f32 = 6.0;
/// Edges this close (screen points) count as aligned and get a guide line.
const GUIDE_MATCH_DISTANCE: f32 = 0.5;

/// A smart guide: a vertical (`Axis::X`, at x = `at`) or horizontal (`Axis::Y`, at y = `at`) line from `from` to
/// `to` along the other axis, all in world units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub axis: Axis,
    pub at: f32,
    pub from: f32,
    pub to: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// Whether moves and resizes snap to the chosen grid in this drag, inverted by the snap modifier.
pub fn is_grid_snapping(app: &FrankApp) -> bool {
    let board_snaps = app.ws.board(app.current).is_some_and(|board| board.settings.grid.snaps);
    (uses_pixel_grid(app) || board_snaps) != app.canvas.view.is_snap_toggled
}

fn uses_pixel_grid(app: &FrankApp) -> bool {
    app.canvas.view.snaps_to_pixels && crate::design::is_design_board(app)
}

fn grid_size(app: &FrankApp) -> f32 {
    if uses_pixel_grid(app) {
        return 1.0;
    }
    app.ws.board(app.current).map_or(fc_core::board_settings::DEFAULT_GRID_SIZE, |board| board.settings.grid.size)
}

/// Whether item geometry should contribute snap lines. Design uses siblings and the parent frame.
/// Ruler guides are independent of this preference.
pub(crate) fn snaps_to_other_items(app: &FrankApp) -> bool {
    app.canvas.view.prefs.snaps_to_items
}

/// Where the world point `world` lands: the nearest grid crossing while grid snapping is on, else `world`.
pub fn snap_point(app: &FrankApp, world: V2) -> V2 {
    if !is_grid_snapping(app) {
        return world;
    }
    let cell = grid_size(app);
    v2((world.x / cell).round() * cell, (world.y / cell).round() * cell)
}

/// Where the moved item `item` lands when the pointer puts its centre at `center` (world units): its top-left
/// corner on the grid, or its edges on the smart guides.
pub fn snap_item(app: &FrankApp, item: Id, center: V2) -> V2 {
    let Some(half) = half_extent(app, item) else { return center };
    if is_grid_snapping(app) {
        return snap_point(app, center - half) + half;
    }
    if crate::design::is_design_board(app) {
        return crate::design::guides::snap_move(app, item, center);
    }
    if !snaps_to_other_items(app) {
        return center;
    }
    let others = alignment_targets(app);
    let threshold = GUIDE_SNAP_DISTANCE / app.canvas.cam.zoom;
    let moved = Aabb { min: center - half, max: center + half };
    let dx = nearest_offset(lines(moved, Axis::X), others.iter().flat_map(|other| lines(*other, Axis::X)), threshold);
    let dy = nearest_offset(lines(moved, Axis::Y), others.iter().flat_map(|other| lines(*other, Axis::Y)), threshold);
    center + v2(dx.unwrap_or(0.0), dy.unwrap_or(0.0))
}

/// The size a resize to `size` lands on (world units): whole grid cells (at least one) while grid snapping is on.
pub fn snap_size(app: &FrankApp, size: V2) -> V2 {
    if !is_grid_snapping(app) {
        return size;
    }
    let cell = grid_size(app);
    let snap = |side: f32| ((side / cell).round() * cell).max(cell);
    v2(snap(size.x), snap(size.y))
}

/// The resized box `bounds` (world units) with its moving edges snapped to the edges and centres of the items on
/// screen, on a mood board with Snap to other items on (DR3.5.3). `moving` says which edges move per axis (-1 the
/// left or top, 1 the right or bottom, 0 none). The caller skips it while the grid snaps.
pub fn snap_resized_to_items(app: &FrankApp, bounds: Aabb, moving: V2) -> Aabb {
    if !snaps_to_other_items(app) {
        return bounds;
    }
    let others = alignment_targets(app);
    let threshold = GUIDE_SNAP_DISTANCE / app.canvas.cam.zoom;
    let mut snapped = bounds;
    if moving.x != 0.0 {
        let edge = if moving.x < 0.0 { &mut snapped.min.x } else { &mut snapped.max.x };
        let targets = others.iter().flat_map(|other| lines(*other, Axis::X));
        *edge += nearest_offset([*edge; 3], targets, threshold).unwrap_or(0.0);
    }
    if moving.y != 0.0 {
        let edge = if moving.y < 0.0 { &mut snapped.min.y } else { &mut snapped.max.y };
        let targets = others.iter().flat_map(|other| lines(*other, Axis::Y));
        *edge += nearest_offset([*edge; 3], targets, threshold).unwrap_or(0.0);
    }
    snapped
}

/// The guide lines for the box `moved` (a moved or resized item, world units): every edge or centre of it that
/// lines up with one of an item on screen. Empty while the grid snaps, and in a design space, which draws its own
/// (`design::guides`).
pub fn guides_around(app: &FrankApp, moved: Aabb) -> Vec<Guide> {
    if is_grid_snapping(app) || crate::design::is_design_board(app) || !snaps_to_other_items(app) {
        return Vec::new();
    }
    let tolerance = GUIDE_MATCH_DISTANCE / app.canvas.cam.zoom;
    let mut found: Vec<Guide> = Vec::new();
    for other in alignment_targets(app) {
        for axis in [Axis::X, Axis::Y] {
            for edge in lines(moved, axis) {
                if lines(other, axis).iter().any(|target| (target - edge).abs() <= tolerance) {
                    add_guide(&mut found, axis, edge, moved, other);
                }
            }
        }
    }
    found
}

/// Adds the guide at `at` spanning both boxes, or stretches the one already there.
fn add_guide(found: &mut Vec<Guide>, axis: Axis, at: f32, moved: Aabb, other: Aabb) {
    let (from, to) = match axis {
        Axis::X => (moved.min.y.min(other.min.y), moved.max.y.max(other.max.y)),
        Axis::Y => (moved.min.x.min(other.min.x), moved.max.x.max(other.max.x)),
    };
    match found.iter_mut().find(|guide| guide.axis == axis && guide.at == at) {
        Some(guide) => {
            guide.from = guide.from.min(from);
            guide.to = guide.to.max(to);
        }
        None => found.push(Guide { axis, at, from, to }),
    }
}

/// Half the size of the item's box on screen (rotation included), `None` if it isn't on the board.
fn half_extent(app: &FrankApp, item: Id) -> Option<V2> {
    let item = app.doc.item(item)?;
    let bounds = app.doc.transform_at(item, app.time).aabb();
    Some((bounds.max - bounds.min) * 0.5)
}

/// Bounds of the items on screen that don't move with the selection (the selected items and the cards in a
/// selected wall move together).
fn alignment_targets(app: &FrankApp) -> Vec<Aabb> {
    let index = &app.canvas.view.index;
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let is_moving = |item: &fc_core::Item| {
        selected.contains(&item.id) || item.parent.is_some_and(|parent| selected.contains(&parent))
    };
    let on_screen = index.items_in(visible_world(&app.canvas.cam, app.canvas.rect));
    let still = on_screen.into_iter().filter(|i| app.doc.items.get(*i).is_some_and(|item| !is_moving(item)));
    still.filter_map(|i| index.item_bounds().get(i).copied()).collect()
}

/// The three lines of a box along `axis`: its start edge, centre and end edge.
fn lines(bounds: Aabb, axis: Axis) -> [f32; 3] {
    match axis {
        Axis::X => [bounds.min.x, (bounds.min.x + bounds.max.x) * 0.5, bounds.max.x],
        Axis::Y => [bounds.min.y, (bounds.min.y + bounds.max.y) * 0.5, bounds.max.y],
    }
}

/// The smallest shift (within `threshold`) that puts one of `moved` on one of `targets`.
fn nearest_offset(moved: [f32; 3], targets: impl Iterator<Item = f32>, threshold: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for target in targets {
        for edge in moved {
            let offset = target - edge;
            let is_closer = best.is_none_or(|best| offset.abs() < best.abs());
            if offset.abs() <= threshold && is_closer {
                best = Some(offset);
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::board_settings::BoardUpdate;
    use fc_core::{Command, ItemKind, command};

    /// The guides for `item` moved to put its centre at `center`.
    fn guides(app: &FrankApp, item: Id, center: V2) -> Vec<Guide> {
        let half = half_extent(app, item).unwrap();
        guides_around(app, Aabb { min: center - half, max: center + half })
    }

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-snap-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Snap".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        app
    }

    fn rect(app: &mut FrankApp, pos: V2, size: V2) -> Id {
        let create = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(pos),
            size: Some(size),
            name: None,
            wall: None,
            index: None,
        };
        let id = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        app.canvas.view.index.refresh(&app.doc, app.current, app.doc_revision, app.time);
        id
    }

    fn turn_grid_snapping_on(app: &mut FrankApp, size: f32) {
        let update = BoardUpdate {
            board: app.current,
            snaps_to_grid: Some(true),
            grid_size: Some(size),
            ..Default::default()
        };
        app.dispatch(Command::Board(fc_core::board::BoardCommand::Update(update))).unwrap();
    }

    #[test]
    fn without_snapping_points_and_sizes_stay_where_the_pointer_put_them() {
        let app = app("off");
        assert_eq!(snap_point(&app, v2(13.5, -7.25)), v2(13.5, -7.25));
        assert_eq!(snap_size(&app, v2(101.0, 33.0)), v2(101.0, 33.0));
    }

    #[test]
    fn grid_snapping_puts_the_top_left_corner_on_the_grid_and_sizes_on_whole_cells() {
        let mut app = app("grid");
        turn_grid_snapping_on(&mut app, 24.0);
        let id = rect(&mut app, v2(0.0, 0.0), v2(100.0, 60.0));
        // Top-left at (13 - 50, 50 - 30) = (-37, 20) lands on (-48, 24).
        assert_eq!(snap_item(&app, id, v2(13.0, 50.0)), v2(-48.0 + 50.0, 24.0 + 30.0));
        assert_eq!(snap_size(&app, v2(101.0, 5.0)), v2(96.0, 24.0));
    }

    #[test]
    fn the_snap_modifier_inverts_the_board_setting_for_the_drag() {
        let mut app = app("modifier");
        app.canvas.view.is_snap_toggled = true;
        assert_eq!(snap_point(&app, v2(13.0, 13.0)), v2(24.0, 24.0), "off on the board, on while held");
        turn_grid_snapping_on(&mut app, 24.0);
        assert_eq!(snap_point(&app, v2(13.0, 13.0)), v2(13.0, 13.0), "on on the board, off while held");
    }

    #[test]
    fn t4_design_pixel_snap_uses_one_pixel_even_with_the_dot_grid_on() {
        let mut app = app("design-pixel");
        let create = command::BoardCreate {
            parent: app.current,
            name: "Design".into(),
            kind: fc_core::BoardKind::Design,
            at: None,
            wall: None,
            index: None,
        };
        let board = app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
        app.open_board(board);
        turn_grid_snapping_on(&mut app, 24.0);
        app.canvas.view.snaps_to_pixels = true;
        assert_eq!(snap_point(&app, v2(13.5, -7.25)), v2(14.0, -7.0));
        assert_eq!(snap_size(&app, v2(3.2, 5.9)), v2(3.0, 6.0));
        app.canvas.view.is_snap_toggled = true;
        assert_eq!(snap_point(&app, v2(13.5, -7.25)), v2(13.5, -7.25));
    }

    #[test]
    fn a_moved_item_snaps_to_a_nearby_edge_and_shows_a_guide_there() {
        let mut app = app("guides");
        app.canvas.cam.zoom = 1.0;
        let rect_center = app.canvas.rect.center();
        app.canvas.cam.center_on(app.canvas.rect, v2(0.0, 0.0));
        assert!(rect_center.x > 0.0);
        let still = rect(&mut app, v2(0.0, 0.0), v2(100.0, 100.0));
        let moved = rect(&mut app, v2(300.0, 300.0), v2(100.0, 100.0));
        app.sel.set(moved);
        // Its left edge 4 units right of the still item's right edge (50): it snaps 4 units left.
        let snapped = snap_item(&app, moved, v2(104.0, 200.0));
        assert_eq!(snapped, v2(100.0, 200.0));
        let guides = guides(&app, moved, snapped);
        assert!(guides.iter().any(|guide| guide.axis == Axis::X && guide.at == 50.0), "{guides:?}");
        // Far from everything: no snap.
        assert_eq!(snap_item(&app, moved, v2(700.0, 700.0)), v2(700.0, 700.0));
        assert!(app.doc.item(still).is_some());
    }

    #[test]
    fn with_snap_to_other_items_off_a_moved_item_stays_where_the_pointer_put_it() {
        let mut app = app("guides-off");
        app.canvas.cam.zoom = 1.0;
        app.canvas.cam.center_on(app.canvas.rect, v2(0.0, 0.0));
        rect(&mut app, v2(0.0, 0.0), v2(100.0, 100.0));
        let moved = rect(&mut app, v2(300.0, 300.0), v2(100.0, 100.0));
        app.sel.set(moved);
        app.canvas.view.prefs.snaps_to_items = false;
        assert_eq!(snap_item(&app, moved, v2(104.0, 200.0)), v2(104.0, 200.0));
        assert!(guides(&app, moved, v2(100.0, 200.0)).is_empty());
    }

    #[test]
    fn a_resized_items_moving_edge_snaps_to_a_nearby_edge_on_a_mood_board() {
        let mut app = app("resize-guides");
        app.canvas.cam.zoom = 1.0;
        app.canvas.cam.center_on(app.canvas.rect, v2(0.0, 0.0));
        rect(&mut app, v2(0.0, 0.0), v2(100.0, 100.0));
        let resized = rect(&mut app, v2(300.0, 0.0), v2(100.0, 100.0));
        app.sel.set(resized);
        // The left edge dragged to 53, 3 units right of the still item's right edge (50); the right edge stays.
        let dragged = Aabb { min: v2(53.0, -50.0), max: v2(350.0, 50.0) };
        let snapped = snap_resized_to_items(&app, dragged, v2(-1.0, 0.0));
        assert_eq!(snapped, Aabb { min: v2(50.0, -50.0), max: v2(350.0, 50.0) }, "only the moving edge snaps");
        let guides = guides_around(&app, snapped);
        assert!(guides.iter().any(|guide| guide.axis == Axis::X && guide.at == 50.0), "{guides:?}");
        // The resize drag's path: an upright card on a mood board goes through the same snapping.
        let transform = app.doc.item(resized).unwrap().transform;
        let grown_left = v2(-1.0, 0.0);
        let dragged_center = v2(201.5, 0.0);
        let dragged_size = v2(297.0, 100.0);
        let (center, size) =
            crate::design::guides::snap_resized(&app, resized, &transform, dragged_center, dragged_size, grown_left);
        assert_eq!((center, size), (v2(200.0, 0.0), v2(300.0, 100.0)));
        app.canvas.view.prefs.snaps_to_items = false;
        assert_eq!(snap_resized_to_items(&app, dragged, v2(-1.0, 0.0)), dragged, "Snap to other items off");
        assert!(guides_around(&app, dragged).is_empty());
    }
}
