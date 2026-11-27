//! How tickets and columns look: their colours (readable on any fill, DR5.15.4) and the painting of one ticket,
//! shared by the kanban card and the ticket card.

use crate::canvas::paint::{Anchor, Geo, Line, radius, card_surface, content_theme};
use crate::theme;
use eframe::egui::{self, Color32, Painter, Rect, Stroke, StrokeKind, Vec2, epaint, vec2};
use fc_core::Rgba;
use fc_core::color::ColorRef;
use fc_core::color::palette;
use fc_core::kinds::Ticket;
use fc_core::project_info::{Person, ProjectColor, ProjectInfo};

use super::super::CardPaint;

/// Ticket title size (world units).
pub const TICKET_FONT: f32 = 13.0;
/// Chip text size (world units).
pub const CHIP_FONT: f32 = 11.0;
/// Inner padding of a ticket.
pub const TICKET_PAD: f32 = 10.0;
pub const TICKET_RADIUS: f32 = 6.0;
pub const COLUMN_RADIUS: f32 = 8.0;
pub const CHIP_HEIGHT: f32 = 16.0;
pub const CHIP_PAD: f32 = 6.0;
pub const CHIP_GAP: f32 = 4.0;
/// A column's colour is mixed this far toward white for its panel, so the tickets on it stand out.
const COLUMN_TINT: f32 = 0.82;
/// How far a chip's background on a ticket moves from the ticket's fill toward its text colour.
const CHIP_TINT: f32 = 0.1;
/// Width of a white ticket's hairline outline (world units).
const TICKET_OUTLINE: f32 = 1.0;
/// The column colour's dot in its header.
pub const COLUMN_DOT_RADIUS: f32 = 4.0;


/// The colours one ticket is painted with.
#[derive(Clone, Copy)]
pub struct TicketColors {
    pub fill: Color32,
    pub text: Color32,
    /// Secondary text (the due date) on `chip_fill`, ≥ 4.5:1.
    pub muted: Color32,
    /// White tickets get a hairline so they show on a light column.
    pub outline: Option<Color32>,
    pub chip_fill: Color32,
}

/// A ticket's colours: its own fill, or white, with text that keeps 4.5:1 on it.
pub fn ticket_colors(color: Option<ColorRef>, project_colors: &[ProjectColor]) -> TicketColors {
    let Some(color) = color else {
        // `bg/elevated`: white in light, a step above the card in dark, so tickets stand off their column.
        return TicketColors {
            fill: theme::bg_elevated(),
            text: theme::text_primary(),
            muted: theme::text_secondary(),
            outline: Some(theme::border()),
            chip_fill: theme::bg_hover(),
        };
    };
    let fill = color.fill(content_theme(), project_colors);
    let text = palette::text_on(fill);
    let chip_fill = palette::mix(fill, text, CHIP_TINT);
    // The due date sits on its chip, so it is checked against the chip.
    let muted = palette::readable(rgba(theme::text_secondary()), chip_fill);
    TicketColors {
        fill: theme::color(fill, 1.0),
        text: theme::color(text, 1.0),
        muted: theme::color(muted, 1.0),
        outline: None,
        chip_fill: theme::color(chip_fill, 1.0),
    }
}

/// A column's panel fill and its header text colour.
pub fn column_colors(color: Option<ColorRef>, project: &ProjectInfo) -> (Color32, Color32) {
    // `bg/canvas`: a quiet well inside the card in both themes, under `bg/elevated` tickets.
    let Some(color) = color else { return (theme::bg_canvas(), theme::text_primary()) };
    let panel = palette::mix(color.fill(content_theme(), &project.colors), rgba(card_surface()), COLUMN_TINT);
    let text = palette::readable(rgba(theme::text_primary()), panel);
    (theme::color(panel, 1.0), theme::color(text, 1.0))
}

/// A label chip's fill and text colour.
pub fn label_colors(color: ColorRef, project: &ProjectInfo) -> (Color32, Color32) {
    let fill = color.fill(content_theme(), &project.colors);
    (theme::color(fill, 1.0), theme::color(palette::text_on(fill), 1.0))
}

pub fn rgba(color: Color32) -> Rgba {
    Rgba::rgb(color.r(), color.g(), color.b())
}

/// `YYYY-MM-DD` as "Oct 31". Anything else is shown as it is.
pub fn short_date(date: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let month = date.get(5..7).and_then(|month| month.parse::<usize>().ok());
    let day = date.get(8..10).and_then(|day| day.parse::<u32>().ok());
    match (month, day) {
        (Some(month @ 1..=12), Some(day)) => format!("{} {day}", MONTHS[month - 1]),
        _ => date.to_owned(),
    }
}

/// The first letter of a person's name, for their round chip.
pub fn initial(person: &Person) -> String {
    person.name.chars().next().map_or_else(|| "?".to_owned(), |letter| letter.to_uppercase().collect())
}

/// What painting a ticket needs from the frame.
pub struct TicketPainter<'a> {
    pub painter: &'a Painter,
    pub geo: &'a Geo,
    pub regular: egui::FontId,
    pub strong: egui::FontId,
    pub project: &'a ProjectInfo,
    pub people: &'a [Person],
}

impl<'a> TicketPainter<'a> {
    pub fn new(paint: &'a CardPaint<'_>, geo: &'a Geo) -> Self {
        TicketPainter {
            painter: paint.painter,
            geo,
            regular: paint.fonts.regular(CHIP_FONT),
            strong: paint.fonts.strong(TICKET_FONT),
            project: paint.ws.project_info(paint.board),
            people: &paint.ws.people,
        }
    }

    /// Fills `rect` (local world units) with rounded corners and an optional hairline.
    pub fn panel(&self, rect: Rect, corner: f32, fill: Color32, outline: Option<Color32>) {
        let geo = self.geo;
        let stroke = match outline {
            Some(color) => Stroke::new(TICKET_OUTLINE * geo.scale, color.gamma_multiply(geo.opacity)),
            None => Stroke::NONE,
        };
        let screen = geo.sub(rect.min.to_vec2(), rect.size());
        let fill = fill.gamma_multiply(geo.opacity);
        let shape = epaint::RectShape::new(screen, radius(corner * geo.scale), fill, stroke, StrokeKind::Inside);
        self.painter.add(shape.with_angle(geo.rotation));
    }

    /// One ticket inside a kanban: its fill, its title on one line and, when it has any, a row of chips.
    pub fn ticket(&self, ticket: &Ticket, rect: Rect) {
        let colors = ticket_colors(ticket.color, &self.project.colors);
        self.panel(rect, TICKET_RADIUS, colors.fill, colors.outline);
        if !self.geo.shows_text(TICKET_FONT) {
            return;
        }
        let title = if ticket.title.is_empty() { "Untitled" } else { ticket.title.as_str() };
        let line = Line { text: title, font: self.strong.clone(), color: colors.text };
        let title_mid = vec2(rect.min.x + TICKET_PAD, rect.min.y + super::layout::TICKET_HEIGHT * 0.5);
        self.geo.line_mid(self.painter, line, title_mid, rect.width() - TICKET_PAD * 2.0, Anchor::Start);
        if super::layout::has_chips(ticket) {
            let chips_top = rect.min.y + super::layout::TICKET_HEIGHT - CHIP_GAP;
            self.chips(ticket, &colors, vec2(rect.min.x + TICKET_PAD, chips_top), rect.width() - TICKET_PAD * 2.0);
        }
    }

    /// Labels, then the due date, then the assignees, left to right from `min`, until `max_width` runs out.
    pub fn chips(&self, ticket: &Ticket, colors: &TicketColors, min: Vec2, max_width: f32) {
        let mut x = min.x;
        let right = min.x + max_width;
        let labels = ticket.labels.iter().filter_map(|id| self.project.labels.iter().find(|label| label.id == *id));
        for label in labels {
            let (fill, text) = label_colors(label.color, self.project);
            let Some(width) = self.chip(&label.name, vec2(x, min.y), right - x, fill, text) else { return };
            x += width + CHIP_GAP;
        }
        if let Some(due) = &ticket.due_date {
            let Some(width) = self.chip(&short_date(due), vec2(x, min.y), right - x, colors.chip_fill, colors.muted)
            else {
                return;
            };
            x += width + CHIP_GAP;
        }
        let assignees = ticket.assignees.iter().filter_map(|id| self.people.iter().find(|person| person.id == *id));
        for person in assignees {
            if x + CHIP_HEIGHT > right {
                return;
            }
            let center = vec2(x + CHIP_HEIGHT * 0.5, min.y + CHIP_HEIGHT * 0.5);
            let fill = theme::bg_section().gamma_multiply(self.geo.opacity);
            self.painter.circle_filled(self.geo.at(center), CHIP_HEIGHT * 0.5 * self.geo.scale, fill);
            let line = Line { text: &initial(person), font: self.regular.clone(), color: theme::text_primary() };
            let width = self.geo.galley(self.painter, line.text, line.font.clone(), line.color, CHIP_HEIGHT).size().x;
            let start = vec2(center.x - width / self.geo.scale * 0.5, center.y);
            self.geo.line_mid(self.painter, line, start, CHIP_HEIGHT, Anchor::Start);
            x += CHIP_HEIGHT + CHIP_GAP;
        }
    }

    /// A rounded chip with `text`, at most `max_width` wide. Returns its width, or `None` when it doesn't fit.
    fn chip(&self, text: &str, min: Vec2, max_width: f32, fill: Color32, text_color: Color32) -> Option<f32> {
        let text_max = max_width - CHIP_PAD * 2.0;
        if text_max <= CHIP_FONT {
            return None;
        }
        let galley = self.geo.galley(self.painter, text, self.regular.clone(), text_color, text_max);
        let width = galley.size().x / self.geo.scale + CHIP_PAD * 2.0;
        let rect = Rect::from_min_size(min.to_pos2(), vec2(width, CHIP_HEIGHT));
        self.panel(rect, CHIP_HEIGHT * 0.5, fill, None);
        let line = Line { text, font: self.regular.clone(), color: text_color };
        let at = vec2(min.x + CHIP_PAD, min.y + CHIP_HEIGHT * 0.5);
        self.geo.line_mid(self.painter, line, at, text_max, Anchor::Start);
        Some(width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::color::palette::{PALETTE, contrast};

    #[test]
    fn ticket_text_stays_readable_on_every_palette_colour() {
        let project = ProjectInfo::default();
        for entry in PALETTE {
            let colors = ticket_colors(Some(ColorRef::Palette { name: entry.color }), &project.colors);
            let fill = rgba(colors.fill);
            assert!(contrast(rgba(colors.text), fill) >= 4.5, "{} title", entry.name);
            assert!(contrast(rgba(colors.muted), rgba(colors.chip_fill)) >= 4.5, "{} due date", entry.name);
            let (panel, header) = column_colors(Some(ColorRef::Palette { name: entry.color }), &project);
            assert!(contrast(rgba(header), rgba(panel)) >= 4.5, "{} column header", entry.name);
            let (chip, chip_text) = label_colors(ColorRef::Palette { name: entry.color }, &project);
            assert!(contrast(rgba(chip_text), rgba(chip)) >= 4.5, "{} label", entry.name);
        }
    }

    #[test]
    fn dark_custom_ticket_colours_get_light_text() {
        let night = ColorRef::Custom { rgba: Rgba::rgb(0x10, 0x10, 0x30) };
        let colors = ticket_colors(Some(night), &[]);
        assert_eq!(colors.text, Color32::WHITE);
    }

    #[test]
    fn due_dates_show_as_month_and_day() {
        assert_eq!(short_date("2026-10-31"), "Oct 31");
        assert_eq!(short_date("2026-01-05"), "Jan 5");
        assert_eq!(short_date("soon"), "soon");
    }
}
