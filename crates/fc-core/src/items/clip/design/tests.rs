use super::properties::{PasteProperties, PropertyClip, PropertySection};
use super::{Clip, DesignPaste, Placement};
use crate::auto_layout::ChildLayout;
use crate::items::ItemsCommand;
use crate::kinds::frame::Frame;
use crate::paint::{Effect, EffectKind, Paint};
use crate::typeface::Typeface;
use crate::{Author, BoardId, BoardKind, Command, Document, Id, ItemKind, Outcome, Rgba, Stamp, V2, Workspace, v2};

fn setup() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Clipboard");
    let design = ws.add_child(project, "Screens", BoardKind::Design, V2::ZERO).unwrap();
    (ws, design)
}

fn run(ws: &mut Workspace, cmd: ItemsCommand) -> Result<Outcome, crate::CommandError> {
    crate::command::apply(ws, &Command::Items(cmd), &Stamp::new(Author::User, 1_000))
}

fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

fn doc_mut(ws: &mut Workspace, board: BoardId) -> &mut Document {
    &mut ws.board_mut(board).unwrap().doc
}

fn frame(doc: &mut Document, x: f32) -> Id {
    doc.add_item(ItemKind::Frame(Frame::default()), v2(x, 100.0), v2(160.0, 100.0))
}

fn rect(doc: &mut Document, at: V2, frame: Option<Id>) -> Id {
    let id = doc.add_item(ItemKind::Rect { radius: 5.0 }, at, v2(32.0, 24.0));
    doc.item_mut(id).unwrap().frame = frame;
    id
}

fn command(board: BoardId, clip: Clip, placement: Placement) -> ItemsCommand {
    ItemsCommand::DesignPaste(DesignPaste { board, source_board: board, clip, placement })
}

#[test]
fn multi_paste_remaps_the_tree_layout_and_links_for_each_frame() {
    let (mut ws, board) = setup();
    let document = doc_mut(&mut ws, board);
    let source = frame(document, 100.0);
    let child = rect(document, v2(85.0, 90.0), Some(source));
    let other = rect(document, v2(105.0, 105.0), Some(source));
    let ItemKind::Frame(data) = &mut document.item_mut(source).unwrap().kind else { unreachable!() };
    data.children.insert(child, ChildLayout { min_width: Some(12.0), ..Default::default() });
    document.add_link(child, other).unwrap();
    let targets = vec![frame(document, 320.0), frame(document, 550.0)];
    let clip = Clip::copy(document, &[source]);
    let cmd = command(board, clip, Placement::IntoFrames { frames: targets.clone() });
    let pasted = run(&mut ws, cmd.clone()).unwrap();
    let document = doc(&ws, board);
    assert_eq!(pasted.items.len(), 6);
    assert_eq!(pasted.links.len(), 2);
    for (index, [root, child, other]) in pasted.items.as_chunks::<3>().0.iter().enumerate() {
        assert_eq!(document.item(*root).unwrap().frame, Some(targets[index]));
        assert_eq!(document.item(*child).unwrap().frame, Some(*root));
        assert_eq!(document.item(*other).unwrap().frame, Some(*root));
        let ItemKind::Frame(frame) = &document.item(*root).unwrap().kind else { unreachable!() };
        assert_eq!(frame.children[child].min_width, Some(12.0));
        let link = document.links.iter().find(|link| link.id == pasted.links[index]).unwrap();
        assert_eq!((link.from.item_id(), link.to.item_id()), (Some(*child), Some(*other)));
    }
    doc_mut(&mut ws, board).item_mut(targets[1]).unwrap().is_locked = true;
    let before = doc(&ws, board).clone();
    assert!(run(&mut ws, cmd).unwrap_err().0.contains("locked"));
    assert_eq!(doc(&ws, board), &before);
}

#[test]
fn auto_here_and_over_use_different_anchors_and_parents() {
    let (mut ws, board) = setup();
    let document = doc_mut(&mut ws, board);
    let holder = frame(document, 100.0);
    let selection = rect(document, v2(70.0, 88.0), Some(holder));
    let source = rect(document, v2(500.0, 110.0), None);
    let clip = Clip::copy(document, &[source]);
    for (placement, center, parent) in [
        (Placement::Auto { viewport_center: v2(600.0, 240.0), selected: vec![] }, v2(600.0, 240.0), None),
        (Placement::Auto { viewport_center: V2::ZERO, selected: vec![holder] }, v2(100.0, 100.0), Some(holder)),
        (Placement::Here { at: v2(80.0, 90.0) }, v2(80.0, 90.0), Some(holder)),
        (Placement::Over { items: vec![selection] }, v2(70.0, 88.0), Some(holder)),
    ] {
        let id = run(&mut ws, command(board, clip.clone(), placement)).unwrap().items[0];
        let item = doc(&ws, board).item(id).unwrap();
        assert_eq!((item.transform.pos, item.frame), (center, parent));
    }
}

#[test]
fn replacing_a_leaf_keeps_its_identity_position_and_inbound_link() {
    let (mut ws, board) = setup();
    let document = doc_mut(&mut ws, board);
    let holder = frame(document, 100.0);
    let target_at = v2(70.0, 90.0);
    let target = rect(document, target_at, Some(holder));
    let neighbor = rect(document, v2(100.0, 100.0), Some(holder));
    let link = document.add_link(neighbor, target).unwrap();
    let source = frame(document, 600.0);
    let child = rect(document, v2(615.0, 100.0), Some(source));
    let clip = Clip::copy(document, &[source]);
    let paste = command(board, clip, Placement::Replace { items: vec![target] });
    let outcome = run(&mut ws, paste).unwrap();
    let document = doc(&ws, board);
    let replacement = document.item(target).unwrap();
    assert!(matches!(replacement.kind, ItemKind::Frame(_)));
    assert_eq!((replacement.transform.pos, replacement.frame), (target_at, Some(holder)));
    assert_eq!(document.item(outcome.items[0]).unwrap().frame, Some(target));
    assert_eq!(document.item(child).unwrap().frame, Some(source));
    assert_eq!(document.links.iter().find(|found| found.id == link).unwrap().to.item_id(), Some(target));
}

#[test]
fn replacing_multiple_subtrees_refuses_external_links_before_editing_any_target() {
    let (mut ws, board) = setup();
    let document = doc_mut(&mut ws, board);
    let source = frame(document, 600.0);
    rect(document, v2(615.0, 100.0), Some(source));
    let targets = [frame(document, 100.0), frame(document, 320.0)];
    let old = [rect(document, v2(95.0, 100.0), Some(targets[0])),
        rect(document, v2(315.0, 100.0), Some(targets[1]))];
    let outside = rect(document, V2::ZERO, None);
    document.add_link(outside, old[1]).unwrap();
    let clip = Clip::copy(document, &[source]);
    let paste = command(board, clip, Placement::Replace { items: targets.to_vec() });
    let before = doc(&ws, board).clone();
    assert!(run(&mut ws, paste.clone()).unwrap_err().0.contains("external links"));
    assert_eq!(doc(&ws, board), &before);

    doc_mut(&mut ws, board).links.clear();
    let pasted = run(&mut ws, paste).unwrap();
    let document = doc(&ws, board);
    assert_eq!(pasted.items.len(), 2);
    for (index, target) in targets.into_iter().enumerate() {
        assert!(document.item(old[index]).is_none());
        assert!(matches!(document.item(target).unwrap().kind, ItemKind::Frame(_)));
        assert_eq!(document.item(pasted.items[index]).unwrap().frame, Some(target));
    }
}

#[test]
fn sections_accept_paste_but_slices_and_replacing_a_linked_artboard_with_a_section_do_not() {
    use crate::kinds::frame_preview::FramePreview;

    let (mut ws, board) = setup();
    let project = ws.board(board).unwrap().parent.unwrap();
    let document = doc_mut(&mut ws, board);
    let artboard = frame(document, 100.0);
    let size = v2(160.0, 100.0);
    let section = document.add_item(ItemKind::Frame(Frame::section()), v2(300.0, 100.0), size);
    let slice = document.add_item(ItemKind::Frame(Frame::slice()), v2(500.0, 100.0), size);
    let source = rect(document, v2(700.0, 100.0), None);
    let clip = Clip::copy(document, &[source]);
    let section_clip = Clip::copy(document, &[section]);
    doc_mut(&mut ws, project).add_item(ItemKind::FramePreview(FramePreview { board, frame: artboard }), V2::ZERO, size);

    let added = run(&mut ws, command(board, clip.clone(), Placement::IntoFrames { frames: vec![section] })).unwrap();
    assert_eq!(doc(&ws, board).item(added.items[0]).unwrap().frame, Some(section));
    let before = doc(&ws, board).clone();
    let invalid = command(board, clip, Placement::IntoFrames { frames: vec![section, slice] });
    assert!(run(&mut ws, invalid).unwrap_err().0.contains("not a frame"));
    let invalid = command(board, section_clip, Placement::Replace { items: vec![artboard] });
    assert!(run(&mut ws, invalid).unwrap_err().0.contains("linked in Draft"));
    assert_eq!(doc(&ws, board), &before);
}

#[test]
fn properties_transfer_type_and_effects_without_changing_words_or_geometry() {
    let (mut ws, board) = setup();
    let document = doc_mut(&mut ws, board);
    let source = document.add_item(
        ItemKind::Text { text: "Source".into(), font_size: 30.0 }, V2::ZERO, v2(120.0, 80.0),
    );
    let target_at = v2(240.0, 0.0);
    let target = document.add_item(
        ItemKind::Text { text: "Keep me".into(), font_size: 16.0 }, target_at, v2(160.0, 80.0),
    );
    let source_item = document.item_mut(source).unwrap();
    source_item.typeface = Some(Typeface { weight: 700, ..Default::default() });
    source_item.style.text_color = Rgba([40, 100, 120, 255]);
    source_item.paint = Some(Paint {
        effects: vec![Effect { kind: EffectKind::LayerBlur { radius: 2.0 }, is_visible: true }],
        ..Default::default()
    });
    let properties = PropertyClip::copy(document, source).unwrap();
    let cmd = |section| ItemsCommand::PasteProperties(PasteProperties {
        board, items: vec![target], section, properties: Box::new(properties.clone()),
    });
    run(&mut ws, cmd(PropertySection::Effects)).unwrap();
    let item = doc(&ws, board).item(target).unwrap();
    assert!(item.typeface.is_none(), "effect-only paste must not change typography");
    assert_eq!(item.paint.as_ref().unwrap().effects, properties.paint.effects);
    run(&mut ws, cmd(PropertySection::All)).unwrap();
    let item = doc(&ws, board).item(target).unwrap();
    assert_eq!(item.kind, ItemKind::Text { text: "Keep me".into(), font_size: 30.0 });
    assert_eq!(item.transform.pos, target_at);
    assert_eq!(item.typeface.as_ref().unwrap().weight, 700);
    assert_eq!(item.style.text_color, properties.style.text_color);
}
