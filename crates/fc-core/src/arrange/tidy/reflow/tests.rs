use super::{SmartEdit, SmartReflow};
use crate::arrange::tidy::{SmartFlow, smart_selection};
use crate::arrange::{ArrangeCommand, ItemsTidy, test_support::*};
use crate::motion::composition::{Composition, TimeLayer};
use crate::{Id, ItemKind, v2};

#[test]
fn smart_reflow_packs_rows_columns_and_grids_after_each_edit() {
    for (flow, step, expected) in [
        (SmartFlow::Row, v2(56.0, 0.0), v2(136.0, 0.0)),
        (SmartFlow::Column, v2(0.0, 56.0), v2(0.0, 136.0)),
        (SmartFlow::Grid { columns: 2 }, v2(56.0, 56.0), v2(0.0, 80.0)),
    ] {
        let (mut ws, board) = board();
        let mut items = Vec::new();
        for i in 0..4 {
            let min = match flow {
                SmartFlow::Grid { .. } => v2(step.x * (i % 2) as f32, step.y * (i / 2) as f32),
                _ => step * i as f32,
            };
            items.push(create(&mut ws, board, ItemKind::Rect { radius: 0.0 }, min + v2(20.0, 20.0), v2(40.0, 40.0), None));
        }

        #[test]
        fn smart_reflow_cannot_delete_a_layer_used_in_a_motion_composition() {
            let (mut ws, board) = board();
            let frame = create(&mut ws, board, ItemKind::Frame(Default::default()), v2(100.0, 100.0), v2(200.0, 200.0), None);
            let a = create(&mut ws, board, ItemKind::Ellipse, v2(30.0, 40.0), v2(20.0, 20.0), None);
            let b = create(&mut ws, board, ItemKind::Ellipse, v2(66.0, 40.0), v2(20.0, 20.0), None);
            let doc = &mut ws.board_mut(board).unwrap().doc;
            let mut composition = Composition::new(frame, "Reveal".into());
            composition.layers.push(TimeLayer::new(a));
            doc.timeline.compositions.push(composition);
            let before = doc.items.clone();

            let edit = SmartReflow { board, items: vec![a, b], edit: SmartEdit::Delete { item: a } };
            let error = arrange(&mut ws, ArrangeCommand::SmartReflow(edit)).unwrap_err();
            assert!(error.0.contains("without animation"), "{error}");
            let doc = &ws.board(board).unwrap().doc;
            assert_eq!(doc.items, before);
            assert!(doc.timeline.compositions[0].layer(a).is_some());
        }
        let [a, b, c, d] = items.as_slice() else { unreachable!() };
        let [a, b, c, d] = [*a, *b, *c, *d];
        let unrelated = create(&mut ws, board, ItemKind::Ellipse, v2(560.0, 120.0), v2(42.0, 40.0), None);
        let original = item(&ws, board, unrelated);
        let read = |ws: &crate::Workspace, selection: &[Id]| {
            let smart = smart_selection(&ws.board(board).unwrap().doc, selection).unwrap().unwrap();
            assert_eq!(smart.flow, flow);
            assert_eq!(smart.gap, Some(16.0));
            smart
        };
        let reorder = read(&ws, &items).reorder_at_slot(d, 0);
        arrange(&mut ws, ArrangeCommand::Tidy(ItemsTidy { board, items: items.clone(), gap: None, reorder })).unwrap();
        assert_eq!(read(&ws, &items).order, [d, a, b, c]);
        let command = |items: &[Id], edit| ArrangeCommand::SmartReflow(SmartReflow { board, items: items.to_vec(), edit });
        let copied = arrange(&mut ws, command(&items, SmartEdit::Duplicate { item: d })).unwrap().items[0];
        items.push(copied);
        assert_eq!(read(&ws, &items).order, [d, copied, a, b, c]);
        arrange(&mut ws, command(&items, SmartEdit::Resize { item: copied, width: Some(64.0), height: Some(64.0) })).unwrap();
        assert_eq!(top_left(&ws, board, a), expected);
        assert_eq!(read(&ws, &items).order, [d, copied, a, b, c]);
        arrange(&mut ws, command(&items, SmartEdit::Delete { item: d })).unwrap();
        items.retain(|id| *id != d);
        assert_eq!(read(&ws, &items).order, [copied, a, b, c]);
        assert_eq!(top_left(&ws, board, copied), v2(0.0, 0.0));
        assert_eq!(item(&ws, board, unrelated), original);

        ws.board_mut(board).unwrap().doc.item_mut(b).unwrap().is_locked = true;
        let before = ws.board(board).unwrap().doc.items.clone();
        for edit in [
            SmartEdit::Duplicate { item: a },
            SmartEdit::Resize { item: a, width: Some(1.0), height: None },
            SmartEdit::Delete { item: a },
        ] {
            assert!(arrange(&mut ws, command(&items, edit)).is_err());
            assert_eq!(ws.board(board).unwrap().doc.items, before);
        }
    }
}
