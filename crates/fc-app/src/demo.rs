//! A haunted demo board that exercises every organ of the Frankenstein.

use fc_core::{Document, Ease, ItemKind, PathPoint, Prop, Rgba, V2, v2};

pub fn build() -> Document {
    let mut d = Document::default();

    // --- Title (Pen text) ---
    d.add_item(
        ItemKind::Text { text: "Kiroween Frankencanvas".into(), font_size: 44.0 },
        v2(80.0, -420.0),
        v2(520.0, 56.0),
    );

    // --- Milanote: moodboard notes ---
    let notes = [
        ("Idea\nA haunted-house text adventure, drawn and animated on one canvas.", Rgba::rgb(250, 232, 140)),
        ("Palette\nink #120F18\npumpkin #FF8C28\nslime #7CFC8A", Rgba::rgb(255, 190, 150)),
        ("TODO\n- images on the board\n- nested boards\n- export GIF / MP4", Rgba::rgb(190, 240, 200)),
    ];
    for (i, (text, fill)) in notes.iter().enumerate() {
        let id = d.add_item(ItemKind::Note { text: (*text).into() }, v2(-640.0, -160.0 + i as f32 * 190.0), v2(220.0, 150.0));
        let note = d.item_mut(id).expect("just added");
        note.style.fill = *fill;
        note.transform.rotation = [-0.04, 0.03, -0.02][i];
    }

    // --- Storyflow: branching scenes ---
    let scene = |d: &mut Document, title: &str, body: &str, at: V2| {
        d.add_item(ItemKind::Scene { title: title.into(), body: body.into() }, at, v2(240.0, 140.0))
    };
    let gate = scene(&mut d, "The Gate", "Rusty iron bars creak in the wind. A light flickers inside.", v2(-280.0, -140.0));
    let hall = scene(&mut d, "The Hall", "Portraits follow you with their eyes. Stairs go down.", v2(200.0, -290.0));
    let garden = scene(&mut d, "The Garden", "Pumpkins grin at you from the dead grass.", v2(200.0, 10.0));
    let lab = scene(&mut d, "The Lab", "Lightning! The creature on the table opens its eyes. THE END.", v2(680.0, -140.0));
    for (from, to, label) in [
        (gate, hall, "Enter the house"),
        (gate, garden, "Walk around"),
        (hall, lab, "Go downstairs"),
        (garden, lab, "Climb in the window"),
    ] {
        if let Some(l) = d.add_link(from, to) {
            d.links.iter_mut().find(|x| x.id == l).expect("just added").label = label.into();
        }
    }

    // --- Pen: a pumpkin built from shapes ---
    let pumpkin = d.add_item(ItemKind::Ellipse, v2(-180.0, 230.0), v2(190.0, 150.0));
    d.item_mut(pumpkin).expect("just added").name = "Pumpkin".into();
    let stem = d
        .add_path(
            vec![
                PathPoint { p: v2(-188.0, 160.0), handle: V2::ZERO },
                PathPoint { p: v2(-176.0, 130.0), handle: v2(10.0, -6.0) },
                PathPoint { p: v2(-160.0, 128.0), handle: V2::ZERO },
            ],
            false,
        )
        .expect("3 points");
    if let Some(s) = d.item_mut(stem) {
        s.name = "Stem".into();
        s.style.stroke_width = 7.0;
    }
    let tri = |cx: f32, cy: f32, w: f32, up: bool| {
        let dy = if up { -w } else { w } * 0.8;
        vec![
            PathPoint { p: v2(cx - w, cy), handle: V2::ZERO },
            PathPoint { p: v2(cx + w, cy), handle: V2::ZERO },
            PathPoint { p: v2(cx, cy + dy), handle: V2::ZERO },
        ]
    };
    for (name, pts) in [
        ("Left eye", tri(-215.0, 215.0, 18.0, true)),
        ("Right eye", tri(-145.0, 215.0, 18.0, true)),
        ("Mouth", tri(-180.0, 255.0, 42.0, false)),
    ] {
        let id = d.add_path(pts, true).expect("3 points");
        let it = d.item_mut(id).expect("just added");
        it.name = name.into();
        it.style.fill = Rgba::rgb(40, 16, 0);
        it.style.stroke = Rgba::TRANSPARENT;
    }

    // A ghost (ellipse + rect) for Motion.
    let ghost = d.add_item(ItemKind::Rect { radius: 60.0 }, v2(200.0, 250.0), v2(120.0, 150.0));
    if let Some(g) = d.item_mut(ghost) {
        g.name = "Ghost".into();
        g.style.fill = Rgba::rgb(236, 236, 255);
        g.style.stroke = Rgba::TRANSPARENT;
    }

    // --- Motion: keyframes ---
    let tl = &mut d.timeline;
    tl.duration = 4.0;
    for (t, v) in [(0.0, 1.0), (0.5, 1.12), (1.0, 1.0), (2.0, 1.0), (2.5, 1.12), (3.0, 1.0)] {
        tl.set_key(pumpkin, Prop::Scale, t, v);
    }
    for (t, v) in [(0.0, 250.0), (2.0, 200.0), (4.0, 250.0)] {
        tl.set_key(ghost, Prop::Y, t, v);
    }
    for (t, v) in [(0.0, 0.25), (2.0, 0.95), (4.0, 0.25)] {
        tl.set_key(ghost, Prop::Opacity, t, v);
    }
    for (t, v) in [(0.0, -0.12), (1.0, 0.12), (2.0, -0.12), (3.0, 0.12), (4.0, -0.12)] {
        tl.set_key(ghost, Prop::Rotation, t, v);
    }
    if let Some(track) = tl.track_mut(pumpkin, Prop::Scale) {
        track.keys.iter_mut().for_each(|k| k.ease = Ease::EaseOut);
    }

    d
}

/// First-run workspace: one mood-board project with a wall and a nested board,
/// plus the old haunted demo as a second project.
// ponytail: sample data; replace with an onboarding board once the mood board ships.
pub fn workspace() -> fc_core::Workspace {
    use fc_core::{BoardKind, ItemKind, Workspace};
    let mut ws = Workspace::default();
    let p = ws.add_project("The Manor");
    if let Some(b) = ws.board_mut(p) {
        let d = &mut b.doc;
        let wall = d.add_item(ItemKind::Wall { title: "Mood".into() }, v2(0.0, 0.0), v2(fc_core::wall::DEFAULT_WIDTH, 120.0));
        let n = d.add_item(ItemKind::Note { text: "Drop images, GIFs or videos anywhere on the board.".into() }, v2(0.0, 0.0), v2(268.0, 80.0));
        if let Some(it) = d.item_mut(n) {
            it.parent = Some(wall);
            it.style.fill = Rgba::rgb(255, 255, 255);
        }
    }
    ws.add_child(p, "Act II · The cellar", BoardKind::Board, v2(360.0, 0.0));
    ws.add_child(p, "References", BoardKind::Folder, v2(360.0, 200.0));
    let old = ws.add_project("Haunted demo (v0.1)");
    if let Some(b) = ws.board_mut(old) {
        b.doc = build();
    }
    ws
}
