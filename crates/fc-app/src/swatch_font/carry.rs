//! Copies the fonts the open board uses into its project, so the project draws, renders and exports the same on any
//! computer: the families of its text labels, of the project's text styles and of its font cards.
//!
//! Each time the board changes ([`FrankApp::doc_revision`]), [`poll`] lists those families and the styles they use
//! (`fc_fonts::usage::families_used`). A family the project doesn't carry yet is fetched on a worker
//! (`fc_fonts::obtain::carry`: the installed files, or Google Fonts downloads) and copied into `assets/`; the frame
//! loop then dispatches `project_font_embed`, the same command as the MCP tool. Installed fonts whose licence bits
//! forbid copying are only named (`design_check` reports them on computers without them).
//!
//! A family is tried once per project per run: after a copy, a refusal or an error it is settled, so undoing the
//! copy doesn't start it again and a font that can't be had isn't fetched every frame.
// ponytail: "once per run" means a family undone and picked again isn't copied until the next start; a check of
// what the undo step was would let it copy again.

use crate::app::FrankApp;
use fc_core::command::Command;
use fc_core::project_info::ProjectCommand;
use fc_core::BoardId;
use fc_fonts::Style;
use fc_fonts::obtain::Carried;
use std::collections::HashSet;
use std::thread::JoinHandle;

/// Families fetched at the same time at most (one thread each).
const MAX_JOBS: usize = 2;

/// Copies in flight and what is settled.
#[derive(Default)]
pub struct CarryState {
    jobs: Vec<CarryJob>,
    /// The board and revision last looked at.
    checked: Option<(BoardId, u64)>,
    /// (project, lower-case family) pairs tried this run.
    settled: HashSet<(BoardId, String)>,
}

struct CarryJob {
    project: BoardId,
    family: String,
    worker: JoinHandle<Result<Carried, String>>,
}

/// Dispatches finished copies and starts new ones when the board changed. Called once per frame.
pub fn poll(app: &mut FrankApp, ctx: &eframe::egui::Context) {
    finish(app);
    let now = (app.current, app.doc_revision);
    let is_checked = app.swatch_font_ui.carry.checked == Some(now);
    // The coverage check of installed fonts needs the scan; it starts here and the next change looks again.
    if is_checked || super::fonts::system_families(ctx).is_none() {
        return;
    }
    if app.swatch_font_ui.carry.jobs.len() >= MAX_JOBS {
        return;
    }
    app.swatch_font_ui.carry.checked = Some(now);
    start_jobs(app);
}

fn start_jobs(app: &mut FrankApp) {
    let project = app.ws.project_of(app.current);
    let info = app.ws.project_info(project);
    let wanted = fc_fonts::usage::families_used(&app.doc.items, &info.text_styles, &info.fonts);
    for (key, (family, styles)) in wanted {
        let state = &app.swatch_font_ui.carry;
        if state.jobs.len() >= MAX_JOBS {
            // The rest waits for the next change of the board.
            app.swatch_font_ui.carry.checked = None;
            return;
        }
        let is_busy = state.jobs.iter().any(|job| job.project == project && job.family.eq_ignore_ascii_case(&key));
        if is_busy || state.settled.contains(&(project, key.clone())) {
            continue;
        }
        let styles: Vec<Style> = styles.into_iter().collect();
        let font = info.fonts.iter().find(|font| font.family.eq_ignore_ascii_case(&family));
        if font.is_some_and(|font| fc_fonts::usage::carries(font, &styles)) {
            continue;
        }
        let assets_dir = fc_core::project::assets_dir(&app.root);
        let name = family.clone();
        let builder = std::thread::Builder::new().name("fc-font-carry".to_owned());
        let spawned = builder.spawn(move || fc_fonts::obtain::carry(&assets_dir, project, &name, &styles));
        match spawned {
            Ok(worker) => app.swatch_font_ui.carry.jobs.push(CarryJob { project, family, worker }),
            Err(e) => app.status = format!("Could not copy the font {family}: {e}"),
        }
    }
}

/// Dispatches the copies that finished and settles their families.
fn finish(app: &mut FrankApp) {
    let jobs = std::mem::take(&mut app.swatch_font_ui.carry.jobs);
    let (finished, running): (Vec<_>, Vec<_>) = jobs.into_iter().partition(|job| job.worker.is_finished());
    app.swatch_font_ui.carry.jobs = running;
    for job in finished {
        app.swatch_font_ui.carry.settled.insert((job.project, job.family.to_lowercase()));
        let result = job.worker.join().unwrap_or_else(|_| Err("the font copy crashed".to_owned()));
        match result {
            Ok(Carried::Copied(embed)) if app.ws.board(job.project).is_some() => {
                if let Err(e) = app.dispatch(Command::Project(ProjectCommand::FontEmbed(embed))) {
                    app.status = format!("Could not keep the font {} in the project: {e}", job.family);
                }
            }
            // The project was deleted meanwhile: nothing to record.
            Ok(Carried::Copied(_)) => {}
            Ok(Carried::Named { .. }) => {}
            Err(reason) => app.status = format!("Font {}: {reason}", job.family),
        }
    }
}
