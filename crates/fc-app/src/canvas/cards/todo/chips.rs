//! The line of chips under a task (DR5.13.2, DR5.13.5; `Chip/Due` and `Chip/Assignee` in `04 · Componentes
//! Draft`): its due date with a calendar icon, the progress of its subtasks and its assignees (initial and name).
//! Colour means state here (overdue, done) or a person, never decoration.

use super::layout::{CHIP_HEIGHT, TaskRow};
use crate::canvas::paint::{
    Fonts, Geo, chip_fill, overdue_fill, overdue_text, radius, success_fill, success_text,
};
use crate::icons::Icon;
use crate::theme;
use eframe::egui::{Color32, Painter, epaint, vec2};
use fc_core::Rgba;
use fc_core::color::palette::{self, PALETTE, PaletteGroup};
use fc_core::ids::PersonId;
use fc_core::kinds::TodoList;
use crate::clock::Today;
use fc_core::kinds::todo::dates::days_from_date;
use fc_core::project_info::Person;

/// Chip text size (world units).
pub const CHIP_FONT: f32 = 12.0;
const CHIP_PAD_X: f32 = 6.0;
const CHIP_GAP: f32 = 4.0;
/// Diameter of an assignee's initial, and its letter size (world units).
const AVATAR_SIZE: f32 = CHIP_HEIGHT;
const AVATAR_FONT: f32 = 10.0;

/// The calendar icon at the start of a date chip, and the gap after it (world units).
const DATE_ICON: f32 = 12.0;
const DATE_ICON_GAP: f32 = 4.0;
/// An assignee chip's name is cut at this width (world units).
const NAME_MAX_WIDTH: f32 = 96.0;

/// Today's date (`YYYY-MM-DD`), for due-date labels and the date picker.
pub fn today() -> String {
    crate::clock::today()
}

/// "Today", "Tomorrow", "Yesterday" or the date in the user's format ("31 Oct", with the year when it isn't this
/// year), then the time if set.
pub fn due_label(due_date: &str, due_time: Option<&str>, today: Today<'_>) -> String {
    let days = days_from_date(due_date).zip(days_from_date(today.date)).map(|(due, now)| due - now);
    let day = match days {
        Some(0) => "Today".to_owned(),
        Some(1) => "Tomorrow".to_owned(),
        Some(-1) => "Yesterday".to_owned(),
        _ => crate::clock::short_date_label(due_date, today.date, today.format),
    };
    match due_time {
        Some(time) => format!("{day} {}", crate::prefs::time_label(time)),
        None => day,
    }
}

/// A due date before today. It can happen with time even though the picker offers no past dates (DR8.1).
pub fn is_overdue(due_date: &str, today: &str) -> bool {
    match (days_from_date(due_date), days_from_date(today)) {
        (Some(due), Some(now)) => due < now,
        _ => false,
    }
}

/// One person's colour: a solid palette colour picked by their place in the people list.
// ponytail: by list position until people have a colour of their own (DR10).
pub fn person_fill(people: &[Person], person: PersonId) -> Rgba {
    let solids: Vec<_> = PALETTE.iter().filter(|entry| entry.group == PaletteGroup::Solid).collect();
    let position = people.iter().position(|known| known.id == person).unwrap_or(0);
    solids[position % solids.len()].light
}

/// The initial shown for a person ("?" for someone not in the list).
pub fn initial(people: &[Person], person: PersonId) -> String {
    let name = people.iter().find(|known| known.id == person).map_or("?", |known| known.name.as_str());
    name.chars().next().map_or("?".to_owned(), |first| first.to_uppercase().collect())
}

/// What the chips of one task are painted with.
pub struct ChipsPaint<'a> {
    pub painter: &'a Painter,
    pub fonts: &'a Fonts,
    pub geo: &'a Geo,
    pub people: &'a [Person],
    /// Today and the date format, read once per frame.
    pub today: Today<'a>,
    /// The kanban column a shared task is in (its state, DR8.6).
    pub state: Option<&'a str>,
}

/// Paints the task's chips left to right from its text's left edge, until the text width runs out.
pub fn paint(chips: &ChipsPaint<'_>, list: &TodoList, index: usize, row: &TaskRow) {
    let task = &list.tasks[index];
    let top = row.chips_top();
    let end = row.text_x + row.text_width;
    let mut x = row.text_x;
    // ponytail: no `Chip/State` in the kit yet; a neutral chip with the kanban icon and the column's name, the
    // look of the progress chip. Replace it with the kit's component when the pen file has one.
    if let Some(state) = chips.state {
        let tone = ChipTone { fill: chip_fill(), text: theme::text_secondary() };
        x = text_chip(chips, state, ChipPlace { x, top, end, icon: Some(Icon::Kanban) }, tone);
    }
    if let Some(due_date) = &task.due_date {
        let label = due_label(due_date, task.due_time.as_deref(), chips.today);
        let is_late = !task.is_done && is_overdue(due_date, chips.today.date);
        let tone = match (task.is_done, is_late) {
            (true, _) => ChipTone { fill: success_fill(), text: success_text() },
            (false, true) => ChipTone { fill: overdue_fill(), text: overdue_text() },
            (false, false) => ChipTone { fill: chip_fill(), text: theme::text_secondary() },
        };
        x = text_chip(chips, &label, ChipPlace { x, top, end, icon: Some(Icon::Calendar) }, tone);
    }
    if let Some(progress) = list.progress(index) {
        let tone = if progress.done == progress.total {
            ChipTone { fill: success_fill(), text: success_text() }
        } else {
            ChipTone { fill: chip_fill(), text: theme::text_secondary() }
        };
        let label = format!("{}/{}", progress.done, progress.total);
        x = text_chip(chips, &label, ChipPlace { x, top, end, icon: None }, tone);
    }
    for person in &task.assignees {
        if x + AVATAR_SIZE > end {
            break;
        }
        x = assignee_chip(chips, *person, x, top, end);
    }
}

/// A chip's colours.
struct ChipTone {
    fill: Color32,
    text: Color32,
}

/// Where a chip goes: its left edge, its top, the right edge it must not pass, and its leading icon.
struct ChipPlace {
    x: f32,
    top: f32,
    end: f32,
    icon: Option<Icon>,
}

/// A rounded chip with an optional icon and a label; returns where the next chip starts.
fn text_chip(chips: &ChipsPaint<'_>, label: &str, place: ChipPlace, tone: ChipTone) -> f32 {
    let geo = chips.geo;
    let icon_room = if place.icon.is_some() { DATE_ICON + DATE_ICON_GAP } else { 0.0 };
    let max_text = (place.end - place.x - CHIP_PAD_X * 2.0 - icon_room).max(0.0);
    let galley = geo.galley(chips.painter, label, chips.fonts.regular(CHIP_FONT), tone.text, max_text);
    let text_size = galley.size() / geo.scale;
    let width = text_size.x + CHIP_PAD_X * 2.0 + icon_room;
    let corners = radius(f32::from(theme::RADIUS_SM) * geo.scale);
    geo.fill(chips.painter, vec2(place.x, place.top), vec2(width, CHIP_HEIGHT), corners, tone.fill);
    if let Some(icon) = place.icon {
        let center = vec2(place.x + CHIP_PAD_X + DATE_ICON * 0.5, place.top + CHIP_HEIGHT * 0.5);
        geo.icon(chips.painter, icon, center, DATE_ICON, tone.text);
    }
    let text_min = vec2(place.x + CHIP_PAD_X + icon_room, place.top + (CHIP_HEIGHT - text_size.y) * 0.5);
    let shape = epaint::TextShape::new(geo.at(text_min), galley, tone.text).with_angle(geo.rotation);
    chips.painter.add(shape);
    place.x + width + CHIP_GAP
}

/// An assignee (`Chip/Assignee`): the person's initial on their colour, then their name, on a neutral chip. When
/// the name doesn't fit, the chip is the initial alone. Returns where the next chip starts.
fn assignee_chip(chips: &ChipsPaint<'_>, person: PersonId, x: f32, top: f32, end: f32) -> f32 {
    let geo = chips.geo;
    let name = chips.people.iter().find(|known| known.id == person).map(|known| known.name.as_str());
    let name_room = (end - x - AVATAR_SIZE - CHIP_PAD_X - DATE_ICON_GAP).min(NAME_MAX_WIDTH);
    if let Some(name) = name.filter(|_| name_room > CHIP_FONT * 2.0) {
        let font = chips.fonts.regular(CHIP_FONT);
        let galley = geo.galley(chips.painter, name, font, theme::text_secondary(), name_room);
        let text_size = galley.size() / geo.scale;
        let width = AVATAR_SIZE + DATE_ICON_GAP + text_size.x + CHIP_PAD_X;
        let corners = radius(CHIP_HEIGHT * 0.5 * geo.scale);
        geo.fill(chips.painter, vec2(x, top), vec2(width, CHIP_HEIGHT), corners, chip_fill());
        let text_min = vec2(x + AVATAR_SIZE + DATE_ICON_GAP, top + (CHIP_HEIGHT - text_size.y) * 0.5);
        let shape = epaint::TextShape::new(geo.at(text_min), galley, theme::text_secondary()).with_angle(geo.rotation);
        chips.painter.add(shape);
        avatar(chips, person, x, top);
        return x + width + CHIP_GAP;
    }
    avatar(chips, person, x, top);
    x + AVATAR_SIZE + CHIP_GAP
}

fn avatar(chips: &ChipsPaint<'_>, person: PersonId, x: f32, top: f32) {
    let geo = chips.geo;
    let fill = person_fill(chips.people, person);
    let center = geo.at(vec2(x + AVATAR_SIZE * 0.5, top + AVATAR_SIZE * 0.5));
    chips.painter.circle_filled(center, AVATAR_SIZE * 0.5 * geo.scale, theme::color(fill, geo.opacity));
    let ink = theme::color(palette::text_on(fill), geo.opacity);
    let letter = initial(chips.people, person);
    let galley = geo.galley(chips.painter, &letter, chips.fonts.strong(AVATAR_FONT), ink, AVATAR_SIZE);
    let shape = epaint::TextShape::new(center - galley.size() * 0.5, galley, ink);
    chips.painter.add(shape);
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::remote::DateFormat;

    #[test]
    fn due_dates_read_as_days_near_today_and_as_short_dates_further_away() {
        let today = Today { date: "2026-11-22", format: DateFormat::MonthDayYear };
        assert_eq!(due_label("2026-11-22", None, today), "Today");
        assert_eq!(due_label("2026-11-23", Some("18:00"), today), "Tomorrow 18:00");
        assert_eq!(due_label("2026-11-21", None, today), "Yesterday");
        assert_eq!(due_label("2026-10-31", None, today), "Oct 31");
        assert_eq!(due_label("2027-01-05", None, today), "Jan 5, 2027");
    }

    #[test]
    fn due_dates_further_away_follow_the_date_format() {
        let date = "2026-11-22";
        let day_first = Today { date, format: DateFormat::DayMonthYear };
        assert_eq!(due_label("2026-10-31", None, day_first), "31 Oct");
        assert_eq!(due_label("2027-01-05", None, day_first), "5 Jan 2027");
        let numeric = Today { date, format: DateFormat::DayMonthYearNumeric };
        assert_eq!(due_label("2026-10-31", None, numeric), "31/10");
        assert_eq!(due_label("2026-11-23", None, numeric), "Tomorrow", "near days keep their names");
    }

    #[test]
    fn only_dates_before_today_are_overdue() {
        assert!(is_overdue("2026-11-21", "2026-11-22"));
        assert!(!is_overdue("2026-11-22", "2026-11-22"));
        assert!(!is_overdue("not a date", "2026-11-22"));
    }

    #[test]
    fn a_person_reads_as_their_initial_and_keeps_one_colour() {
        let people = vec![Person { id: PersonId::LOCAL, name: "ana".into() }];
        assert_eq!(initial(&people, PersonId::LOCAL), "A");
        assert_eq!(initial(&people, PersonId(9)), "?");
        assert_eq!(person_fill(&people, PersonId::LOCAL), person_fill(&people, PersonId::LOCAL));
    }
}
