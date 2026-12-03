//! Copy, cut and paste through egui's events, the way the frame loop sees them, and the selection actions.

use super::*;
use eframe::egui::{Event, RawInput};
use fc_core::{ItemKind, command, v2};

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    _dir: std::path::PathBuf,
}

impl Harness {
    /// An app on a fresh project board.
    fn new(name: &str) -> Harness {
        let dir = std::env::temp_dir().join(format!("fc-clipboard-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        Harness { ctx: egui::Context::default(), app, _dir: dir }
    }

    /// One frame with `events`, through the clipboard and the import's paste handling, as `app.rs` runs them.
    /// Returns the text the frame put on the OS clipboard, if any.
    fn frame(&mut self, events: Vec<Event>) -> Option<String> {
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
            handle(app, ui.ctx());
            crate::import::handle_os_drops(app, ui.ctx());
        });
        output.textures_delta.clear(); // no renderer in tests
        output.platform_output.commands.into_iter().find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
    }

    fn note(&mut self, text: &str, pos: V2) -> Id {
        let create = command::ItemCreate {
            board: self.app.current,
            kind: ItemKind::Note { text: text.into() },
            pos: Some(pos),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        self.app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    fn text_of(&self, id: Id) -> String {
        match &self.app.doc.item(id).unwrap().kind {
            ItemKind::Note { text } => text.clone(),
            other => panic!("not a note: {other:?}"),
        }
    }
}

#[test]
fn copy_puts_the_words_on_the_clipboard_and_pasting_them_back_pastes_the_items() {
    let mut harness = Harness::new("copy-paste");
    let first = harness.note("fog", v2(0.0, 0.0));
    let second = harness.note("bones", v2(400.0, 0.0));
    harness.app.sel.items = vec![first, second];
    let copied = harness.frame(vec![Event::Copy]).expect("copy wrote the clipboard");
    assert_eq!(copied, "fog\n\nbones");

    let before = harness.app.doc.items.len();
    harness.frame(vec![Event::Paste(copied)]);
    assert_eq!(harness.app.doc.items.len(), before + 2, "both notes, not one note with their text");
    let pasted = harness.app.sel.items.clone();
    assert_eq!(pasted.len(), 2);
    assert!(!pasted.contains(&first) && !pasted.contains(&second));
    let distance = harness.app.doc.item(pasted[1]).unwrap().transform.pos - harness.app.doc.item(pasted[0]).unwrap().transform.pos;
    assert_eq!(distance, v2(400.0, 0.0), "relative positions are kept");
}

#[test]
fn newer_text_on_the_clipboard_wins_over_the_last_copy() {
    let mut harness = Harness::new("newest-wins");
    let note = harness.note("fog", v2(0.0, 0.0));
    harness.app.sel.items = vec![note];
    harness.frame(vec![Event::Copy]);
    let before = harness.app.doc.items.len();
    assert!(!paste_event(&mut harness.app, &Event::Paste("copied elsewhere".into()), v2(0.0, 0.0)));
    assert_eq!(harness.app.doc.items.len(), before, "the newer text goes to the import, not our clip");
    paste_text(&mut harness.app, "copied elsewhere", v2(0.0, 0.0));
    let pasted = harness.app.sel.single().unwrap();
    assert_eq!(fc_core::richtext::plain_text(&harness.text_of(pasted)), "copied elsewhere");
}

#[test]
fn cut_deletes_the_unlocked_items_and_paste_brings_them_back_on_another_board() {
    let mut harness = Harness::new("cut");
    let loose = harness.note("loose", v2(0.0, 0.0));
    let pinned = harness.note("pinned", v2(400.0, 0.0));
    harness.app.sel.items = vec![pinned];
    toggle_lock(&mut harness.app);
    harness.app.sel.items = vec![loose, pinned];
    let copied = harness.frame(vec![Event::Cut]).unwrap();
    assert!(harness.app.doc.item(loose).is_none());
    assert!(harness.app.doc.item(pinned).is_some(), "a locked item isn't cut away");
    assert_eq!(harness.app.sel.items, vec![pinned]);

    let board = harness.app.current;
    let create = command::BoardCreate {
        parent: board,
        name: "Cellar".into(),
        kind: fc_core::BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    };
    let cellar = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    harness.app.open_board(cellar);
    harness.frame(vec![Event::Paste(copied)]);
    let texts: Vec<String> = harness.app.sel.items.iter().map(|id| harness.text_of(*id)).collect();
    assert_eq!(texts, vec!["loose".to_owned(), "pinned".to_owned()]);
}

#[test]
fn a_text_field_with_focus_keeps_its_own_copy() {
    let mut harness = Harness::new("text-field");
    let note = harness.note("fog", v2(0.0, 0.0));
    harness.app.sel.items = vec![note];
    // The first frame gives the field focus; the copy in the second frame belongs to it.
    for events in [vec![], vec![Event::Copy]] {
        let app = &mut harness.app;
        let mut output = harness.ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
            let mut text = String::from("typing");
            ui.text_edit_singleline(&mut text).request_focus();
            handle(app, ui.ctx());
        });
        output.textures_delta.clear();
    }
    assert!(harness.app.clipboard_ui.copied.is_none());
}

#[test]
fn delete_keeps_locked_items_and_says_so() {
    let mut harness = Harness::new("delete");
    let loose = harness.note("loose", v2(0.0, 0.0));
    let pinned = harness.note("pinned", v2(400.0, 0.0));
    harness.app.sel.items = vec![pinned];
    toggle_lock(&mut harness.app);
    assert!(is_locked(&harness.app, pinned));
    harness.app.sel.items = vec![loose, pinned];
    delete_selection(&mut harness.app);
    assert!(harness.app.doc.item(loose).is_none());
    assert!(harness.app.doc.item(pinned).is_some());
    assert!(harness.app.status.contains("locked"), "{}", harness.app.status);
    delete_selection(&mut harness.app);
    assert!(harness.app.doc.item(pinned).is_some());
    toggle_lock(&mut harness.app);
    assert!(!is_locked(&harness.app, pinned), "every selected item was locked, so the toggle unlocks");
}

#[test]
fn a_synced_copy_follows_its_original_until_the_sync_is_broken() {
    let mut harness = Harness::new("synced");
    let original = harness.note("shared", v2(0.0, 0.0));
    harness.app.sel.items = vec![original];
    synced_copy_selection(&mut harness.app);
    let copy = harness.app.sel.single().unwrap();
    assert!(is_synced(&harness.app, copy) && is_synced(&harness.app, original));
    let edit = command::ItemUpdate { board: harness.app.current, item: original, text: Some("edited".into()), ..Default::default() };
    harness.app.dispatch(Command::ItemUpdate(edit)).unwrap();
    assert_eq!(harness.text_of(copy), "edited");
    unsync_selection(&mut harness.app);
    assert!(!is_synced(&harness.app, copy) && !is_synced(&harness.app, original));
}

#[test]
fn duplicating_offers_a_synced_copy_and_pressing_it_makes_the_duplicates_follow_their_originals() {
    crate::prefs::update(|prefs| prefs.offers_synced_copy_on_duplicate = true);
    let mut harness = Harness::new("offer-synced");
    let original = harness.note("fog", v2(0.0, 0.0));
    harness.app.sel.items = vec![original];
    duplicate_selection(&mut harness.app);
    let copy = harness.app.sel.single().unwrap();
    assert!(harness.app.clipboard_ui.sync_offer.is_some(), "Ctrl+D leaves an offer");
    assert!(!is_synced(&harness.app, copy), "the duplicate is a plain copy until the offer is taken");
    harness.frame(vec![]);
    assert!(harness.app.clipboard_ui.sync_offer.as_ref().is_some_and(|offer| offer.is_announced));

    toast::press_for_test(&harness.ctx, SYNC_OFFER_KEY);
    harness.frame(vec![]);
    assert!(is_synced(&harness.app, copy) && is_synced(&harness.app, original));
    let edit = command::ItemUpdate { board: harness.app.current, item: copy, text: Some("mist".into()), ..Default::default() };
    harness.app.dispatch(Command::ItemUpdate(edit)).unwrap();
    assert_eq!(harness.text_of(original), "mist");
    assert!(harness.app.clipboard_ui.sync_offer.is_none());
}

#[test]
fn duplicating_in_a_design_space_offers_no_synced_copy_and_raises_no_toast() {
    crate::prefs::update(|prefs| prefs.offers_synced_copy_on_duplicate = true);
    let mut harness = Harness::new("offer-design");
    let project = harness.app.ws.project_of(harness.app.current);
    let create = command::BoardCreate {
        parent: project,
        name: "Design".into(),
        kind: fc_core::BoardKind::Design,
        at: None,
        wall: None,
        index: None,
    };
    let space = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    harness.app.open_board(space);
    let layer = harness.note("layer", v2(0.0, 0.0));
    harness.app.sel.items = vec![layer];
    duplicate_selection(&mut harness.app);
    assert!(harness.app.clipboard_ui.sync_offer.is_none(), "Ctrl+D in Design leaves no offer");
    harness.frame(vec![]);
    assert!(harness.app.clipboard_ui.sync_offer.is_none(), "the toast only comes from an offer, so none was raised");
}

#[test]
fn the_offer_ends_when_the_board_changes_and_alt_drag_and_the_helper_switch_make_none() {
    crate::prefs::update(|prefs| prefs.offers_synced_copy_on_duplicate = true);
    let mut harness = Harness::new("offer-ends");
    let original = harness.note("fog", v2(0.0, 0.0));
    harness.app.sel.items = vec![original];
    duplicate_selection(&mut harness.app);
    harness.note("later", v2(500.0, 0.0));
    toast::press_for_test(&harness.ctx, SYNC_OFFER_KEY);
    harness.frame(vec![]);
    assert!(harness.app.clipboard_ui.sync_offer.is_none(), "a change in between ends the offer");
    assert!(!is_synced(&harness.app, original), "nothing was synced behind the user's back");

    harness.app.sel.items = vec![original];
    assert!(duplicate_in_place(&mut harness.app));
    assert!(harness.app.clipboard_ui.sync_offer.is_none(), "Alt+drag makes no offer");

    crate::prefs::update(|prefs| prefs.offers_synced_copy_on_duplicate = false);
    harness.app.sel.items = vec![original];
    duplicate_selection(&mut harness.app);
    assert!(harness.app.clipboard_ui.sync_offer.is_none(), "the helper switch turns the offer off");
    crate::prefs::update(|prefs| prefs.offers_synced_copy_on_duplicate = true);
}

#[test]
fn duplicate_in_place_selects_copies_on_top_of_the_originals() {
    let mut harness = Harness::new("alt-drag");
    let original = harness.note("fog", v2(10.0, 20.0));
    harness.app.sel.items = vec![original];
    assert!(duplicate_in_place(&mut harness.app));
    let copy = harness.app.sel.single().unwrap();
    assert_ne!(copy, original);
    assert_eq!(harness.app.doc.item(copy).unwrap().transform.pos, v2(10.0, 20.0));
}

#[test]
fn layer_order_moves_the_selection_forward_and_backward() {
    let mut harness = Harness::new("order");
    let back = harness.note("back", v2(0.0, 0.0));
    let front = harness.note("front", v2(0.0, 0.0));
    let index = |harness: &Harness, id: Id| harness.app.doc.items.iter().position(|item| item.id == id).unwrap();
    harness.app.sel.items = vec![back];
    reorder(&mut harness.app, Order::Forward);
    assert!(index(&harness, back) > index(&harness, front));
    reorder(&mut harness.app, Order::Back);
    assert!(index(&harness, back) < index(&harness, front));
}
