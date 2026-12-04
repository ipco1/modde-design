//! Headless tests of rich text on cards: notes and headings draw their Markdown, clicks on checkboxes and links,
//! typing on a selected note, and the editor's `/` popup. Every change must arrive as a command.

use super::paint::Geo;
use super::rich_card::{self, RichContext};
use super::{Field, cards, show};
use crate::app::FrankApp;
use crate::richtext::layout::HitTarget;
use crate::tool::Tool;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::{BoardId, Command, Id, ItemKind, V2, command, v2};

/// Seconds between two clicks that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    /// An app on a fresh, empty project board.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-rich-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "Test".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut harness = Harness { ctx, app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![]); // let the startup fit settle
        }
        harness
    }

    /// One frame of the app's input order: shortcuts first, then the canvas.
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            crate::shortcuts::handle(app, ui.ctx());
            show(app, ui);
        });
        output.textures_delta.clear(); // no renderer in tests
    }

    fn click_screen(&mut self, pos: Pos2) {
        self.time_secs += CLICK_PAUSE_SECS;
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        self.frame(vec![egui::Event::PointerMoved(pos), button(false)]);
        self.frame(vec![]);
    }

    fn key(&mut self, key: egui::Key) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
    }

    fn note(&mut self, text: &str, pos: V2) -> Id {
        let cmd = command::ItemCreate {
            board: self.app.current,
            kind: ItemKind::Note { text: text.into() },
            pos: Some(pos),
            size: Some(v2(240.0, 80.0)),
            name: None,
            wall: None,
            index: None,
        };
        let id = self.app.dispatch(Command::ItemCreate(cmd)).unwrap().items[0];
        self.frame(vec![]);
        self.frame(vec![]);
        id
    }

    fn text_of(&self, id: Id) -> String {
        match &self.app.doc.item(id).unwrap().kind {
            ItemKind::Note { text } | ItemKind::Text { text, .. } => text.clone(),
            _ => panic!("no text"),
        }
    }

    /// Where on screen the card's text has the first clickable part matching `is_target`.
    fn target_center(&self, id: Id, is_target: impl Fn(&HitTarget) -> bool) -> Pos2 {
        let item = self.app.doc.item(id).unwrap();
        let transform = self.app.doc.transform_at(item, self.app.time);
        let geo = Geo::new(&self.app.canvas.cam, self.app.canvas.rect, &transform);
        let context = RichContext::for_board(&self.ctx, &self.app.ws, self.app.current);
        let text = cards::card(&item.kind).rich_text(item, Field::Main, transform.size, &context).unwrap();
        let layout = rich_card::display_layout(&self.ctx, &text, &geo);
        let (rect, _) = layout.hit_regions().find(|(_, target)| is_target(target)).expect("the target is drawn");
        geo.at(text.min) + rect.center().to_vec2()
    }
}

#[test]
fn a_note_with_a_heading_grows_taller_than_the_same_words_as_body_text() {
    let mut harness = Harness::new("grow");
    let plain = harness.note("Fog", v2(0.0, 0.0));
    let heading = harness.note("# Fog", v2(400.0, 0.0));
    let height = |id| harness.app.doc.item(id).unwrap().transform.size.y;
    assert!(height(heading) > height(plain), "{} vs {}", height(heading), height(plain));
}

#[test]
fn notes_created_in_bulk_are_measured_a_few_per_frame_and_each_grows_to_fit_on_its_turn() {
    let mut harness = Harness::new("bulk");
    harness.app.canvas.cam = super::Camera { offset: vec2(600.0, 400.0), zoom: 1.0 };
    harness.frame(vec![]);
    let ids: Vec<Id> = (0..6)
        .map(|index| {
            let pos = v2((index % 3) as f32 * 260.0 - 260.0, (index / 3) as f32 * 300.0 - 150.0);
            let create = command::ItemCreate {
                board: harness.app.current,
                // A different first line each, so the notes do not share one cached layout.
                kind: ItemKind::Note { text: format!("note {index}\ntwo\nthree\nfour\nfive\nsix") },
                pos: Some(pos),
                size: Some(v2(240.0, 80.0)),
                name: None,
                wall: None,
                index: None,
            };
            harness.app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
        })
        .collect();
    let layouts = |harness: &Harness| crate::richtext::cache::shared(&harness.ctx).lock().len();
    let before = layouts(&harness);
    crate::richtext::cache::shared(&harness.ctx).lock().set_layout_budget(std::time::Duration::ZERO);
    let passes_before = harness.ctx.cumulative_pass_nr();
    harness.frame(vec![]);
    // The cache counts layout time per pass, and egui may run a frame as two passes.
    let passes = usize::try_from(harness.ctx.cumulative_pass_nr() - passes_before).unwrap();
    let added = layouts(&harness) - before;
    assert!((1..=passes).contains(&added), "no layout time left still measures one note a pass, not {added}");
    let height = |harness: &Harness, id: Id| harness.app.doc.item(id).unwrap().transform.size.y;
    let waiting = ids.iter().filter(|id| height(&harness, **id) == 80.0).count();
    assert!(waiting >= ids.len() - passes, "the notes whose turn hasn't come keep the size they were made with");
    for _ in 0..40 {
        harness.frame(vec![]);
    }
    assert!(ids.iter().all(|id| height(&harness, *id) > 80.0), "every note grew to fit its six lines on its turn");
}

#[test]
fn clicking_a_checkbox_ticks_it_without_changing_the_selection() {
    let mut harness = Harness::new("check");
    let note = harness.note("- [ ] Buy candles", v2(0.0, 0.0));
    harness.app.sel.clear();
    let at = harness.target_center(note, |target| matches!(target, HitTarget::Check { .. }));
    harness.click_screen(at);
    assert_eq!(harness.text_of(note), "- [x] Buy candles");
    assert!(harness.app.sel.items.is_empty(), "the click ticked the box instead of selecting");
}

#[test]
fn clicking_a_link_to_a_board_opens_that_board() {
    let mut harness = Harness::new("link");
    let parent = harness.app.current;
    let create = command::BoardCreate {
        parent,
        name: "Crypt".into(),
        kind: fc_core::BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    };
    let crypt: BoardId = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    let note = harness.note(&format!("See [the crypt](fc://board/{crypt})"), v2(0.0, 0.0));
    let at = harness.target_center(note, |target| matches!(target, HitTarget::Link(_)));
    harness.click_screen(at);
    assert_eq!(harness.app.current, crypt);
}

#[test]
fn a_link_to_a_deleted_item_is_broken_and_clicking_it_stays_put() {
    let mut harness = Harness::new("broken");
    let board = harness.app.current;
    let note = harness.note(&format!("See [the ghost](fc://item/{board}/987654)"), v2(0.0, 0.0));
    let link = fc_core::richtext::LinkTarget::Item { board, item: 987_654 };
    assert!(!rich_card::link_exists(&harness.app.ws, board, &harness.app.doc, &link));
    let at = harness.target_center(note, |target| matches!(target, HitTarget::Link(_)));
    harness.click_screen(at);
    assert_eq!(harness.app.current, board);
    assert!(harness.app.status.contains("deleted"), "{}", harness.app.status);
}

#[test]
fn typing_a_letter_on_a_selected_note_starts_editing_it_instead_of_picking_a_tool() {
    let mut harness = Harness::new("type");
    let note = harness.note("Boo", v2(0.0, 0.0));
    harness.app.sel.set(note);
    let press_n = egui::Event::Key {
        key: egui::Key::N,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![press_n, egui::Event::Text("n".into())]);
    assert_eq!(harness.app.tool, Tool::Select, "N didn't pick the note tool");
    assert_eq!(harness.app.canvas.editing, Some((note, Field::Main)));
    assert_eq!(harness.text_of(note), "Boon");
    harness.frame(vec![]);
    harness.frame(vec![egui::Event::Text("!".into())]);
    harness.frame(vec![]);
    assert_eq!(harness.text_of(note), "Boon!", "the caret was at the end");
}

#[test]
fn slash_date_in_the_editor_inserts_todays_date() {
    let mut harness = Harness::new("slash");
    let note = harness.note("", v2(0.0, 0.0));
    harness.app.sel.set(note);
    harness.app.canvas.start_editing(note, Field::Main);
    harness.frame(vec![]);
    harness.frame(vec![egui::Event::Text("/date".into())]);
    harness.frame(vec![]);
    harness.key(egui::Key::Enter);
    harness.frame(vec![]);
    let text = harness.text_of(note);
    assert_eq!(text.len(), "2026-11-22".len(), "{text:?}");
    assert!(text.starts_with("20"), "{text:?}");
}

#[test]
fn a_heading_box_hugs_its_text() {
    let mut harness = Harness::new("heading");
    let cmd = command::ItemCreate {
        board: harness.app.current,
        kind: ItemKind::Text { text: "Act".into(), font_size: 32.0 },
        pos: Some(v2(0.0, 0.0)),
        size: Some(v2(20.0, 10.0)),
        name: None,
        wall: None,
        index: None,
    };
    let heading = harness.app.dispatch(Command::ItemCreate(cmd)).unwrap().items[0];
    harness.frame(vec![]);
    let short = harness.app.doc.item(heading).unwrap().transform.size;
    let update = command::ItemUpdate {
        board: harness.app.current,
        item: heading,
        text: Some("Act one: the lighthouse".into()),
        ..Default::default()
    };
    harness.app.dispatch(Command::ItemUpdate(update)).unwrap();
    harness.frame(vec![]);
    let long = harness.app.doc.item(heading).unwrap().transform.size;
    assert!(long.x > short.x * 3.0, "{short:?} → {long:?}");
    assert!((long.y - short.y).abs() < 1.0, "one line either way: {short:?} → {long:?}");
}
