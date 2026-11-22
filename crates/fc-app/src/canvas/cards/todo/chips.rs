//! The line of chips under a task (DR5.13.2, DR5.13.5): its due date, the progress of its subtasks and its
//! assignees. Colour means state here (overdue, all done) or a person, never decoration.

use super::layout::{CHIP_HEIGHT, TaskRow};
use crate::canvas::paint::{Fonts, Geo, START_BG, radius};
use crate::theme;
use eframe::egui::{Color32, Painter, epaint, vec2};
use fc_core::Rgba;
use fc_core::color::palette::{self, PALETTE, PaletteGroup};
use fc_core::ids::PersonId;
use fc_core::kinds::TodoList;
use fc_core::kinds::todo::dates;
use fc_core::project_info::Person;
use std::time::{SystemTime, UNIX_EPOCH};

/// Chip text size (world units).
pub const CHIP_FONT: f32 = 12.0;
const CHIP_PAD_X: f32 = 6.0;
const CHIP_GAP: f32 = 4.0;
/// Diameter of an assignee's initial.
const AVATAR_SIZE: f32 = CHIP_HEIGHT;

// ponytail: the overdue tones are my pick (Tailwind red 100 / 700, 5.3:1); move them to theme.rs with the theme
// owner, next to BLOOD.
const OVERDUE_BG: Color32 = Color32::from_rgb(0xFE, 0xE2, 0xE2);
const OVERDUE_TEXT: Color32 = Color32::from_rgb(0xB9, 0x1C, 0x1C);

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Today's date (`YYYY-MM-DD`), for due-date labels and the date picker.
pub fn today() -> String {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    dates::date_from_unix_ms(i64::try_from(since_epoch.as_millis()).unwrap_or(0))
}

/// "Today", "Tomorrow", "Yesterday" or "Oct 31" (with the year when it isn't this year), then the time if set.
pub fn due_label(due_date: &str, due_time: Option<&str>, today: &str) -> String {
    let days = dates::days_from_date(due_date).zip(dates::days_from_date(today)).map(|(due, now)| due - now);
    let day = match days {
        Some(0) => "Today".to_owned(),
        Some(1) => "Tomorrow".to_owned(),
        Some(-1) => "Yesterday".to_owned(),
        _ => short_date(due_date, today),
    };
    match due_time {
        Some(time) => format!("{day} {time}"),
        None => day,
    }
}

/// A due date before today. It can happen with time even though the picker offers no past dates (DR8.1).
pub fn is_overdue(due_date: &str, today: &str) -> bool {
    match (dates::days_from_date(due_date), dates::days_from_date(today)) {
        (Some(due), Some(now)) => due < now,
        _ => false,
    }
}

fn short_date(date: &str, today: &str) -> String {
    let month: usize = date.get(5..7).and_then(|month| month.parse().ok()).unwrap_or(0);
    let day: u32 = date.get(8..10).and_then(|day| day.parse().ok()).unwrap_or(0);
    let Some(month_name) = month.checked_sub(1).and_then(|index| MONTHS.get(index)) else { return date.to_owned() };
    if date.get(..4) == today.get(..4) {
        format!("{month_name} {day}")
    } else {
        format!("{month_name} {day}, {}", &date[..4])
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
    pub today: &'a str,
}

/// Paints the task's chips left to right from its text's left edge, until the text width runs out.
pub fn paint(chips: &ChipsPaint<'_>, list: &TodoList, index: usize, row: &TaskRow) {
    let task = &list.tasks[index];
    let top = row.chips_top();
    let end = row.text_x + row.text_width;
    let mut x = row.text_x;
    if let Some(due_date) = &task.due_date {
        let label = due_label(due_date, task.due_time.as_deref(), chips.today);
        let is_late = !task.is_done && is_overdue(due_date, chips.today);
        let (fill, text) = if is_late { (OVERDUE_BG, OVERDUE_TEXT) } else { (theme::HOVER, theme::TEXT_2) };
        x = text_chip(chips, &label, x, top, end, fill, text);
    }
    if let Some(progress) = list.progress(index) {
        let is_complete = progress.done == progress.total;
        let (fill, text) = if is_complete { (START_BG, theme::SLIME) } else { (theme::HOVER, theme::TEXT_2) };
        x = text_chip(chips, &format!("{}/{}", progress.done, progress.total), x, top, end, fill, text);
    }
    for person in &task.assignees {
        if x + AVATAR_SIZE > end {
            break;
        }
        avatar(chips, *person, x, top);
        x += AVATAR_SIZE + CHIP_GAP;
    }
}

/// A rounded chip with a label; returns where the next chip starts.
fn text_chip(chips: &ChipsPaint<'_>, label: &str, x: f32, top: f32, end: f32, fill: Color32, text: Color32) -> f32 {
    let geo = chips.geo;
    let max_text = (end - x - CHIP_PAD_X * 2.0).max(0.0);
    let galley = geo.galley(chips.painter, label, chips.fonts.regular(CHIP_FONT), text, max_text);
    let text_size = galley.size() / geo.scale;
    let width = text_size.x + CHIP_PAD_X * 2.0;
    geo.fill(chips.painter, vec2(x, top), vec2(width, CHIP_HEIGHT), radius(CHIP_HEIGHT * 0.5 * geo.scale), fill);
    let text_min = vec2(x + CHIP_PAD_X, top + (CHIP_HEIGHT - text_size.y) * 0.5);
    let shape = epaint::TextShape::new(geo.at(text_min), galley, text).with_angle(geo.rotation);
    chips.painter.add(shape);
    x + width + CHIP_GAP
}

fn avatar(chips: &ChipsPaint<'_>, person: PersonId, x: f32, top: f32) {
    let geo = chips.geo;
    let fill = person_fill(chips.people, person);
    let center = geo.at(vec2(x + AVATAR_SIZE * 0.5, top + AVATAR_SIZE * 0.5));
    chips.painter.circle_filled(center, AVATAR_SIZE * 0.5 * geo.scale, theme::color(fill, geo.opacity));
    let ink = theme::color(palette::text_on(fill), geo.opacity);
    let letter = initial(chips.people, person);
    let galley = geo.galley(chips.painter, &letter, chips.fonts.strong(CHIP_FONT), ink, AVATAR_SIZE);
    let shape = epaint::TextShape::new(center - galley.size() * 0.5, galley, ink);
    chips.painter.add(shape);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_dates_read_as_days_near_today_and_as_short_dates_further_away() {
        let today = "2026-11-22";
        assert_eq!(due_label("2026-11-22", None, today), "Today");
        assert_eq!(due_label("2026-11-23", Some("18:00"), today), "Tomorrow 18:00");
        assert_eq!(due_label("2026-11-21", None, today), "Yesterday");
        assert_eq!(due_label("2026-10-31", None, today), "Oct 31");
        assert_eq!(due_label("2027-01-05", None, today), "Jan 5, 2027");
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
