//! Home's rules: what its actions change (through commands where they change the model), its order and filter,
//! and that it takes the whole window while open.

use super::*;
use crate::app::FrankApp;
use std::path::PathBuf;

/// A throwaway project folder for one test.
fn temp_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc-home-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn changes_read_as_minutes_hours_days_then_the_date() {
    let now = 1_795_000_000_000;
    assert_eq!(changed_label(now - 5_000, now), "Just now");
    assert_eq!(changed_label(now - 5 * 60_000, now), "5 min ago");
    assert_eq!(changed_label(now - 3 * 3_600_000, now), "3 h ago");
    assert_eq!(changed_label(now - 2 * 86_400_000, now), "2 d ago");
    assert_eq!(changed_label(now + 1_000, now), "Just now", "a clock that went back isn't negative");
    assert_eq!(calendar_date(0), "Jan 1, 1970");
    // 2026-11-22 is day 20 779 since the epoch.
    assert_eq!(calendar_date(20_779), "Nov 22, 2026");
    assert_eq!(calendar_date(11_016), "Feb 29, 2000");
}

#[test]
fn sorting_twice_by_the_same_column_reverses_it() {
    let dir = temp_root("sort");
    let mut app = FrankApp::new(Some(dir.clone()));
    apply(&mut app, Action::SortBy(ProjectSort::Name));
    assert!(!app.dashboard_ui.is_descending);
    apply(&mut app, Action::SortBy(ProjectSort::Name));
    assert!(app.dashboard_ui.is_descending);
    apply(&mut app, Action::SortBy(ProjectSort::Changed));
    assert!(!app.dashboard_ui.is_descending && app.dashboard_ui.sort == ProjectSort::Changed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_order_menu_picks_a_column_and_direction_or_the_last_opened_first() {
    let dir = temp_root("order");
    let mut app = FrankApp::new(Some(dir.clone()));
    assert_eq!(current_order(&app.dashboard_ui), Some(HomeOrder::LastOpened), "Home starts with the last opened");
    apply(&mut app, Action::Order(HomeOrder::LastChange));
    let state = &app.dashboard_ui;
    assert!(state.sorts_by_column && state.sort == ProjectSort::Changed && state.is_descending, "newest change first");
    apply(&mut app, Action::SortBy(ProjectSort::Owner));
    assert_eq!(current_order(&app.dashboard_ui), None, "a column the menu doesn't list");
    apply(&mut app, Action::Order(HomeOrder::LastOpened));
    assert_eq!(current_order(&app.dashboard_ui), Some(HomeOrder::LastOpened));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_status_menu_and_the_kanban_drop_change_the_status_through_a_command() {
    let dir = temp_root("status");
    let mut app = FrankApp::new(Some(dir.clone()));
    let project = app.ws.projects[0];
    apply(&mut app, Action::SetStatus(project, ProjectStatus::Completed));
    assert_eq!(app.ws.project_info(project).status, ProjectStatus::Completed);
    app.undo();
    assert_ne!(app.ws.project_info(project).status, ProjectStatus::Completed, "it is an undo step");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_project_from_the_dialog_gets_its_description_and_status_in_one_undo_step() {
    let dir = temp_root("create");
    let mut app = FrankApp::new(Some(dir.clone()));
    app.commit_history();
    let before = app.ws.projects.len();
    let fields = dialog::Fields {
        name: "Crypt".into(),
        description: "Act III".into(),
        status: ProjectStatus::Backlog,
        cover: None,
        template: None,
    };
    let project = create_project(&mut app, fields).unwrap();
    assert_eq!(app.ws.project_info(project).description, "Act III");
    assert_eq!(app.ws.project_info(project).status, ProjectStatus::Backlog);
    app.commit_history();
    app.undo();
    assert_eq!(app.ws.projects.len(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_project_from_a_template_starts_with_the_template_s_cards() {
    let dir = temp_root("template");
    let mut app = FrankApp::new(Some(dir.clone()));
    let fields = dialog::Fields {
        name: "Mood".into(),
        description: String::new(),
        status: ProjectStatus::default(),
        cover: None,
        template: Some(TemplateRef::System(fc_core::templates::SystemTemplate::MoodBoard)),
    };
    let project = create_project(&mut app, fields).unwrap();
    let cards = crate::projects::View::of(&app).count(project);
    assert!(cards > 0, "the mood board template fills the root board");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_favourite_entry_adds_then_removes_the_project_through_a_command() {
    let dir = temp_root("favourite");
    let mut app = FrankApp::new(Some(dir.clone()));
    let project = app.ws.projects[0];
    apply(&mut app, Action::ToggleFavourite(project));
    assert_eq!(listing::favourite_projects(&app), vec![project]);
    apply(&mut app, Action::ToggleFavourite(project));
    assert!(listing::favourite_projects(&app).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn removing_from_recents_takes_the_project_off_home_s_recent_section() {
    let dir = temp_root("recents");
    let mut app = FrankApp::new(Some(dir.clone()));
    let ctx = egui::Context::default();
    let first = app.ws.projects[0];
    let created = app.dispatch(Command::ProjectCreate(ProjectCreate { name: "Attic".into() }));
    let attic = created.unwrap().boards[0];
    app.open_board(attic);
    resume::track(&mut app, &ctx);
    app.open_board(first);
    resume::track(&mut app, &ctx);
    let recent: Vec<BoardId> = listing::recent_projects(&app).iter().map(|(project, _)| *project).collect();
    assert_eq!(recent, vec![first, attic], "the most recently opened first");

    apply(&mut app, Action::RemoveFromRecents(first));

    let recent: Vec<BoardId> = listing::recent_projects(&app).iter().map(|(project, _)| *project).collect();
    assert_eq!(recent, vec![attic]);
    let listed: Vec<BoardId> = listing::take(&mut app).iter().map(|summary| summary.id).collect();
    assert_eq!(listed, vec![attic], "Recent lists only what is still recent");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn home_takes_the_whole_window_while_it_is_open() {
    let dir = temp_root("window");
    let mut app = FrankApp::new(Some(dir.clone()));
    assert!(!covers_window(&app));
    toggle(&mut app);
    assert!(covers_window(&app));
    apply(&mut app, Action::Close);
    assert!(!covers_window(&app));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_project_opens_an_empty_board_at_once_with_the_start_popup_until_it_is_closed() {
    let mut app = FrankApp::new(Some(temp_root("new-empty")));
    let projects_before = app.ws.projects.len();
    apply(&mut app, Action::NewProject);
    assert_eq!(app.ws.projects.len(), projects_before + 1);
    assert!(app.ws.projects.contains(&app.current), "the new project's board is open");
    assert!(app.doc.items.is_empty(), "no template was applied");
    assert!(!app.show_inspector, "the properties panel starts closed on a new project");
    let ctx = egui::Context::default();
    assert!(start::wants_start_popup(&app, &ctx));
    app.dashboard_ui.dismissed_starts.insert(app.current);
    assert!(!start::wants_start_popup(&app, &ctx));
}
