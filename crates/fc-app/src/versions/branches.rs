//! The History window's Branches tab and the branch review window (Design, I6): make a branch of the open project,
//! see where each one stands against its main (changes on the branch, on main, conflicts), review the changes board
//! by board, update the branch from main, merge it back, settle conflicts with Keep main / Keep branch, rename,
//! archive and delete it. Every button sends one `Command::Branch` (`branch_*` tools); the rules live in
//! `fc_core::branch`.
// ponytail: the Branches tab and the review window are not in the Pencil kit; they reuse the History window's rows,
// the modal frame and the kit buttons. The branch rows are read on the UI thread, once per journal revision while
// the tab or the window is open; a worker would be the next step for a project with thousands of cards.

use super::{CONTROL_GAP, ago, list_area, two_line_row};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align2, RichText};
use fc_core::author::unix_ms_now;
use fc_core::branch::{
    self, BranchArchive, BranchCancel, BranchCommand, BranchCreate, BranchDelete, BranchListArgs, BranchMerge,
    BranchRename, BranchResolve, BranchReview, BranchState, BranchSummary, BranchUpdate, ChangeKind, ChangeRow,
    Choice, Op, Resolution,
};
use fc_core::{BoardId, Command, Outcome};
use std::collections::BTreeMap;

/// Room for a branch row's five icon buttons.
const ROW_ACTIONS_WIDTH: f32 = 156.0;
/// Width of the review window's content, and the height its list scrolls in (points).
const REVIEW_WIDTH: f32 = 600.0;
const REVIEW_LIST_HEIGHT: f32 = 380.0;
/// One change in the review list, and the header of its board.
const CHANGE_ROW_HEIGHT: f32 = 30.0;
const BOARD_HEADER_HEIGHT: f32 = 30.0;
/// Room for a change's Keep main / Keep branch buttons, and for its "Branch: changed" tag.
const CHOICE_WIDTH: f32 = 188.0;
const TAG_WIDTH: f32 = 164.0;
const FOOTER_GAP: f32 = 8.0;

/// What the Branches tab and the review window remember between frames.
#[derive(Default)]
pub struct BranchesUi {
    name_draft: String,
    /// The branch being renamed and the name typed so far.
    renaming: Option<(BoardId, String)>,
    /// The branch the review window shows; `None`: the window is closed.
    review: Option<BoardId>,
    /// Conflicts chosen in the window before a merge or update was started, by unit id.
    draft: BTreeMap<String, Choice>,
    /// The branches of a project, and the journal revision they were read at.
    list: Option<(u64, BoardId, Vec<BranchSummary>)>,
    /// The review of a branch, and the journal revision it was read at.
    detail: Option<(u64, BoardId, BranchReview)>,
}

/// What the user did this frame.
enum Do {
    Create(String),
    Open(BoardId),
    Review(BoardId),
    CloseReview,
    Update(BoardId),
    Merge(BoardId),
    /// A conflict's choice, in the review window.
    Choose { branch: BoardId, unit: String, keep: Choice },
    Cancel(BoardId),
    Rename(BoardId, String),
    Archive(BoardId, bool),
    Delete(BoardId),
}

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).font(theme::regular(theme::UI_SM))
}

/// The project the tab is about: the open project, or its main when it is a branch.
fn main_of(app: &FrankApp) -> BoardId {
    let project = app.ws.project_of(app.current);
    app.ws.board(project).and_then(|board| board.branch.as_ref()).map_or(project, |link| link.main)
}

// ------------------------------------------------------------------ the tab

pub(super) fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    let mut actions = Vec::new();
    let main = main_of(app);
    new_row(app, ui, main, &mut actions);
    ui.add_space(CONTROL_GAP);
    let rows = listed(app, main);
    if rows.is_empty() {
        let text = "A branch is a copy of this project to try something on. Review it against the project, then merge it back.";
        widgets::empty_state(ui, Icon::Copy, "No branches yet", text, "");
    } else {
        let now_ms = unix_ms_now();
        let renaming = &mut app.versions_ui.branches.renaming;
        list_area(ui, "fc-branches-list", |ui| {
            for row in &rows {
                branch_row(ui, row, now_ms, renaming, &mut actions);
            }
        });
    }
    for action in actions {
        run(app, action);
    }
}

/// The branches of `main`, read again when the journal moved.
fn listed(app: &mut FrankApp, main: BoardId) -> Vec<BranchSummary> {
    let revision = app.journal.revision();
    let is_fresh = matches!(&app.versions_ui.branches.list, Some((at, project, _)) if *at == revision && *project == main);
    if !is_fresh {
        let args = BranchListArgs { project: Some(main) };
        let rows = app.read_workspace(|ws| branch::list(ws, &args));
        app.versions_ui.branches.list = Some((revision, main, rows));
    }
    app.versions_ui.branches.list.as_ref().map(|(_, _, rows)| rows.clone()).unwrap_or_default()
}

fn new_row(app: &mut FrankApp, ui: &mut egui::Ui, main: BoardId, actions: &mut Vec<Do>) {
    let main_name = app.ws.board(main).map(|board| board.name.clone()).unwrap_or_default();
    ui.add(egui::Label::new(small(format!("Branches of \u{201c}{main_name}\u{201d}")).color(theme::text_secondary())));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let name = app.versions_ui.branches.name_draft.trim().to_owned();
        let make = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let make = widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, Some(Icon::Plus), "New branch");
            let width = ui.available_width();
            let field = widgets::Input::new(&mut app.versions_ui.branches.name_draft).hint("Branch name").width(width);
            (make, field.id_salt("fc-branch-name").show(ui))
        });
        let (make, field) = make.inner;
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if make.clicked() || is_entered {
            actions.push(Do::Create(name));
        }
    });
}

fn state_label(state: BranchState) -> &'static str {
    match state {
        BranchState::Open => "Open",
        BranchState::Merged => "Merged",
        BranchState::Archived => "Archived",
    }
}

/// "3 on the branch · 1 on main · 1 conflict", or "In step with main".
fn changes_label(row: &BranchSummary) -> String {
    let ahead = row.ahead - row.conflicts;
    let behind = row.behind - row.conflicts;
    let counts = [
        (ahead, "on the branch"),
        (behind, "on main"),
    ];
    let mut parts: Vec<String> =
        counts.iter().filter(|(count, _)| *count > 0).map(|(count, place)| format!("{count} {place}")).collect();
    if row.conflicts > 0 {
        parts.push(format!("{} conflict{}", row.conflicts, if row.conflicts == 1 { "" } else { "s" }));
    }
    match (parts.is_empty(), row.held) {
        (true, None) => "In step with main".to_owned(),
        (true, Some(op)) => format!("{} held", op_noun(op)),
        (false, None) => parts.join(" \u{b7} "),
        (false, Some(op)) => format!("{} \u{b7} {} held", parts.join(" \u{b7} "), op_noun(op)),
    }
}

fn op_noun(op: Op) -> &'static str {
    match op {
        Op::Update => "Update",
        Op::Merge => "Merge",
    }
}

fn branch_row(
    ui: &mut egui::Ui,
    row: &BranchSummary,
    now_ms: u64,
    renaming: &mut Option<(BoardId, String)>,
    actions: &mut Vec<Do>,
) {
    let detail = format!("{} \u{b7} {} \u{b7} {}", state_label(row.state), changes_label(row), ago(row.created.at_ms, now_ms));
    let (response, mut buttons) = two_line_row(ui, &row.name, &detail, false, ROW_ACTIONS_WIDTH);
    // The row's buttons are laid out right to left: the first one is the rightmost.
    let small_button = IconButtonSize::Small;
    let delete = widgets::icon_button(&mut buttons, Icon::Trash, small_button, false, "Delete the branch (it goes to the trash)");
    let (archive_icon, archive_tip) = match row.state {
        BranchState::Archived => (Icon::ArrowsClockwise, "Restore the branch"),
        _ => (Icon::Tray, "Archive the branch: it can't be updated or merged until restored"),
    };
    let archive = widgets::icon_button(&mut buttons, archive_icon, small_button, false, archive_tip);
    let rename = widgets::icon_button(&mut buttons, Icon::PencilSimple, small_button, false, "Rename the branch");
    let open = widgets::icon_button(&mut buttons, Icon::ArrowSquareOut, small_button, false, "Open the branch");
    let review = widgets::icon_button(&mut buttons, Icon::Eye, small_button, false, "Review its changes");
    if delete.clicked() {
        actions.push(Do::Delete(row.branch));
    } else if archive.clicked() {
        actions.push(Do::Archive(row.branch, row.state != BranchState::Archived));
    } else if rename.clicked() {
        *renaming = Some((row.branch, row.name.clone()));
    } else if open.clicked() {
        actions.push(Do::Open(row.branch));
    } else if review.clicked() || response.clicked() {
        actions.push(Do::Review(row.branch));
    }
    rename_field(ui, row.branch, renaming, actions);
}

/// The inline name field under the row being renamed.
fn rename_field(ui: &mut egui::Ui, branch: BoardId, renaming: &mut Option<(BoardId, String)>, actions: &mut Vec<Do>) {
    let Some((_, draft)) = renaming.as_mut().filter(|(renamed, _)| *renamed == branch) else { return };
    let response = widgets::Input::new(draft).hint("Branch name").width(ui.available_width()).id_salt("fc-branch-rename").show(ui);
    let is_entered = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let is_escaped = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if is_entered && !draft.trim().is_empty() {
        let name = draft.trim().to_owned();
        actions.push(Do::Rename(branch, name));
    } else if is_escaped {
        *renaming = None;
    }
}

// ------------------------------------------------------------------ the review window

/// The review of `branch`, read again when the journal moved. `None` when the branch is gone.
fn detail(app: &mut FrankApp, branch: BoardId) -> Option<BranchReview> {
    let revision = app.journal.revision();
    let is_fresh = matches!(&app.versions_ui.branches.detail, Some((at, shown, _)) if *at == revision && *shown == branch);
    if !is_fresh {
        let review = app.read_workspace(|ws| branch::review(ws, branch)).ok()?;
        app.versions_ui.branches.detail = Some((revision, branch, review));
    }
    app.versions_ui.branches.detail.as_ref().map(|(_, _, review)| review.clone())
}

/// The review window, when a branch is under review. Called every frame, whether the History window is open or not.
pub(super) fn show_review(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(branch) = app.versions_ui.branches.review else { return };
    let Some(review) = detail(app, branch) else {
        app.versions_ui.branches.review = None;
        return;
    };
    let mut actions = Vec::new();
    let mut is_open = true;
    egui::Window::new("Review branch")
        .id(egui::Id::unique("fc-branch-review-window"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_width(REVIEW_WIDTH);
            let title = format!("Review \u{201c}{}\u{201d}", review.name);
            if widgets::modal_title_bar(ui, &title).clicked() {
                is_open = false;
            }
            review_body(app, ui, &review, &mut actions);
        });
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input() {
        is_open = false;
    }
    if !is_open {
        actions.push(Do::CloseReview);
    }
    for action in actions {
        run(app, action);
    }
}

fn review_body(app: &mut FrankApp, ui: &mut egui::Ui, review: &BranchReview, actions: &mut Vec<Do>) {
    let branch = review.branch;
    ui.spacing_mut().item_spacing.y = CONTROL_GAP;
    let summary = format!(
        "\u{201c}{}\u{201d} against \u{201c}{}\u{201d}: {} changed on the branch, {} on main, {} to settle.",
        review.name, review.main_name, review.ahead, review.behind, review.conflicts
    );
    ui.add(egui::Label::new(small(summary).color(theme::text_primary())).wrap());
    if review.comments > 0 {
        let threads = format!(
            "{} comment thread{} on the branch will come along with a merge.",
            review.comments,
            if review.comments == 1 { "" } else { "s" }
        );
        ui.add(egui::Label::new(small(threads).color(theme::text_secondary())).wrap());
    }
    if let Some(held) = &review.pending {
        let text = format!(
            "The {} is held: {} conflict{} still need a choice. Nothing has changed yet; Cancel leaves main and the branch as they are.",
            op_noun(held.op).to_lowercase(),
            held.missing,
            if held.missing == 1 { "" } else { "s" }
        );
        ui.add(egui::Label::new(small(text).color(theme::warning())).wrap());
    }
    if review.state == BranchState::Archived {
        ui.add(egui::Label::new(small("This branch is archived. Restore it to update or merge.").color(theme::warning())).wrap());
    }
    if review.rows.is_empty() {
        widgets::empty_state(ui, Icon::CheckCircle, "In step", "Nothing differs between the branch and main.", "");
    } else {
        change_list(app, ui, review, actions);
    }
    footer(ui, review, branch, actions);
}

/// The changes, under the board they are on.
fn change_list(app: &mut FrankApp, ui: &mut egui::Ui, review: &BranchReview, actions: &mut Vec<Do>) {
    let draft = &app.versions_ui.branches.draft;
    egui::ScrollArea::vertical().id_salt("fc-branch-review-rows").auto_shrink([false, true]).max_height(REVIEW_LIST_HEIGHT).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut last_board: Option<Option<BoardId>> = None;
            for row in &review.rows {
                if last_board != Some(row.board) {
                    last_board = Some(row.board);
                    let name = if row.board.is_some() { row.board_name.as_str() } else { "Project settings" };
                    board_header(ui, name);
                }
                let choice = row.keep.or_else(|| draft.get(&row.unit).copied());
                change_row(ui, review.branch, row, choice, actions);
            }
        },
    );
}

fn board_header(ui: &mut egui::Ui, name: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), BOARD_HEADER_HEIGHT), egui::Sense::hover());
    let font = theme::semibold(theme::UI_SM);
    ui.painter().text(egui::pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, name, font, theme::text_secondary());
}

fn kind_word(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "added",
        ChangeKind::Changed => "changed",
        ChangeKind::Removed => "removed",
    }
}

/// "Branch: changed", "Main: removed", "Both: changed / removed".
fn tag(row: &ChangeRow) -> String {
    match (row.main, row.branch) {
        (None, Some(branch)) => format!("Branch: {}", kind_word(branch)),
        (Some(main), None) => format!("Main: {}", kind_word(main)),
        (Some(main), Some(branch)) => format!("Branch {} \u{b7} main {}", kind_word(branch), kind_word(main)),
        (None, None) => String::new(),
    }
}

fn change_row(ui: &mut egui::Ui, branch: BoardId, row: &ChangeRow, choice: Option<Choice>, actions: &mut Vec<Do>) {
    let size = egui::vec2(ui.available_width(), CHANGE_ROW_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let controls_width = if row.is_conflict { CHOICE_WIDTH } else { TAG_WIDTH };
    let text_width = (rect.width() - controls_width - 8.0).max(0.0);
    let galley = crate::projects::truncated(ui, &row.label, theme::regular(theme::UI_SM), theme::text_primary(), text_width);
    let text_pos = egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(text_pos, galley, theme::text_primary());
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let mut controls = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    if !row.is_conflict {
        controls.label(small(tag(row)).color(theme::text_secondary()));
        return;
    }
    // Right to left: Keep branch is the rightmost, so the order on screen is Keep main, Keep branch.
    for (keep, label, tip) in [
        (Choice::Branch, "Keep branch", "Use the branch's version in both"),
        (Choice::Main, "Keep main", "Use main's version in both"),
    ] {
        let kind = if choice == Some(keep) { ButtonKind::Primary } else { ButtonKind::Secondary };
        let button = widgets::button(&mut controls, kind, ButtonSize::Small, None, label).tooltip(tip);
        if button.clicked() {
            actions.push(Do::Choose { branch, unit: row.unit.clone(), keep });
        }
    }
}

fn footer(ui: &mut egui::Ui, review: &BranchReview, branch: BoardId, actions: &mut Vec<Do>) {
    let is_archived = review.state == BranchState::Archived;
    let held = review.pending.as_ref().map(|held| held.op);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = FOOTER_GAP;
        let can_update = !is_archived && review.behind > 0 && held != Some(Op::Merge);
        let update = ui.add_enabled_ui(can_update, |ui| {
            widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::ArrowsClockwise), "Update from main")
        });
        if update.inner.tooltip("Bring what changed on main into the branch").clicked() {
            actions.push(Do::Update(branch));
        }
        let can_merge = !is_archived && (review.ahead > 0 || review.comments > 0) && held != Some(Op::Update);
        let merge = ui.add_enabled_ui(can_merge, |ui| {
            widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, Some(Icon::Check), "Merge into main")
        });
        if merge.inner.tooltip("Bring what changed on the branch into main. Conflicts are held until each is chosen").clicked() {
            actions.push(Do::Merge(branch));
        }
        if held.is_some() && widgets::button(ui, ButtonKind::Ghost, ButtonSize::Medium, Some(Icon::X), "Cancel").clicked() {
            actions.push(Do::Cancel(branch));
        }
        if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Medium, None, "Open branch").clicked() {
            actions.push(Do::Open(branch));
        }
        if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Medium, None, "Open main").clicked() {
            actions.push(Do::Open(review.main));
        }
    });
}

// ------------------------------------------------------------------ doing

fn send(app: &mut FrankApp, command: BranchCommand) -> Option<Outcome> {
    // On an error `dispatch` has already put the message on the status line.
    let outcome = app.dispatch(Command::Branch(command)).ok()?;
    if let Some(note) = outcome.notes.first() {
        app.status = note.clone();
    }
    Some(outcome)
}

fn resolutions(choices: impl IntoIterator<Item = (String, Choice)>) -> Vec<Resolution> {
    choices.into_iter().map(|(unit, keep)| Resolution { unit, keep }).collect()
}

fn run(app: &mut FrankApp, action: Do) {
    match action {
        Do::Create(name) => {
            let main = main_of(app);
            let name = Some(name).filter(|name| !name.is_empty());
            let Some(outcome) = send(app, BranchCommand::Create(BranchCreate { project: main, name })) else { return };
            app.versions_ui.branches.name_draft.clear();
            if let Some(branch) = outcome.boards.first().copied() {
                app.status = "Branch made. You are on it now; Branches in History brings you back".to_owned();
                app.open_board(branch);
            }
        }
        Do::Open(board) => app.open_board(board),
        Do::Review(branch) => {
            app.versions_ui.branches.review = Some(branch);
            app.versions_ui.branches.draft.clear();
        }
        Do::CloseReview => {
            app.versions_ui.branches.review = None;
            app.versions_ui.branches.draft.clear();
        }
        Do::Update(branch) => {
            let choices = resolutions(std::mem::take(&mut app.versions_ui.branches.draft));
            send(app, BranchCommand::Update(BranchUpdate { branch, choices }));
        }
        Do::Merge(branch) => {
            let choices = resolutions(std::mem::take(&mut app.versions_ui.branches.draft));
            send(app, BranchCommand::Merge(BranchMerge { branch, choices }));
        }
        Do::Choose { branch, unit, keep } => {
            let is_held = app.versions_ui.branches.detail.as_ref().is_some_and(|(_, _, review)| review.pending.is_some());
            if is_held {
                let choices = vec![Resolution { unit, keep }];
                send(app, BranchCommand::Resolve(BranchResolve { branch, choices }));
            } else {
                app.versions_ui.branches.draft.insert(unit, keep);
            }
        }
        Do::Cancel(branch) => {
            send(app, BranchCommand::Cancel(BranchCancel { branch }));
            app.versions_ui.branches.draft.clear();
        }
        Do::Rename(branch, name) => {
            app.versions_ui.branches.renaming = None;
            send(app, BranchCommand::Rename(BranchRename { branch, name }));
        }
        Do::Archive(branch, is_archived) => {
            send(app, BranchCommand::Archive(BranchArchive { branch, is_archived }));
        }
        Do::Delete(branch) => {
            if app.versions_ui.branches.review == Some(branch) {
                app.versions_ui.branches.review = None;
            }
            send(app, BranchCommand::Delete(BranchDelete { branch }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::author::Stamp;

    fn row(ahead: usize, behind: usize, conflicts: usize, held: Option<Op>) -> BranchSummary {
        BranchSummary {
            branch: 2,
            main: 1,
            name: "Night".into(),
            main_name: "Manor".into(),
            state: BranchState::Open,
            created: Stamp::default(),
            merged: None,
            ahead,
            behind,
            conflicts,
            held,
        }
    }

    #[test]
    fn the_row_says_where_the_branch_stands() {
        assert_eq!(changes_label(&row(0, 0, 0, None)), "In step with main");
        assert_eq!(changes_label(&row(3, 1, 0, None)), "3 on the branch \u{b7} 1 on main");
        // A conflict counts on both sides, so it is listed once and not in the two counts.
        assert_eq!(changes_label(&row(2, 2, 1, None)), "1 on the branch \u{b7} 1 on main \u{b7} 1 conflict");
        assert_eq!(changes_label(&row(1, 0, 0, Some(Op::Merge))), "1 on the branch \u{b7} Merge held");
    }

    #[test]
    fn a_change_is_tagged_by_the_side_that_made_it() {
        let row = |main, branch| ChangeRow {
            unit: "item:1:2".into(),
            board: Some(1),
            board_name: "Manor".into(),
            label: "Note".into(),
            main,
            branch,
            is_conflict: false,
            keep: None,
        };
        assert_eq!(tag(&row(None, Some(ChangeKind::Changed))), "Branch: changed");
        assert_eq!(tag(&row(Some(ChangeKind::Removed), None)), "Main: removed");
        assert_eq!(tag(&row(Some(ChangeKind::Removed), Some(ChangeKind::Changed))), "Branch changed \u{b7} main removed");
    }
}
