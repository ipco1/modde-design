//! Design spaces through the whole app frame, panels included: entering one (DR5.21.5: the first visit frames
//! everything in it, later visits come back to the camera the user left there) and its card on the Draft board
//! (DR5.21.3–4: the worker draws its picture, an edit marks it as updating, a space with nothing visible says empty).

use crate::app::FrankApp;
use crate::media::space_preview::Shown;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::kinds::frame::FrameCreate;
use fc_core::{BoardId, BoardKind, Command, Id, command, v2};

struct AppHarness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl AppHarness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-design-enter-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(project.boards[0]);
        let mut harness = AppHarness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        harness.frames(6);
        harness
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.time_secs += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                time: Some(self.time_secs),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
            output.textures_delta.clear();
        }
    }

    /// A design space on the open board with two screens far from the origin and from each other.
    fn space_with_far_screens(&mut self) -> (BoardId, [Id; 2]) {
        let create = command::BoardCreate {
            parent: self.app.current,
            name: "App screens".into(),
            kind: BoardKind::Design,
            at: Some(v2(0.0, 0.0)),
            wall: None,
            index: None,
        };
        let space = self.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
        let mut screens = [0; 2];
        for (screen, x) in screens.iter_mut().zip([4_000.0, 6_500.0]) {
            let frame = FrameCreate {
                board: space,
                pos: Some(v2(x, 3_000.0)),
                size: Some(v2(1_440.0, 1_024.0)),
                ..Default::default()
            };
            *screen = self.app.dispatch(Command::FrameCreate(frame)).unwrap().items[0];
        }
        (space, screens)
    }

    /// Puts the Draft board's view on its cards, at 100 %, so they are on screen and drawn.
    fn look_at_the_cards(&mut self) {
        self.app.canvas.cam.zoom = 1.0;
        self.app.canvas.cam.center_on(self.app.canvas.rect, v2(0.0, 0.0));
        self.frames(2);
    }

    /// Runs frames, giving the render thread real time, until `space`'s card shows `wanted` (or five seconds pass).
    fn wait_for_card(&mut self, space: BoardId, wanted: Shown) {
        for _ in 0..500 {
            if self.app.media.space_previews.shown(space) == wanted {
                return;
            }
            self.frames(2);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the card of space {space} shows {:?}, not {wanted:?}", self.app.media.space_previews.shown(space));
    }

    /// Whether `item` lies inside the canvas on screen.
    fn is_on_screen(&self, item: Id) -> bool {
        let bounds = self.app.doc.item(item).unwrap().transform.aabb();
        let canvas = &self.app.canvas;
        let min = canvas.cam.to_screen(canvas.rect, bounds.min);
        let max = canvas.cam.to_screen(canvas.rect, bounds.max);
        canvas.rect.contains(min) && canvas.rect.contains(max)
    }
}

#[test]
fn the_first_visit_frames_every_screen_and_the_next_comes_back_to_the_users_camera() {
    let mut harness = AppHarness::new("first-visit");
    let (space, screens) = harness.space_with_far_screens();
    super::open_design_space(&mut harness.app, space);
    harness.frames(4);
    assert_eq!(harness.app.current, space);
    for screen in screens {
        assert!(harness.is_on_screen(screen), "screen {screen} is framed on the first visit");
    }
    let zoom = harness.app.canvas.cam.zoom * 2.0;
    harness.app.canvas.set_zoom_centered(zoom);
    let left_there = harness.app.canvas.cam;
    super::back_to_draft(&mut harness.app);
    harness.frames(2);
    super::open_design_space(&mut harness.app, space);
    harness.frames(4);
    let camera = harness.app.canvas.cam;
    assert_eq!((camera.zoom, camera.offset), (left_there.zoom, left_there.offset), "the user's last camera there");
}

#[test]
fn the_first_visit_of_a_space_with_a_cover_goes_straight_to_the_cover() {
    let mut harness = AppHarness::new("cover");
    let (space, [first, cover]) = harness.space_with_far_screens();
    let update =
        fc_core::kinds::frame::FrameUpdate { board: space, item: cover, is_cover: Some(true), ..Default::default() };
    harness.app.dispatch(Command::Frame(fc_core::kinds::FrameCommand::Update(update))).unwrap();
    super::open_design_space(&mut harness.app, space);
    harness.frames(4);
    assert!(harness.is_on_screen(cover), "the cover is framed");
    assert!(!harness.is_on_screen(first), "not everything: the view went to the cover");
    assert_eq!(harness.app.sel.items, vec![cover], "first {first} cover {cover}");
}

#[test]
fn the_mode_switch_lists_the_spaces_when_the_board_has_none_or_several_cards() {
    let mut harness = AppHarness::new("space-list");
    let (space, _) = harness.space_with_far_screens();
    let draft = harness.app.current;
    let card = harness.app.doc.items.iter().find(|item| item.kind == fc_core::ItemKind::BoardRef { board: space });
    let card = card.unwrap().id;
    let remove = fc_core::space_card::BoardCardRemove { board: draft, items: vec![card] };
    harness.app.dispatch(Command::Board(fc_core::board::BoardCommand::CardRemove(remove))).unwrap();
    super::open_or_create_design_space(&mut harness.app);
    assert_eq!(harness.app.current, draft, "no space was opened or made");
    let list = &harness.app.design_ui.space_list;
    assert!(list.is_open());
    let row = super::space_list::SpaceRow { space, name: "App screens".into(), has_card: false };
    assert_eq!(list.rows(), [row], "the space whose card was removed, marked");
    harness.frames(2);
    assert!(harness.app.design_ui.space_list.is_open(), "the list stays until a pick, Escape or a click outside");
}

#[test]
fn picking_a_space_from_the_list_opened_by_motion_ends_in_motion_and_from_design_stays_in_design() {
    let mut harness = AppHarness::new("space-list-motion");
    let (space, _) = harness.space_with_far_screens();
    let draft = harness.app.current;
    let card = harness.app.doc.items.iter().find(|item| item.kind == fc_core::ItemKind::BoardRef { board: space });
    let card = card.unwrap().id;
    let remove = fc_core::space_card::BoardCardRemove { board: draft, items: vec![card] };
    harness.app.dispatch(Command::Board(fc_core::board::BoardCommand::CardRemove(remove))).unwrap();

    crate::motion::enter(&mut harness.app);
    assert_eq!(harness.app.current, draft, "Motion asks which space first");
    assert!(harness.app.design_ui.space_list.is_open());
    super::space_list::SpaceListState::pick_for_test(&mut harness.app, space);
    assert_eq!(harness.app.current, space);
    assert!(crate::motion::is_active(&harness.app), "the pick ended in Motion");

    harness.app.open_board(draft);
    crate::motion::leave(&mut harness.app);
    super::open_or_create_design_space(&mut harness.app);
    super::space_list::SpaceListState::pick_for_test(&mut harness.app, space);
    assert!(!crate::motion::is_active(&harness.app), "the Design switcher's pick stays in Design");
}

#[test]
fn the_mode_switch_opens_the_one_space_the_board_shows() {
    let mut harness = AppHarness::new("one-space");
    let (space, _) = harness.space_with_far_screens();
    super::open_or_create_design_space(&mut harness.app);
    assert_eq!(harness.app.current, space);
    assert!(!harness.app.design_ui.space_list.is_open());
}

#[test]
fn a_space_card_on_the_draft_board_gets_its_picture_and_shows_it_updating_after_an_edit() {
    let mut harness = AppHarness::new("card-picture");
    let (space, _) = harness.space_with_far_screens();
    harness.look_at_the_cards();
    harness.wait_for_card(space, Shown::Picture);

    // The space changes while its card is on screen: the picture stays, marked, until the space settles.
    let third = FrameCreate { board: space, pos: Some(v2(9_000.0, 3_000.0)), ..Default::default() };
    harness.app.dispatch(Command::FrameCreate(third)).unwrap();
    harness.frames(2);
    assert_eq!(harness.app.media.space_previews.shown(space), Shown::Updating);
}

#[test]
fn a_space_card_stays_a_picture_while_the_draft_board_around_it_changes() {
    let mut harness = AppHarness::new("card-steady");
    let (space, _) = harness.space_with_far_screens();
    harness.look_at_the_cards();
    harness.wait_for_card(space, Shown::Picture);
    let note = fc_core::command::ItemCreate {
        board: harness.app.current,
        kind: fc_core::ItemKind::Note { text: "Moodboard".into() },
        pos: Some(v2(900.0, 900.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    for _ in 0..5 {
        harness.app.dispatch(Command::ItemCreate(note.clone())).unwrap();
        harness.frames(2);
        let shown = harness.app.media.space_previews.shown(space);
        assert_eq!(shown, Shown::Picture, "not Updating: the space itself is the same");
    }
}

#[test]
fn a_space_whose_layers_are_all_hidden_shows_its_empty_card() {
    let mut harness = AppHarness::new("card-hidden");
    let (space, screens) = harness.space_with_far_screens();
    let hide = fc_core::layers::LayerHide { board: space, items: screens.to_vec(), is_hidden: true };
    harness.app.dispatch(Command::Layer(fc_core::layers::LayerCommand::Hide(hide))).unwrap();
    harness.look_at_the_cards();
    harness.wait_for_card(space, Shown::Empty);
}
