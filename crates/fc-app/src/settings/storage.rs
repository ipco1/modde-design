//! Settings › Storage (pen `Gy3sM`): what the project folder takes on disk by kind (`Settings/StorageMeter`), the
//! cache with Clear cache (and its toast, pen `LCZli`), how long the trash keeps things, Empty trash behind a
//! `Settings/Confirm` (pen `yRoJz`), and the project folder.
//!
//! The sizes are measured on a worker (`storage_disk.rs`) when the page opens and again every
//! [`MEASURE_EVERY`] while it shows; the page draws a skeleton meter until the first answer.
//!
//! MCP parity: the trash rows change shared data through their commands: "Empty the trash after" is
//! `project_update` (`trash_retention_days`) and "Empty trash" is `trash_empty`, for the open board's project.
//! "Clear cache" and "Open folder" are UI-only: they act on this computer's cache folder and file manager, and no
//! shared data changes.

use super::rows::{self, Confirm, ConfirmAnswer};
use crate::app::FrankApp;
use crate::theme;
use crate::toast::{self, Toast};
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, Color32, Id, Rect, Sense, Ui, pos2, vec2};
use fc_core::Command;
use fc_core::project_info::{ProjectCommand, ProjectUpdate};
use fc_core::trash::{self, DEFAULT_RETENTION_DAYS, TrashCommand, TrashEmpty, Trashed};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[path = "storage_disk.rs"]
mod disk;
use disk::DiskUse;

/// A measurement this old is taken again while the page shows.
const MEASURE_EVERY: Duration = Duration::from_secs(10);
/// How often the page wakes up while a worker measures or clears.
const WORKER_TICK: Duration = Duration::from_millis(100);
/// Width of a select (pen: 160 px).
const SELECT_WIDTH: f32 = 160.0;
/// `Settings/StorageMeter`: 12 px above and below, 10 px between the head, the bar and the legend.
const METER_PADDING_Y: f32 = 12.0;
const METER_GAP: f32 = 10.0;
const METER_HEAD_HEIGHT: f32 = 16.0;
const METER_BAR_HEIGHT: f32 = 8.0;
const METER_SEGMENT_GAP: f32 = 2.0;
const METER_LEGEND_HEIGHT: f32 = 14.0;
const LEGEND_DOT: f32 = 8.0;
const LEGEND_DOT_GAP: f32 = 6.0;
const LEGEND_ITEM_GAP: f32 = 16.0;
/// Names the toast's "Open folder" action (`toast::take_clicked`).
const OPEN_CACHE_KEY: &str = "settings-open-cache";

/// The page's measurements and workers. UI state only, kept in egui's memory for the window.
// ponytail: in egui's memory because `SettingsState` (settings/mod.rs) has no field for it yet (request for the
// lead: move it there next to `updates`).
#[derive(Default)]
struct StorageState {
    measured: Option<(DiskUse, Instant)>,
    measuring: Option<JoinHandle<DiskUse>>,
    clearing: Option<JoinHandle<u64>>,
    /// The empty-trash question is open.
    is_confirming_empty: bool,
}

type SharedState = Arc<Mutex<StorageState>>;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let memory_id = Id::unique("fc-settings-storage");
    let shared = ui.ctx().data_mut(|data| data.get_temp_mut_or_default::<SharedState>(memory_id).clone());
    let Ok(mut state) = shared.lock() else { return };
    poll_workers(app, ui.ctx(), &mut state);
    let cache = cache_folder();

    rows::section_title(ui, "This project");
    let measured = state.measured.map(|(disk_use, _)| disk_use);
    meter(ui, measured.as_ref());
    rows::divider(ui);
    cache_row(app, ui, &mut state, measured.as_ref(), cache.as_ref());
    let project = app.ws.project_of(app.current);
    retention_row(app, ui, project);
    trash_row(app, ui, &mut state, project);
    project_folder_row(app, ui);
    if toast::take_clicked(ui.ctx(), OPEN_CACHE_KEY)
        && let Some(cache) = &cache
    {
        super::show_in_file_manager(cache);
    }
}

/// The cache folder Clear cache empties. Tests use their own, so they never touch the user's cache.
pub(super) fn cache_folder() -> Option<PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("fc-settings-test-cache-{}", std::process::id())));
    }
    fc_fonts::cache::cache_dir()
}

/// Picks up finished workers, and starts a measurement when there is none or it is old.
fn poll_workers(app: &FrankApp, ctx: &egui::Context, state: &mut StorageState) {
    if state.measuring.as_ref().is_some_and(JoinHandle::is_finished)
        && let Some(worker) = state.measuring.take()
    {
        // A worker that panicked measured nothing; the next measurement tries again.
        if let Ok(disk_use) = worker.join() {
            state.measured = Some((disk_use, Instant::now()));
        }
    }
    if state.clearing.as_ref().is_some_and(JoinHandle::is_finished)
        && let Some(worker) = state.clearing.take()
    {
        let freed = worker.join().unwrap_or(0);
        let message = format!("Cache cleared · {} freed", disk::size_label(freed));
        toast::push(ctx, Toast::success(message).with_action("Open folder", OPEN_CACHE_KEY));
        state.measured = None;
    }
    let is_stale = state.measured.as_ref().is_none_or(|(_, at)| at.elapsed() >= MEASURE_EVERY);
    if is_stale && state.measuring.is_none() && state.clearing.is_none() {
        let root = app.root.clone();
        let cache = cache_folder();
        let spawned = std::thread::Builder::new()
            .name("fc-storage-measure".to_owned())
            .spawn(move || disk::measure(&root, cache.as_deref()));
        state.measuring = spawned.ok();
    }
    if state.measuring.is_some() || state.clearing.is_some() {
        ctx.request_repaint_after(WORKER_TICK);
    }
}

/// `Settings/StorageMeter`: "This project uses 2.4 GB" and the free space, a bar by kind, the legend. A skeleton
/// until the first measurement; "The disk is almost full" in red under [`disk::ALMOST_FULL_BYTES`] free.
fn meter(ui: &mut Ui, measured: Option<&DiskUse>) {
    let width = ui.available_width();
    let height = 2.0 * METER_PADDING_Y + METER_HEAD_HEIGHT + METER_BAR_HEIGHT + METER_LEGEND_HEIGHT + 2.0 * METER_GAP;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let head = Rect::from_min_size(rect.min + vec2(0.0, METER_PADDING_Y), vec2(width, METER_HEAD_HEIGHT));
    let bar = Rect::from_min_size(pos2(rect.left(), head.bottom() + METER_GAP), vec2(width, METER_BAR_HEIGHT));
    let legend = Rect::from_min_size(pos2(rect.left(), bar.bottom() + METER_GAP), vec2(width, METER_LEGEND_HEIGHT));
    let painter = ui.painter();
    let Some(disk_use) = measured else {
        widgets::paint_skeleton(painter, head.with_max_x(head.left() + width * 0.4), theme::RADIUS_SM);
        widgets::paint_skeleton(painter, bar, theme::RADIUS_SM);
        widgets::paint_skeleton(painter, legend.with_max_x(legend.left() + width * 0.6), theme::RADIUS_SM);
        return;
    };
    let is_almost_full = disk_use.free.is_some_and(|free| free < disk::ALMOST_FULL_BYTES);
    let (title, title_color) = if is_almost_full {
        ("The disk is almost full".to_owned(), theme::danger())
    } else {
        (format!("This project uses {}", disk::size_label(disk_use.total())), theme::text_primary())
    };
    let title_pos = pos2(head.left(), head.center().y);
    painter.text(title_pos, egui::Align2::LEFT_CENTER, title, theme::medium(theme::UI_SM), title_color);
    if let Some(free) = disk_use.free {
        let free_text = format!("{} free", disk::size_label(free));
        let font = theme::regular(theme::UI_XS);
        painter.text(head.right_center(), egui::Align2::RIGHT_CENTER, free_text, font, theme::text_secondary());
    }
    let kinds = kinds(disk_use);
    paint_bar(painter, bar, &kinds, disk_use.total());
    paint_legend(painter, legend, &kinds);
}

/// One kind in the meter: its legend label, size and colour.
struct Kind {
    label: &'static str,
    bytes: u64,
    color: Color32,
}

fn kinds(disk_use: &DiskUse) -> [Kind; 4] {
    [
        Kind { label: "Media", bytes: disk_use.media, color: theme::accent() },
        // ponytail: the pen's `text-color/purple` has no token in theme.rs yet; the component purple stands in
        // (request for the lead: a `text_color_purple` token, #7440D0 light, #B794FF dark).
        Kind { label: "Cache and thumbnails", bytes: disk_use.cache, color: theme::selection_component() },
        Kind { label: "Fonts", bytes: disk_use.fonts, color: theme::palette().icon_banner_warning },
        Kind { label: "Other", bytes: disk_use.other, color: theme::text_tertiary() },
    ]
}

/// The bar: one segment per kind, as wide as its share of `total`, 2 px apart, on the `bg/pressed` rail.
// ponytail: the pen leaves part of the rail empty without saying what it stands for; here the kinds fill it.
fn paint_bar(painter: &egui::Painter, bar: Rect, kinds: &[Kind], total: u64) {
    let radius = METER_BAR_HEIGHT / 2.0;
    painter.rect_filled(bar, radius, theme::bg_pressed());
    if total == 0 {
        return;
    }
    let shown: Vec<&Kind> = kinds.iter().filter(|kind| kind.bytes > 0).collect();
    let gaps = METER_SEGMENT_GAP * shown.len().saturating_sub(1) as f32;
    let room = (bar.width() - gaps).max(0.0);
    let clipped = painter.with_clip_rect(bar);
    let mut left = bar.left();
    for (index, kind) in shown.iter().enumerate() {
        let width = room * kind.bytes as f32 / total as f32;
        let segment = Rect::from_min_size(pos2(left, bar.top()), vec2(width, METER_BAR_HEIGHT));
        // Only the bar's two ends are round, as the pen's rail clips its segments.
        let corner = egui::CornerRadius {
            nw: if index == 0 { radius as u8 } else { 0 },
            sw: if index == 0 { radius as u8 } else { 0 },
            ne: if index + 1 == shown.len() { radius as u8 } else { 0 },
            se: if index + 1 == shown.len() { radius as u8 } else { 0 },
        };
        clipped.rect_filled(segment, corner, kind.color);
        left = segment.right() + METER_SEGMENT_GAP;
    }
}

fn paint_legend(painter: &egui::Painter, legend: Rect, kinds: &[Kind]) {
    let font = theme::regular(theme::UI_XS);
    let mut left = legend.left();
    for kind in kinds {
        let dot = pos2(left + LEGEND_DOT / 2.0, legend.center().y);
        painter.circle_filled(dot, LEGEND_DOT / 2.0, kind.color);
        let label = format!("{} {}", kind.label, disk::size_label(kind.bytes));
        let text_pos = pos2(left + LEGEND_DOT + LEGEND_DOT_GAP, legend.center().y);
        let text = painter.text(text_pos, egui::Align2::LEFT_CENTER, label, font.clone(), theme::text_secondary());
        left = text.right() + LEGEND_ITEM_GAP;
    }
}

/// "Cache and thumbnails" with what clearing frees, and Clear cache.
fn cache_row(
    app: &mut FrankApp,
    ui: &mut Ui,
    state: &mut StorageState,
    measured: Option<&DiskUse>,
    cache: Option<&PathBuf>,
) {
    let description = match (measured, &state.clearing) {
        (_, Some(_)) => "Clearing…".to_owned(),
        (Some(disk_use), None) => {
            format!("Rebuilt when needed. Clearing it frees {}.", disk::size_label(disk_use.cache))
        }
        (None, None) => "Rebuilt when needed.".to_owned(),
    };
    let can_clear = cache.is_some() && state.clearing.is_none();
    let mut is_clicked = false;
    rows::row(ui, "Cache and thumbnails", &description, |ui| {
        let button = ui.add_enabled_ui(can_clear, |ui| {
            widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Clear cache")
        });
        is_clicked = button.inner.clicked();
    });
    if !is_clicked {
        return;
    }
    let Some(cache) = cache.cloned() else { return };
    let spawned = std::thread::Builder::new().name("fc-storage-clear".to_owned()).spawn(move || disk::clear(&cache));
    match spawned {
        Ok(worker) => state.clearing = Some(worker),
        Err(error) => app.status = format!("Could not clear the cache: {error}"),
    }
}

/// "Empty the trash after": the open board's project's retention (`project_update`).
fn retention_row(app: &mut FrankApp, ui: &mut Ui, project: fc_core::BoardId) {
    let retention = app.ws.project_info(project).trash_retention_days.unwrap_or(DEFAULT_RETENTION_DAYS);
    let labels = crate::trash::RETENTION_CHOICES.map(crate::trash::days_label);
    let mut options: Vec<SelectOption<'_, u32>> = crate::trash::RETENTION_CHOICES
        .iter()
        .zip(&labels)
        .map(|(days, label)| SelectOption { value: *days, label })
        .collect();
    // A retention set over MCP that isn't one of the steps still shows as itself.
    let custom = crate::trash::days_label(retention);
    if !crate::trash::RETENTION_CHOICES.contains(&retention) {
        options.push(SelectOption { value: retention, label: &custom });
    }
    let mut days = retention;
    let mut is_changed = false;
    rows::row(ui, "Empty the trash after", "", |ui| {
        is_changed = widgets::select(ui, "fc-settings-retention", &mut days, &options, SELECT_WIDTH).changed();
    });
    if is_changed {
        let update = ProjectUpdate { project, trash_retention_days: Some(days), ..Default::default() };
        if let Err(error) = app.dispatch(Command::Project(ProjectCommand::Update(update))) {
            app.status = error.to_string();
        }
    }
}

/// "Trash" with how many things it holds, and Empty trash behind the danger confirmation.
// ponytail: the pen also shows the trash's size ("84 MB"); emptying the trash doesn't delete files from `assets/`
// (nothing collects unused assets yet), so a size here would promise space that isn't freed.
fn trash_row(app: &mut FrankApp, ui: &mut Ui, state: &mut StorageState, project: fc_core::BoardId) {
    let count = trashed_items(app, project);
    let description = match count {
        0 => "The trash is empty.".to_owned(),
        1 => "1 item".to_owned(),
        count => format!("{count} items"),
    };
    rows::row(ui, "Trash", &description, |ui| {
        let button = ui.add_enabled_ui(count > 0, |ui| {
            widgets::button(ui, ButtonKind::Danger, ButtonSize::Small, None, "Empty trash")
        });
        if button.inner.clicked() {
            state.is_confirming_empty = true;
        }
    });
    if !state.is_confirming_empty {
        return;
    }
    let body = match count {
        1 => "1 item is deleted for good. This can't be undone.".to_owned(),
        count => format!("{count} items are deleted for good. This can't be undone."),
    };
    let question = Confirm { title: "Empty the trash?", body: &body, confirm_label: "Empty trash", is_danger: true };
    match rows::confirm(ui.ctx(), "empty-trash", &question) {
        None => {}
        Some(ConfirmAnswer::Cancelled) => state.is_confirming_empty = false,
        Some(ConfirmAnswer::Confirmed) => {
            state.is_confirming_empty = false;
            let empty = TrashEmpty { project: Some(project), deleted_by: None };
            if let Err(error) = app.dispatch(Command::Trash(TrashCommand::Empty(empty))) {
                app.status = error.to_string();
            }
        }
    }
}

/// Items in `project`'s trash: every item of a deletion (a wall with its cards counts each), a project as one.
fn trashed_items(app: &FrankApp, project: fc_core::BoardId) -> usize {
    let args = trash::TrashListArgs { project: Some(project), deleted_by: None };
    let entries: std::collections::HashSet<_> = trash::list(&app.ws, &args).into_iter().map(|row| row.entry).collect();
    app.ws
        .trash
        .iter()
        .filter(|entry| entries.contains(&entry.id))
        .map(|entry| match &entry.content {
            Trashed::Items(items) => items.items.len(),
            Trashed::Project(_) => 1,
        })
        .sum()
}

/// The project folder's path, and Open folder.
fn project_folder_row(app: &FrankApp, ui: &mut Ui) {
    let folder = app.root.display().to_string();
    rows::row(ui, "Project folder", &folder, |ui| {
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Open folder").clicked() {
            super::show_in_file_manager(&app.root);
        }
    });
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;
