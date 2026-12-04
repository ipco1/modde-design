//! The Check tab of the left panel (Figma's "Check designs"): what `design_check` finds in the open design space,
//! as a list. Text that overflows its box, layers clipped or sticking out of their frame, siblings that partly
//! cover each other, text below WCAG AA contrast, missing fonts and unknown icons. A row selects its layer.
//!
//! The list is `fc_core::design_tree::check::problems`, the same function the MCP tool runs, worked out again when
//! the board changes and only while the tab is open. Fonts that aren't bundled are handed to text measurement by a
//! worker first, as the MCP server does, so "missing font" means missing here and not just not loaded yet.
//!
//! // ponytail: the kit has no design for this list; it follows the layers panel's rows and the kit's tabs. Check
//! // against variables (raw values that match a token) is parked (web-cut H8.1).

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, Segment, SegmentContent};
use eframe::egui::{self, Align2, Sense, Ui, pos2, vec2};
use fc_core::design_tree::check::{self, Problem, ProblemKind};
use fc_core::project_info::ProjectFont;
use fc_core::{BoardId, Id};
use fc_fonts::usage::Wanted;
use fc_fonts::{Style, installed};
use std::collections::HashSet;
use std::thread::JoinHandle;

/// Height of a row: the layer's name and its message under it (4 px grid).
const ROW_HEIGHT: f32 = 44.0;
const ROW_INSET: f32 = 8.0;
const PANEL_PADDING: f32 = 8.0;
/// Gap between the icon and the text.
const GAP: f32 = 8.0;
/// Most rows kept; a board with more problems shows the first of them and says how many there are.
const MAX_ROWS: usize = 500;
/// Font families handed to text measurement per worker run.
const MAX_FAMILIES_PER_RUN: usize = 32;

/// What the list covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckScope {
    /// Every layer of the space.
    #[default]
    Page,
    /// The selected layers and what is inside them.
    Selection,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    node: Id,
    kind: ProblemKind,
    name: String,
    message: String,
}

/// What a result was worked out from.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    board: BoardId,
    revision: u64,
    scope: CheckScope,
    selection: Vec<Id>,
}

/// The tab's state (`DesignState::check`).
#[derive(Default)]
pub struct CheckState {
    scope: CheckScope,
    key: Option<Key>,
    rows: Vec<Row>,
    /// How many problems there were, which can be more than the rows kept.
    total: usize,
    /// Families (lower case) already handed to a worker.
    tried_fonts: HashSet<String>,
    /// The worker that is registering fonts, if one runs.
    fonts: Option<JoinHandle<()>>,
}

impl CheckState {
    /// The number of problems, when the list is current for the open board (the tab's count).
    pub fn count(&self, board: BoardId, revision: u64) -> Option<usize> {
        let key = self.key.as_ref()?;
        (key.board == board && key.revision == revision && key.scope == CheckScope::Page).then_some(self.total)
    }
}

/// The row label of a kind of problem.
fn label(kind: ProblemKind) -> &'static str {
    match kind {
        ProblemKind::LowContrast => "Low contrast",
        ProblemKind::TextOverflow => "Text overflow",
        ProblemKind::Clipped => "Clipped",
        ProblemKind::OutsideParent => "Outside its frame",
        ProblemKind::Overlap => "Overlap",
        ProblemKind::MissingFont => "Missing font",
        ProblemKind::MissingIcon => "Unknown icon",
        ProblemKind::DuplicateVariant => "Duplicate variant",
    }
}

/// The order kinds are listed in: what makes a design unreadable first.
fn rank(kind: ProblemKind) -> u8 {
    match kind {
        ProblemKind::LowContrast => 0,
        ProblemKind::TextOverflow => 1,
        ProblemKind::MissingFont => 2,
        ProblemKind::MissingIcon => 3,
        ProblemKind::Clipped => 4,
        ProblemKind::OutsideParent => 5,
        ProblemKind::Overlap => 6,
        ProblemKind::DuplicateVariant => 7,
    }
}

/// Draws the tab below the panel's tab bar.
pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    refresh(app, ui.ctx());
    scope_bar(app, ui);
    let state = &app.design_ui.check;
    if state.fonts.is_some() || state.key.is_none() {
        hint(ui, "Checking…");
        return;
    }
    if state.scope == CheckScope::Selection && app.sel.items.is_empty() {
        hint(ui, "Select layers to check them.");
        return;
    }
    if state.rows.is_empty() {
        ui.add_space(theme::TOPBAR_HEIGHT);
        let text = "Text fits, contrast passes, fonts and icons are found.";
        widgets::empty_state(ui, Icon::CheckCircle, "No problems", text, "");
        return;
    }
    let mut picked = None;
    let selected = app.sel.items.clone();
    let rows = &state.rows;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
        for row in &rows[range] {
            if paint_row(ui, row, selected.contains(&row.node)).clicked() {
                picked = Some(row.node);
            }
        }
    });
    if state.total > rows.len() {
        let more = format!("{} more not shown", state.total - rows.len());
        hint(ui, &more);
    }
    if let Some(node) = picked {
        app.sel.set(node);
    }
}

/// The scope switch and the count.
fn scope_bar(app: &mut FrankApp, ui: &mut Ui) {
    ui.add_space(PANEL_PADDING);
    ui.horizontal(|ui| {
        ui.add_space(PANEL_PADDING);
        let segments = [
            Segment::new(CheckScope::Page, SegmentContent::Text("Page")),
            Segment::new(CheckScope::Selection, SegmentContent::Text("Selection")),
        ];
        widgets::segmented(ui, &mut app.design_ui.check.scope, &segments);
        let state = &app.design_ui.check;
        if state.key.is_some() && state.fonts.is_none() {
            let words = if state.total == 1 { "problem" } else { "problems" };
            let text = egui::RichText::new(format!("{} {words}", state.total)).font(theme::regular(theme::UI_SM));
            ui.label(text.color(theme::text_secondary()));
        }
    });
    ui.add_space(PANEL_PADDING);
}

fn hint(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(PANEL_PADDING + ROW_INSET);
        ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    });
}

/// A row: a warning icon, the layer's name and the kind of problem, the message under them.
fn paint_row(ui: &mut Ui, row: &Row, is_selected: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    if is_selected {
        ui.painter().rect_filled(rect, 0.0, theme::accent_subtle());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, theme::bg_hover());
    }
    let icon_rect = egui::Rect::from_center_size(
        pos2(rect.left() + PANEL_PADDING + ROW_INSET + theme::ICON_SIZE / 2.0, rect.center().y),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    crate::icons::paint(ui.painter(), icon_rect, Icon::Warning, theme::warning());
    let text_left = icon_rect.right() + GAP;
    let text_right = rect.right() - PANEL_PADDING;
    let clipped = ui.painter().with_clip_rect(egui::Rect::from_min_max(rect.min, pos2(text_right, rect.max.y)));
    let name_pos = pos2(text_left, rect.top() + ROW_HEIGHT / 4.0);
    let name_font = theme::medium(theme::UI_SM);
    let name_color = theme::text_primary();
    clipped.text(name_pos, Align2::LEFT_CENTER, &row.name, name_font, name_color);
    let kind_pos = pos2(text_right, name_pos.y);
    let kind_font = theme::regular(theme::UI_XS);
    clipped.text(kind_pos, Align2::RIGHT_CENTER, label(row.kind), kind_font, theme::text_secondary());
    let message_pos = pos2(text_left, rect.top() + ROW_HEIGHT * 3.0 / 4.0);
    let message_font = theme::regular(theme::UI_SM);
    clipped.text(message_pos, Align2::LEFT_CENTER, &row.message, message_font, theme::text_secondary());
    response.on_hover_text(&row.message)
}

// ------------------------------------------------------------------ the list

/// Brings the rows up to date: starts the font worker when families are new, and works the list out again when the
/// board, the scope or the selection changed. A drag in progress keeps the last list until the pointer is released.
fn refresh(app: &mut FrankApp, ctx: &egui::Context) {
    if app.design_ui.check.fonts.as_ref().is_some_and(JoinHandle::is_finished) {
        app.design_ui.check.fonts = None;
    }
    if app.design_ui.check.fonts.is_some() {
        return;
    }
    let state = &app.design_ui.check;
    let selection = if state.scope == CheckScope::Selection { app.sel.items.clone() } else { Vec::new() };
    let key = Key { board: app.current, revision: app.doc_revision, scope: state.scope, selection };
    if state.key.as_ref() == Some(&key) {
        return;
    }
    let is_dragging = ctx.input(|input| input.pointer.any_down());
    if is_dragging && state.key.is_some() {
        return;
    }
    if start_font_worker(app, ctx) {
        return;
    }
    let roots: Option<&[Id]> = match key.scope {
        CheckScope::Page => None,
        CheckScope::Selection => Some(&key.selection),
    };
    let mut found = check::problems(&app.doc, roots);
    found.sort_by_key(|problem| rank(problem.kind));
    let total = found.len();
    let rows = found.into_iter().take(MAX_ROWS).map(|problem| row_of(app, problem)).collect();
    let state = &mut app.design_ui.check;
    state.rows = rows;
    state.total = total;
    state.key = Some(key);
}

fn row_of(app: &FrankApp, problem: Problem) -> Row {
    let item = app.doc.item(problem.node);
    let name = item.map(|item| item.name.trim()).filter(|name| !name.is_empty());
    let name = name.map(str::to_owned).or_else(|| item.map(|item| item.kind.label().to_owned()));
    Row { node: problem.node, kind: problem.kind, name: name.unwrap_or_default(), message: problem.message }
}

// ------------------------------------------------------------------ fonts

/// One family to hand to text measurement, with what the worker needs to find its files.
struct FontJob {
    family: String,
    styles: Vec<Style>,
    project_font: Option<ProjectFont>,
}

/// Starts a worker for the board's families that weren't handed over yet. Returns whether one started.
fn start_font_worker(app: &mut FrankApp, ctx: &egui::Context) -> bool {
    let info = app.ws.project_info(app.current);
    let wanted = fc_fonts::usage::families_used(&app.doc.items, &info.text_styles, &info.fonts);
    let jobs = untried_jobs(&app.design_ui.check.tried_fonts, wanted, &info.fonts);
    if jobs.is_empty() {
        return false;
    }
    for job in &jobs {
        app.design_ui.check.tried_fonts.insert(job.family.to_lowercase());
    }
    let assets_dir = fc_core::project::assets_dir(&app.root);
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new().name("fc-check-fonts".to_owned()).spawn(move || {
        register_faces(&jobs, &assets_dir);
        ctx.request_repaint();
    });
    match spawned {
        Ok(handle) => {
            app.design_ui.check.fonts = Some(handle);
            true
        }
        Err(error) => {
            eprintln!("check fonts: {error}");
            false
        }
    }
}

/// The families of `wanted` not tried yet, at most [`MAX_FAMILIES_PER_RUN`].
fn untried_jobs(tried: &HashSet<String>, wanted: Wanted, project_fonts: &[ProjectFont]) -> Vec<FontJob> {
    wanted
        .into_iter()
        .filter(|(key, _)| !tried.contains(key))
        .take(MAX_FAMILIES_PER_RUN)
        .map(|(_, (family, styles))| {
            let project_font = project_fonts.iter().find(|font| font.family.eq_ignore_ascii_case(&family)).cloned();
            FontJob { family, styles: styles.into_iter().collect(), project_font }
        })
        .collect()
}

/// Gives each family's files to text measurement (worker thread): the project's copies when it carries the styles,
/// else the installed faces. Nothing is downloaded: a family that isn't here stays missing, which is what the
/// check reports.
fn register_faces(jobs: &[FontJob], assets_dir: &std::path::Path) {
    for job in jobs {
        let carried = job.project_font.as_ref().filter(|font| fc_fonts::usage::carries(font, &job.styles));
        if let Some(font) = carried {
            for face in &font.faces {
                let path = fc_core::assets::asset_path(assets_dir, &face.asset);
                if let Ok(bytes) = std::fs::read(path) {
                    fc_core::text_metrics::register_face(bytes);
                }
            }
            continue;
        }
        for style in &job.styles {
            if let Some(face) = installed::face_file(&job.family, *style) {
                fc_core::text_metrics::register_face(face.bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests;
