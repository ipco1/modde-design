//! The layer list's columns (MO8.2): which ones show and where each sits, with the kit's widths (`Timeline/LayerRow`:
//! Mode 76, T 24, Matte 92, Parent & Link 108, then the switches). A right-click on the list header opens the menu
//! that shows or hides each one (MO8.2.1, After Effects' "Columns"), and the footer's button, or F4, switches the
//! list between the Modes group, the Switches group and both (MO7.5.2).
//!
//! What the list shows is view state of this window, never shared data, so it has no Command or MCP tool: the
//! values the columns edit (blend mode, switches, matte, parent) all do (`layer_update`, `paint_update`).
//!
//! The first column, the layer's name, always shows and takes the room the others leave, down to [`NAME_WIDTH`].

use crate::widgets::{self, MenuRowKind};
use eframe::egui::Ui;
use std::collections::HashSet;

/// Where the name column starts (points from the list's left edge) and its width at the default layout; the
/// columns that show follow it.
pub const NAME_X: f32 = 124.0;
pub const NAME_WIDTH: f32 = 160.0;
/// Room after the last column.
const END_PADDING: f32 = 8.0;
/// A switch's slot: its icon is centred 10 points from its column's left edge, the kit's 20-point slot.
const SWITCH_CENTER: f32 = 10.0;

/// A column after the name, in the order the list draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    /// The layer's blend mode (Design's), a menu.
    Mode,
    /// T: the track matte's checkbox, on when the layer is matted.
    Track,
    /// Track matte.
    Matte,
    /// Parent & Link.
    Parent,
    /// The shy switch (view state: with the header's shy button on, shy layers leave the list).
    Shy,
    /// The Orient switch.
    Orient,
    /// The motion blur switch.
    MotionBlur,
    /// The Preserve transparency switch (MO8.8, After Effects' T): the layer draws only where the layers below it do.
    Preserve,
}

impl Column {
    pub const ALL: [Column; 8] = [
        Column::Mode,
        Column::Track,
        Column::Matte,
        Column::Parent,
        Column::Shy,
        Column::Orient,
        Column::MotionBlur,
        Column::Preserve,
    ];

    /// The name the header and the columns menu show.
    pub fn label(self) -> &'static str {
        match self {
            Column::Mode => "Mode",
            Column::Track => "T (track matte)",
            Column::Matte => "Matte",
            Column::Parent => "Parent & Link",
            Column::Shy => "Shy",
            Column::Orient => "Orient along path",
            Column::MotionBlur => "Motion blur",
            Column::Preserve => "Preserve transparency",
        }
    }

    /// Width in points, as the kit's cells and a switch's slot.
    fn width(self) -> f32 {
        match self {
            Column::Mode => 76.0,
            Column::Track => 24.0,
            Column::Matte => 92.0,
            Column::Parent => 108.0,
            Column::Shy | Column::Orient | Column::MotionBlur | Column::Preserve => 24.0,
        }
    }

    fn is_switch(self) -> bool {
        matches!(self, Column::Shy | Column::Orient | Column::MotionBlur | Column::Preserve)
    }

    fn is_in(self, view: ColumnView) -> bool {
        match (view, self) {
            (ColumnView::All, _) | (_, Column::Parent) => true,
            (ColumnView::Modes, Column::Mode | Column::Track | Column::Matte) => true,
            (ColumnView::Switches, Column::Shy | Column::Orient | Column::MotionBlur | Column::Preserve) => true,
            (ColumnView::Modes, Column::Shy | Column::Orient | Column::MotionBlur | Column::Preserve) => false,
            (ColumnView::Switches, Column::Mode | Column::Track | Column::Matte) => false,
        }
    }
}

/// Which group of columns shows (MO7.5.2). Parent & Link shows in all of them, as in After Effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnView {
    #[default]
    All,
    /// Orient and motion blur.
    Switches,
    /// Mode and Matte.
    Modes,
}

impl ColumnView {
    fn next(self) -> ColumnView {
        match self {
            ColumnView::All => ColumnView::Switches,
            ColumnView::Switches => ColumnView::Modes,
            ColumnView::Modes => ColumnView::All,
        }
    }

    /// What the footer button says it shows.
    pub fn label(self) -> &'static str {
        match self {
            ColumnView::All => "Switches and modes",
            ColumnView::Switches => "Switches",
            ColumnView::Modes => "Modes",
        }
    }
}

/// Which columns the list shows.
// ponytail: lasts as long as the window; After Effects keeps it per project. Persist it with the view state when
// a person asks.
#[derive(Clone, Debug)]
pub struct Columns {
    hidden: HashSet<Column>,
    pub view: ColumnView,
}

impl Default for Columns {
    /// The kit's list: every column but Orient (the compass) and Preserve transparency, which the header's menu
    /// brings back. The kit's switches are shy and motion blur only.
    // ponytail: the kit's T is the track matte's checkbox (`Column::Track`), so After Effects' T (MO8.2) has a
    // column of its own, hidden like Orient until the owner decides which one the T slot keeps.
    fn default() -> Self {
        Columns { hidden: HashSet::from([Column::Orient, Column::Preserve]), view: ColumnView::default() }
    }
}

impl Columns {
    pub fn is_shown(&self, column: Column) -> bool {
        !self.hidden.contains(&column) && column.is_in(self.view)
    }

    pub fn toggle(&mut self, column: Column) {
        if !self.hidden.remove(&column) {
            self.hidden.insert(column);
        }
    }

    /// Shows or hides `column` (the header's menu does it one click at a time; the tests do it in one call).
    #[cfg(test)]
    pub fn set_shown(&mut self, column: Column, is_shown: bool) {
        if is_shown {
            self.hidden.remove(&column);
        } else {
            self.hidden.insert(column);
        }
    }

    /// F4 and the footer's button: the next group.
    pub fn cycle_view(&mut self) {
        self.view = self.view.next();
    }

    /// Where each shown column starts, and how wide the list is.
    pub fn layout(&self) -> Layout {
        let mut starts = [None; Column::ALL.len()];
        let mut x = NAME_X + NAME_WIDTH;
        for (index, column) in Column::ALL.into_iter().enumerate() {
            if self.is_shown(column) {
                starts[index] = Some(x);
                x += column.width();
            }
        }
        Layout { starts, width: x + END_PADDING }
    }
}

/// The columns' places for one frame, from the list's left edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    starts: [Option<f32>; Column::ALL.len()],
    /// The whole list, the columns and the room after them.
    pub width: f32,
}

impl Layout {
    /// The left edge of `column`; `None` while it is hidden.
    pub fn x(&self, column: Column) -> Option<f32> {
        let index = Column::ALL.iter().position(|other| *other == column)?;
        self.starts[index]
    }

    /// The middle of a column's cell: a switch's slot, the T box, `None` while it is hidden.
    pub fn center(&self, column: Column) -> Option<f32> {
        let half = if column.is_switch() { SWITCH_CENTER } else { column.width() * 0.5 };
        Some(self.x(column)? + half)
    }

    /// Where the name column ends: the first shown column's edge, or the list's.
    pub fn name_right(&self) -> f32 {
        self.starts.iter().flatten().next().copied().unwrap_or(NAME_X + NAME_WIDTH)
    }
}

/// The header's right-click menu: a check per column.
pub fn menu(ui: &mut Ui, columns: &mut Columns) {
    ui.spacing_mut().item_spacing = eframe::egui::Vec2::ZERO;
    widgets::menu_header(ui, "Columns");
    for column in Column::ALL {
        let kind = if columns.is_shown(column) { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
        // A column of the group the footer hides can't be asked for here; the group comes back first.
        let is_in_view = column.is_in(columns.view);
        let row = ui.add_enabled_ui(is_in_view, |ui| widgets::menu_row(ui, kind, None, column.label(), "")).inner;
        if row.clicked() {
            columns.toggle(column);
        }
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Switches and modes", &crate::shortcuts::hint("motion.switches_and_modes")).clicked() {
        columns.cycle_view();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_layout_is_the_kits_and_a_hidden_column_closes_its_gap() {
        let columns = Columns::default();
        let layout = columns.layout();
        assert_eq!(layout.x(Column::Mode), Some(284.0));
        assert_eq!(layout.x(Column::Track), Some(360.0));
        assert_eq!(layout.x(Column::Matte), Some(384.0));
        assert_eq!(layout.x(Column::Parent), Some(476.0));
        assert_eq!(layout.center(Column::Shy), Some(594.0));
        assert_eq!(layout.x(Column::Orient), None, "the compass is behind the header's menu");
        assert_eq!(layout.center(Column::MotionBlur), Some(618.0));
        assert_eq!(layout.width, super::super::LIST_WIDTH);

        let mut columns = Columns::default();
        columns.toggle(Column::Matte);
        let layout = columns.layout();
        assert_eq!(layout.x(Column::Matte), None);
        assert_eq!(layout.x(Column::Parent), Some(384.0), "Parent & Link moves left over the gap");
        assert!(layout.width < super::super::LIST_WIDTH);
    }

    #[test]
    fn the_name_takes_the_room_of_columns_that_are_gone() {
        let mut columns = Columns::default();
        for column in Column::ALL {
            if columns.is_shown(column) {
                columns.toggle(column);
            }
        }
        let layout = columns.layout();
        assert_eq!(layout.name_right(), NAME_X + NAME_WIDTH);
        assert_eq!(layout.width, NAME_X + NAME_WIDTH + END_PADDING);
    }

    #[test]
    fn f4_walks_through_all_the_switches_and_the_modes() {
        let mut columns = Columns::default();
        assert!(columns.is_shown(Column::Mode) && columns.is_shown(Column::MotionBlur));
        columns.cycle_view();
        assert!(!columns.is_shown(Column::Mode) && columns.is_shown(Column::MotionBlur));
        assert!(columns.is_shown(Column::Parent), "Parent & Link stays");
        columns.cycle_view();
        assert!(columns.is_shown(Column::Matte) && columns.is_shown(Column::Track) && !columns.is_shown(Column::Shy));
        columns.cycle_view();
        assert_eq!(columns.view, ColumnView::All);
    }
}
