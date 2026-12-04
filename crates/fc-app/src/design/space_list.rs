//! The list of design spaces the mode switcher's Design offers (DR5.21.15) when the open Draft board doesn't say
//! which space to open: it has no space card while the project has spaces (their cards were removed, or they live
//! on other boards), or it has cards of several spaces. Each row opens its space; a space no Draft board shows on a
//! card says "No card". The last row makes a new space, as the switcher does on a project without spaces. A space's
//! other pages are not rows: they have no card, and opening the space opens its first page. Agents read the same
//! list with `space_list`.
//!
//! The list is read from the workspace once, when it opens, so nothing per frame scans the project. It is a dark
//! menu (`widgets::overlay`, the kit's `ContextMenu` / `MenuItem` / `MenuHeader`), dropped from where the switcher was
//! clicked.
// ponytail: the kit has no frame for this list; it is built from the dark menu widgets, with "No card" in the
// shortcut column as the mark. Draw it in Pencil (menus and bars, eGS4e) if it needs more than that.

use crate::app::FrankApp;
use crate::canvas::menu;
use crate::widgets;
use eframe::egui::{self, Pos2, pos2};
use fc_core::BoardId;

/// What a space with no card on any Draft board says in its row.
const NO_CARD_MARK: &str = "No card";
/// Gap between the switcher's click and the list's top edge (points).
const DROP_GAP: f32 = 8.0;

/// One row: a design space, its name and whether some Draft board shows it on a card.
#[derive(Clone, Debug, PartialEq)]
pub struct SpaceRow {
    pub space: BoardId,
    pub name: String,
    pub has_card: bool,
}

/// The open list (`DesignState::space_list`).
#[derive(Default)]
pub struct SpaceListState {
    /// The rows while the list is open.
    rows: Option<Vec<SpaceRow>>,
    /// The list's top-left corner on screen and the pass it first showed on (the click that opened it doesn't close
    /// it). `None` until it first shows.
    placed: Option<(Pos2, u64)>,
    /// The list was opened by the mode switcher's Motion: the pick opens its space and then enters Motion.
    enters_motion: bool,
}

impl SpaceListState {
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.rows.is_some()
    }

    /// The rows shown, for tests.
    #[cfg(test)]
    pub fn rows(&self) -> &[SpaceRow] {
        self.rows.as_deref().unwrap_or_default()
    }
}

/// Opens the list with the project's design spaces. It shows under the pointer (where the switcher was clicked) or,
/// from a key, at the top of the canvas.
pub fn open(app: &mut FrankApp) {
    let project = app.ws.project_of(app.current);
    let spaces = app.read_workspace(|ws| fc_core::space_card::spaces_of_project(ws, project));
    let rows = spaces
        .into_iter()
        .map(|(space, summary)| SpaceRow {
            space,
            name: app.ws.board(space).map(|board| board.name.clone()).unwrap_or_default(),
            has_card: summary.cards > 0,
        })
        .collect();
    app.design_ui.space_list = SpaceListState { rows: Some(rows), placed: None, enters_motion: false };
}

/// Makes the open list end in Motion: Motion's own switcher asks for a space when the Draft board has no one space,
/// and the pick must not drop the user in Design instead.
pub fn enter_motion_after_pick(app: &mut FrankApp) {
    if app.design_ui.space_list.rows.is_some() {
        app.design_ui.space_list.enters_motion = true;
    }
}

/// What the user picked in the list.
enum Pick {
    Space(BoardId),
    NewSpace,
}

/// Draws the list while it is open, and runs the pick. Escape or a click outside closes it.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(rows) = app.design_ui.space_list.rows.clone() else { return };
    let (anchor, opened_on_pass) = *app.design_ui.space_list.placed.get_or_insert_with(|| {
        let top_of_canvas = pos2(app.canvas.rect.center().x, app.canvas.rect.top());
        let pointer = ctx.input(|input| input.pointer.interact_pos()).unwrap_or(top_of_canvas);
        (pointer + egui::vec2(0.0, DROP_GAP), ctx.cumulative_pass_nr())
    });
    let mut pick = None;
    let area = egui::Area::new(egui::Id::unique("fc-design-space-list"))
        .order(egui::Order::Foreground)
        .fixed_pos(anchor)
        .constrain(true)
        .show(ctx, |ui| {
            widgets::overlay::menu_style().apply(ui.style_mut());
            widgets::overlay::menu_frame().show(ui, |ui| {
                menu::setup(ui);
                widgets::menu_header(ui, "Open a design space");
                for row in &rows {
                    let mark = if row.has_card { "" } else { NO_CARD_MARK };
                    if menu::entry(ui, &row.name, mark) {
                        pick = Some(Pick::Space(row.space));
                    }
                }
                menu::divider(ui);
                if menu::entry(ui, "New design space", "") {
                    pick = Some(Pick::NewSpace);
                }
            });
        });
    let is_opening_click = ctx.cumulative_pass_nr() == opened_on_pass;
    let is_dismissed = ctx.input(|input| input.key_pressed(egui::Key::Escape))
        || (!is_opening_click && area.response.clicked_elsewhere());
    finish(app, pick, is_dismissed);
}

/// Closes the list on a pick or a dismissal and runs the pick: opens or makes the space, and from Motion's switcher
/// goes on into Motion.
fn finish(app: &mut FrankApp, pick: Option<Pick>, is_dismissed: bool) {
    let enters_motion = app.design_ui.space_list.enters_motion;
    if pick.is_some() || is_dismissed {
        app.design_ui.space_list.rows = None;
    }
    match pick {
        Some(Pick::Space(space)) => super::open_design_space(app, space),
        Some(Pick::NewSpace) => super::create_design_space(app),
        None => return,
    }
    if enters_motion {
        crate::motion::enter(app);
    }
}

#[cfg(test)]
impl SpaceListState {
    /// Picks `space` as a click on its row would, for the tests of what a pick leads to.
    pub fn pick_for_test(app: &mut FrankApp, space: BoardId) {
        finish(app, Some(Pick::Space(space)), false);
    }
}
