use super::query::{TemplateListArgs, list, read};
use super::*;
use crate::author::{Author, Stamp};
use crate::color::{Color16, ColorRef};
use crate::command::{Command, ItemCreate, Outcome, apply};
use crate::ids::{ColorId, LabelId, SyncGroupId};
use crate::kinds::{CommentThread, Swatch};
use crate::math::{V2, v2};
use crate::model::{Item, ItemKind};
use crate::project_info::{Label, ProjectColor};

fn user() -> Stamp {
    Stamp::new(Author::User, 1_000)
}

fn run(ws: &mut Workspace, cmd: TemplateCommand) -> Outcome {
    let cmd = Command::Template(cmd);
    apply(ws, &cmd, &user()).unwrap_or_else(|e| panic!("{cmd:?}: {e}"))
}

fn try_run(ws: &mut Workspace, cmd: TemplateCommand) -> Result<Outcome, crate::command::CommandError> {
    apply(ws, &Command::Template(cmd), &user())
}

fn note(ws: &mut Workspace, board: BoardId, text: &str, at: V2) -> Id {
    let create = ItemCreate {
        board,
        kind: ItemKind::Note { text: text.into() },
        pos: Some(at),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    apply(ws, &Command::ItemCreate(create), &user()).unwrap().items[0]
}

fn save(board: BoardId) -> TemplateCommand {
    TemplateCommand::Save(TemplateSave {
        board,
        name: None,
        description: String::new(),
        category: None,
        includes_sub_boards: true,
        marks_sample: false,
    })
}

fn apply_to(template: TemplateRef, board: BoardId, keeps_sample: bool) -> TemplateCommand {
    TemplateCommand::Apply(TemplateApply { template, board, at: None, keeps_sample })
}

fn items(ws: &Workspace, board: BoardId) -> &[Item] {
    &ws.board(board).unwrap().doc.items
}

/// "Manor" with a note, a comment card, a swatch of its colour "Blood", a labelled note and a sub-board "Cellar"
/// holding one note.
fn manor() -> (Workspace, BoardId, BoardId) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(600.0, 0.0)).unwrap();
    note(&mut ws, project, "fog", V2::ZERO);
    note(&mut ws, cellar, "jars", V2::ZERO);
    let color = ColorId(ws.alloc_id());
    let label = LabelId(ws.alloc_id());
    let info = ws.project_info_mut(project).unwrap();
    let blood = Color16::from_hex("#8a0303").unwrap();
    info.colors.push(ProjectColor { id: color, name: "Blood".into(), value: blood, is_in_palette: true });
    info.labels.push(Label { id: label, name: "Act I".into(), color: ColorRef::Project { color } });
    let doc = &mut ws.board_mut(project).unwrap().doc;
    doc.add_item(ItemKind::Comment(CommentThread::default()), v2(0.0, 300.0), v2(100.0, 100.0));
    let swatch = Swatch { color, format: Default::default(), style: Default::default() };
    doc.add_item(ItemKind::Swatch(swatch), v2(300.0, 0.0), v2(160.0, 200.0));
    let labelled = doc.add_item(ItemKind::Note { text: "act".into() }, v2(0.0, 600.0), v2(220.0, 120.0));
    doc.item_mut(labelled).unwrap().labels.push(label);
    (ws, project, cellar)
}

fn saved(ws: &mut Workspace, board: BoardId) -> TemplateRef {
    TemplateRef::User(run(ws, save(board)).templates[0])
}

#[test]
fn a_saved_template_copies_the_board_and_its_sub_boards_without_comment_cards() {
    let (mut ws, project, _) = manor();
    let template = saved(&mut ws, project);
    let TemplateRef::User(id) = template else { panic!() };
    let saved = ws.templates.get(id).unwrap();
    assert_eq!(saved.name, "Manor", "named after the board by default");
    let content = &saved.content.0;
    assert_eq!(content.boards.len(), 2);
    let root_kinds: Vec<&str> = content.boards[0].doc.items.iter().map(|item| item.kind.label()).collect();
    assert!(!root_kinds.contains(&"Comment"), "{root_kinds:?}");
    assert!(root_kinds.contains(&"Board"));
    assert_eq!(content.colors.len(), 1);
}

#[test]
fn saving_without_sub_boards_leaves_their_cards_out() {
    let (mut ws, project, _) = manor();
    let mut request = save(project);
    if let TemplateCommand::Save(save) = &mut request {
        save.includes_sub_boards = false;
    }
    let id = run(&mut ws, request).templates[0];
    let content = &ws.templates.get(id).unwrap().content.0;
    assert_eq!(content.boards.len(), 1);
    assert!(content.boards[0].doc.items.iter().all(|item| !matches!(item.kind, ItemKind::BoardRef { .. })));
}

#[test]
fn applying_to_another_project_makes_its_sub_boards_and_brings_colours_and_labels() {
    let (mut ws, project, _) = manor();
    let template = saved(&mut ws, project);
    let other = ws.add_project("Lighthouse");
    let outcome = run(&mut ws, apply_to(template, other, true));

    assert_eq!(outcome.boards.len(), 1, "the cellar's copy");
    let cellar_copy = outcome.boards[0];
    assert_eq!(ws.children(other), vec![cellar_copy]);
    assert_eq!(ws.board(cellar_copy).unwrap().name, "Cellar");
    assert_eq!(items(&ws, cellar_copy).len(), 1, "the cellar's note came along");
    let info = ws.project_info(other).clone();
    assert_eq!(info.colors.len(), 1);
    assert_eq!(outcome.colors, vec![info.colors[0].id]);
    assert_eq!(info.labels.len(), 1);
    assert_eq!(info.labels[0].color, ColorRef::Project { color: info.colors[0].id });
    let swatch = items(&ws, other).iter().find_map(|item| match &item.kind {
        ItemKind::Swatch(swatch) => Some(swatch.color),
        _ => None,
    });
    assert_eq!(swatch, Some(info.colors[0].id), "the swatch points at the new project's colour");
    let labelled = items(&ws, other).iter().find(|item| !item.labels.is_empty()).unwrap();
    assert_eq!(labelled.labels, vec![info.labels[0].id]);
    assert!(labelled.created.is_some(), "applied cards are stamped as new");
}

#[test]
fn applying_to_the_same_project_reuses_its_colours_and_labels() {
    let (mut ws, project, _) = manor();
    let template = saved(&mut ws, project);
    let empty = ws.add_child(project, "Copy", BoardKind::Board, v2(900.0, 0.0)).unwrap();
    let outcome = run(&mut ws, apply_to(template, empty, true));
    assert!(outcome.colors.is_empty());
    let info = ws.project_info(project);
    assert_eq!((info.colors.len(), info.labels.len()), (1, 1));
}

#[test]
fn on_an_empty_board_the_template_keeps_its_layout_and_settings_and_elsewhere_lands_beside_the_content() {
    let (mut ws, project, _) = manor();
    ws.board_mut(project).unwrap().settings.grid.size = 48.0;
    let template = saved(&mut ws, project);
    let empty = ws.add_project("Empty");
    let outcome = run(&mut ws, apply_to(template, empty, true));
    let first = items(&ws, empty).iter().find(|item| item.id == outcome.items[0]).unwrap();
    let original = items(&ws, project).iter().find(|item| item.kind.label() == first.kind.label()).unwrap();
    assert_eq!(first.transform.pos, original.transform.pos);
    assert_eq!(ws.board(empty).unwrap().settings.grid.size, 48.0);

    let busy = ws.add_project("Busy");
    note(&mut ws, busy, "already here", v2(-2000.0, 0.0));
    let outcome = run(&mut ws, apply_to(template, busy, true));
    let placed = items(&ws, busy).iter().find(|item| item.id == outcome.items[0]).unwrap();
    assert!(placed.transform.pos.x > -2000.0 + 110.0, "right of the existing note");
    assert_eq!(ws.board(busy).unwrap().settings.grid.size, BoardSettings::default().grid.size);
}

#[test]
fn applying_without_samples_leaves_out_sample_cards_and_the_cards_of_sample_walls() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Mood");
    let applied = run(&mut ws, apply_to(TemplateRef::System(SystemTemplate::MoodBoard), project, false));
    let content = system::content(SystemTemplate::MoodBoard);
    let expected = content.item_count() - content.sample_count();
    assert_eq!(applied.items.len(), expected);
    let texts: Vec<String> = items(&ws, project)
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Note { text } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|text| text.starts_with("Drop images")), "help texts stay");
    assert!(!texts.iter().any(|text| text == "Quiet"), "sample words go");
    assert!(ws.project_info(project).colors.len() == 4, "the palette's colours still join the project");
}

#[test]
fn the_sample_board_applies_with_its_sub_board_and_working_kanban_and_todo_parts() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let outcome = run(&mut ws, apply_to(TemplateRef::System(SystemTemplate::SampleBoard), project, true));
    assert_eq!(outcome.boards.len(), 1);
    assert_eq!(ws.board(outcome.boards[0]).unwrap().name, "Act II · The cellar");
    let plan = ws.add_project("Plan");
    run(&mut ws, apply_to(TemplateRef::System(SystemTemplate::ProjectPlan), plan, true));
    let kanban = items(&ws, plan).iter().find_map(|item| match &item.kind {
        ItemKind::Kanban(kanban) => Some(kanban.clone()),
        _ => None,
    });
    let kanban = kanban.expect("the plan has a kanban");
    assert!(kanban.columns.iter().all(|column| column.id.0 != 0), "columns got their ids");
    let column_ids: Vec<_> = kanban.columns.iter().map(|column| column.id).collect();
    assert!(kanban.tickets.iter().all(|ticket| column_ids.contains(&ticket.column)));
}

#[test]
fn every_system_template_applies_to_an_empty_board() {
    for template in SystemTemplate::ALL {
        let mut ws = Workspace::default();
        let project = ws.add_project("P");
        for keeps_sample in [true, false] {
            let board = ws.add_child(project, "B", BoardKind::Board, V2::ZERO).unwrap();
            let result = try_run(&mut ws, apply_to(TemplateRef::System(template), board, keeps_sample));
            assert!(result.is_ok(), "{template:?}: {result:?}");
        }
    }
}

#[test]
fn synced_copies_and_guides_get_fresh_groups_each_time() {
    let mut ws = Workspace::default();
    let project = ws.add_project("P");
    let first = note(&mut ws, project, "a", V2::ZERO);
    let second = note(&mut ws, project, "a", v2(300.0, 0.0));
    let group = SyncGroupId(ws.alloc_id());
    for item in &mut ws.board_mut(project).unwrap().doc.items {
        item.synced = Some(group);
    }
    let template = saved(&mut ws, project);
    let target = ws.add_project("Q");
    let outcome = run(&mut ws, apply_to(template, target, true));
    let groups: Vec<_> = items(&ws, target).iter().map(|item| item.synced).collect();
    assert_eq!(groups[0], groups[1]);
    assert_ne!(groups[0], Some(group));
    assert_eq!(outcome.items.len(), 2);
    assert!(items(&ws, project).iter().any(|item| item.id == first || item.id == second));

    let guide_board = ws.add_project("G");
    let guide = TemplateRef::System(SystemTemplate::ThreeActStory);
    run(&mut ws, apply_to(guide, guide_board, true));
    run(&mut ws, apply_to(guide, guide_board, true));
    let doc = &ws.board(guide_board).unwrap().doc;
    let guides = crate::kinds::guide::guides_on(doc);
    assert_eq!(guides.len(), 2, "two applications are two guides");
    assert_eq!(crate::kinds::guide::progress(doc, guides[0]).total, 5);
}

#[test]
fn applying_a_template_is_one_undo_step() {
    let mut ws = Workspace::default();
    let project = ws.add_project("P");
    let before = ws.clone();
    let mut journal = crate::journal::Journal::new(&ws);
    let cmd = Command::Template(apply_to(TemplateRef::System(SystemTemplate::SampleBoard), project, true));
    journal.apply(&mut ws, &cmd, &user(), crate::journal::TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    journal.undo(&mut ws);
    // Undo never rolls back id counters or the derived `changed` stamp (journal.rs); everything else is back.
    let board = &ws.board(project).unwrap();
    let board_before = &before.board(project).unwrap();
    assert!(board.doc.items.is_empty() && board.doc.links.is_empty() && board.doc.tray.is_empty());
    assert_eq!(board.project, board_before.project);
    assert_eq!(board.settings, board_before.settings);
    assert_eq!(ws.boards.len(), before.boards.len(), "the template's sub-boards are gone");
    assert_eq!(ws.templates, before.templates);
}

#[test]
fn a_saved_template_can_be_renamed_recategorised_and_deleted_and_system_ones_stay() {
    let (mut ws, project, _) = manor();
    let TemplateRef::User(id) = saved(&mut ws, project) else { panic!() };
    let update = TemplateUpdate {
        template: id,
        name: Some("Haunted house".into()),
        category: Some(TemplateCategory::Storyboards),
        ..Default::default()
    };
    run(&mut ws, TemplateCommand::Update(update));
    let found = ws.templates.get(id).unwrap();
    assert_eq!((found.name.as_str(), found.category), ("Haunted house", TemplateCategory::Storyboards));
    let blank = TemplateUpdate { template: id, name: Some("  ".into()), ..Default::default() };
    assert!(try_run(&mut ws, TemplateCommand::Update(blank)).is_err());
    run(&mut ws, TemplateCommand::Delete(TemplateDelete { template: id }));
    assert!(ws.templates.templates.is_empty());
    assert!(try_run(&mut ws, TemplateCommand::Delete(TemplateDelete { template: id })).is_err());
    let missing = apply_to(TemplateRef::User(id), project, true);
    assert!(try_run(&mut ws, missing).is_err(), "a deleted template can't be applied");
}

#[test]
fn the_suggestion_setting_is_on_by_default_and_saved_only_when_changed() {
    let mut ws = Workspace::default();
    assert!(ws.templates.suggests_templates);
    assert!(!ws.to_json().contains("templates"));
    run(&mut ws, TemplateCommand::SuggestionsSet(TemplateSuggestionsSet { is_on: false }));
    let loaded = Workspace::from_json(&ws.to_json()).unwrap();
    assert!(!loaded.templates.suggests_templates);
}

#[test]
fn saved_templates_survive_a_save_and_load() {
    let (mut ws, project, _) = manor();
    saved(&mut ws, project);
    let loaded = Workspace::from_json(&ws.to_json()).unwrap();
    assert_eq!(loaded.templates, ws.templates);
}

#[test]
fn the_library_filters_by_words_category_and_origin() {
    let (mut ws, project, _) = manor();
    saved(&mut ws, project);
    let all = list(&ws, &TemplateListArgs::default());
    assert_eq!(all.len(), SystemTemplate::ALL.len() + 1);
    let mine = list(&ws, &TemplateListArgs { origin: Some(TemplateOrigin::User), ..Default::default() });
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].boards, 2);
    let words = list(&ws, &TemplateListArgs { search: "BRIEF creative".into(), ..Default::default() });
    let found: Vec<TemplateRef> = words.iter().map(|found| found.template).collect();
    assert_eq!(found, vec![TemplateRef::System(SystemTemplate::CreativeBrief)]);
    let guides = list(&ws, &TemplateListArgs { category: Some(TemplateCategory::Guides), ..Default::default() });
    assert_eq!(guides.len(), 1);
    assert_eq!(guides[0].steps, 5);
}

#[test]
fn reading_a_guide_template_gives_every_step_with_its_back() {
    let ws = Workspace::default();
    let view = read(&ws, TemplateRef::System(SystemTemplate::ThreeActStory)).unwrap();
    let guide = &view.boards[0].guides[0];
    assert_eq!(guide.steps.len(), 5);
    assert_eq!(guide.current_step, Some(1));
    assert_eq!(guide.steps[0].front.title, "Setup");
    assert!(!guide.steps[0].back.why.is_empty());
}

#[test]
fn a_board_bigger_than_the_template_budget_is_refused() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Huge");
    let doc = &mut ws.board_mut(project).unwrap().doc;
    for _ in 0..=MAX_TEMPLATE_ITEMS {
        doc.add_item(ItemKind::Note { text: String::new() }, V2::ZERO, v2(10.0, 10.0));
    }
    assert!(try_run(&mut ws, save(project)).is_err());
}
