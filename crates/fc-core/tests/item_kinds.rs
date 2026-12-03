//! Every item kind of DR5 can be created with full data through `item_create`, and survives a
//! JSON round trip of the workspace.

use fc_core::author::{Author, Stamp};
use fc_core::command::{self, Command, ItemCreate};
use fc_core::ids::{ColorId, FontId, PersonId};
use fc_core::kinds::*;
use fc_core::project_info::{FontSource, ProjectColorCreate, ProjectCommand, ProjectFontCreate};
use fc_core::{BoardId, ItemKind, MediaKind, Rgba, Workspace, v2};

fn user() -> Stamp {
    Stamp::new(Author::User, 1_700_000_000_000)
}

fn run(ws: &mut Workspace, cmd: Command) -> command::Outcome {
    command::apply(ws, &cmd, &user()).unwrap_or_else(|e| panic!("{cmd:?}: {e}"))
}

fn create(board: BoardId, kind: ItemKind) -> Command {
    Command::ItemCreate(ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None })
}

fn setup() -> (Workspace, BoardId, ColorId, FontId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let color_create = ProjectColorCreate { project: board, hex: "#7C3AED".into(), name: None, is_in_palette: true };
    let color = run(&mut ws, Command::Project(ProjectCommand::ColorCreate(color_create))).colors[0];
    let font_create = ProjectFontCreate { project: board, family: "Inter".into(), source: FontSource::System, weights: vec![] };
    let font = run(&mut ws, Command::Project(ProjectCommand::FontCreate(font_create))).fonts[0];
    (ws, board, color, font)
}

/// One of every new kind, with every field the spec lists.
fn every_kind(color: ColorId, font: FontId) -> Vec<ItemKind> {
    let stroke_point = |x, y| StrokePoint { x, y, pressure: 0.5 };
    vec![
        ItemKind::Page(Page { title: "Plot".into(), content: "# Act I\n\nThe **manor**.".into(), shows_preview: true, ..Default::default() }),
        ItemKind::Bookmark(Bookmark::of_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ")),
        ItemKind::Map(Place {
            url: "https://maps.example.com/?q=manor".into(),
            name: "The manor".into(),
            address: "1 Hill Road".into(),
            location: Some(GeoPoint { latitude: 51.5, longitude: -0.12 }),
            view: Some("map.png".into()),
        }),
        ItemKind::File(Attachment { asset: None, file_name: "script.pdf".into(), size_bytes: 0, preview_page: 0 }),
        ItemKind::ImageStack(ImageStack {
            images: vec![StackImage {
                asset: "a.png".into(),
                media: MediaKind::Image,
                size: v2(100.0, 80.0),
                name: "a.png".into(),
                caption: String::new(),
                image: None,
                origin: None,
            }],
        }),
        ItemKind::Swatch(Swatch { color, format: ColorFormat::Rgb, style: SwatchStyle::Chip }),
        ItemKind::Font(FontSample { font, sample: "Boo".into(), weights: Vec::new() }),
        ItemKind::Todo(TodoList {
            title: "Props".into(),
            tasks: vec![Task {
                text: "Candles".into(),
                due_date: Some("2026-10-31".into()),
                assignees: vec![PersonId::LOCAL],
                ..Default::default()
            }],
        }),
        ItemKind::Table(Table {
            title: "Shots".into(),
            columns: vec![TableColumn {
                id: Default::default(),
                name: "Status".into(),
                kind: ColumnKind::Status,
                width: 120.0,
                options: vec![ChoiceOption { name: "Done".into(), color: None }],
                align: Default::default(),
                currency: Some("EUR".into()),
            }],
            rows: vec![TableRow::default()],
            merges: Vec::new(),
            filters: Vec::new(),
            region: Some(Region::EsMx),
        }),
        ItemKind::Kanban(Kanban {
            title: "Production".into(),
            columns: vec![KanbanColumn { id: Default::default(), name: "To do".into(), color: None }],
            tickets: vec![Ticket { column: Default::default(), title: "Cast".into(), ..Default::default() }],
        }),
        ItemKind::Drawing(Drawing {
            strokes: vec![Stroke {
                points: vec![stroke_point(0.0, 0.0), stroke_point(10.0, 5.0)],
                tool: StrokeTool::Highlighter,
                color: Rgba::rgb(250, 204, 21),
                width: 6.0,
            }],
            attached_to: None,
            has_frame: false,
        }),
        ItemKind::Comment(CommentThread {
            messages: vec![Comment { text: "Too bright?".into(), ..Default::default() }],
            is_resolved: false,
            anchor: None,
        }),
        ItemKind::Audio(Audio {
            asset: None,
            url: Some("https://example.com/howl.mp3".into()),
            title: "Howl".into(),
            cover: None,
            loop_region: Some(LoopRegion { start_ms: 1_000, end_ms: 4_000 }),
        }),
    ]
}

#[test]
fn every_kind_is_created_with_full_data_and_round_trips_through_json() {
    let (mut ws, board, color, font) = setup();
    let kinds = every_kind(color, font);
    let mut ids = Vec::new();
    for kind in &kinds {
        ids.push(run(&mut ws, create(board, kind.clone())).items[0]);
    }
    let reloaded = Workspace::from_json(&ws.to_json()).unwrap();
    assert_eq!(reloaded, ws);
    let doc = &reloaded.board(board).unwrap().doc;
    for (id, kind) in ids.iter().zip(&kinds) {
        let item = doc.item(*id).unwrap();
        assert_eq!(std::mem::discriminant(&item.kind), std::mem::discriminant(kind), "{}", kind.label());
        assert_eq!(item.created, Some(user()), "{} is stamped", kind.label());
    }
}

#[test]
fn creating_fills_in_ids_signatures_and_derived_fields() {
    let (mut ws, board, color, font) = setup();
    let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 42);
    let mut created = Vec::new();
    for kind in every_kind(color, font) {
        let out = command::apply(&mut ws, &create(board, kind), &agent).unwrap();
        created.push(out.items[0]);
    }
    let doc = &ws.board(board).unwrap().doc;
    let kind_of = |index: usize| &doc.item(created[index]).unwrap().kind;
    let ItemKind::Bookmark(bookmark) = kind_of(1) else { panic!() };
    assert_eq!(bookmark.domain, "youtube.com");
    assert_eq!(bookmark.embed.as_ref().map(|e| e.provider), Some(EmbedProvider::Youtube));
    let ItemKind::Todo(list) = kind_of(7) else { panic!() };
    assert_ne!(list.tasks[0].id.0, 0);
    let ItemKind::Kanban(kanban) = kind_of(9) else { panic!() };
    assert_eq!(kanban.tickets[0].column, kanban.columns[0].id, "a ticket names its column by position");
    let ItemKind::Comment(thread) = kind_of(11) else { panic!() };
    assert_eq!(thread.messages[0].posted, agent, "an agent can't post as someone else");
}

#[test]
fn kinds_that_point_at_project_data_need_it_to_exist() {
    let (mut ws, board, _, _) = setup();
    let swatch = ItemKind::Swatch(Swatch { color: ColorId(999), format: ColorFormat::Hex, style: SwatchStyle::Classic });
    assert!(command::apply(&mut ws, &create(board, swatch), &user()).unwrap_err().0.contains("project_color_create"));
    let font = ItemKind::Font(FontSample { font: FontId(999), sample: String::new(), weights: Vec::new() });
    assert!(command::apply(&mut ws, &create(board, font), &user()).is_err());
    let todo = ItemKind::Todo(TodoList {
        title: String::new(),
        tasks: vec![Task { assignees: vec![PersonId(77)], ..Default::default() }],
    });
    assert!(command::apply(&mut ws, &create(board, todo), &user()).unwrap_err().0.contains("person 77"));
}

#[test]
fn bad_kind_data_is_refused_on_create() {
    let (mut ws, board, _, _) = setup();
    let mut bookmark = Bookmark::of_url("https://example.com");
    bookmark.url = "file:///etc/passwd".into();
    assert!(command::apply(&mut ws, &create(board, ItemKind::Bookmark(bookmark)), &user()).is_err());
    let empty_stack = ItemKind::ImageStack(ImageStack { images: Vec::new() });
    assert!(command::apply(&mut ws, &create(board, empty_stack), &user()).is_err());
    assert!(ws.board(board).unwrap().doc.items.is_empty());
}

#[test]
fn kind_commands_reach_their_kind_and_refuse_other_kinds() {
    let (mut ws, board, color, _) = setup();
    let todo = run(&mut ws, create(board, ItemKind::Todo(TodoList::default()))).items[0];
    let add = TodoCommand::TaskAdd(todo::TodoTaskAdd { board, item: todo, text: "Fog machine".into(), ..Default::default() });
    let task = run(&mut ws, Command::Todo(add)).parts[0];
    assert_ne!(task, 0);
    let swatch_update = swatch::SwatchUpdate { board, item: todo, color: Some(color), ..Default::default() };
    let error = command::apply(&mut ws, &Command::Swatch(SwatchCommand::Update(swatch_update)), &user()).unwrap_err();
    assert!(error.0.contains("not a swatch"), "{error}");
}

#[test]
fn kind_commands_serialize_as_type_and_op() {
    let add = TodoCommand::TaskAdd(todo::TodoTaskAdd { board: 1, item: 2, text: "x".into(), ..Default::default() });
    let json = serde_json::to_value(Command::Todo(add.clone())).unwrap();
    assert_eq!((json["type"].as_str(), json["op"].as_str()), (Some("todo"), Some("task_add")));
    assert_eq!(serde_json::from_value::<Command>(json).unwrap(), Command::Todo(add));
}
