use super::super::tests::{exported, screen, stamp};
use super::super::*;
use crate::command::{self, Command};
use crate::kinds::image::{ImageAdjust, ImageCommand};
use crate::math::v2;
use crate::paint::{
    BlendMode, Effect, EffectKind, Fill, FillKind, GradientStop, ImageFit, PaintCommand, PaintUpdate, Shadow,
    StrokeAlign, StrokeStyle,
};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

const PHOTO: &str = "0123456789abcdef.png";

/// A DA6-style screen: a hero with a gradient, a shadowed card, a photo, a frosted nav bar and a text.
fn landing() -> (Workspace, BoardId, Id) {
    let node = json!({ "type": "frame", "key": "root", "name": "Landing", "width": 800, "height": 600, "children": [
        { "type": "frame", "key": "hero", "name": "Hero", "x": 0, "y": 0, "width": 800, "height": 300, "fill": "#101010" },
        { "type": "rect", "key": "card", "name": "Card", "x": 40, "y": 320, "width": 200, "height": 120, "fill": "#FFFFFF" },
        { "type": "rect", "key": "photo", "name": "Photo", "x": 280, "y": 320, "width": 200, "height": 120 },
        { "type": "frame", "key": "nav", "name": "Nav", "x": 0, "y": 0, "width": 800, "height": 64, "fill": "#FFFFFF66" },
        { "type": "text", "key": "title", "name": "Title", "x": 40, "y": 480, "text": "Hello" },
    ]});
    let (mut workspace, board, root) = screen(node);
    let doc = &workspace.board(board).unwrap().doc;
    let find = |name: &str| doc.items.iter().find(|item| item.name == name).unwrap().id;
    let (hero, card, photo, nav, title) = (find("Hero"), find("Card"), find("Photo"), find("Nav"), find("Title"));
    let stops = vec![
        GradientStop::new(0.0, Rgba::rgb(242, 91, 2)),
        GradientStop::new(1.0, Rgba::rgb(183, 26, 67)),
    ];
    let updates = [
        PaintUpdate {
            item: hero,
            fills: Some(vec![Fill {
                kind: FillKind::Linear { angle_degrees: 0.0, stops },
                opacity: 1.0,
                is_visible: true,
            }]),
            ..Default::default()
        },
        PaintUpdate {
            item: card,
            effects: Some(vec![
                Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true },
                Effect {
                    kind: EffectKind::InnerShadow(Shadow {
                        offset: v2(0.0, 1.0),
                        blur: 2.0,
                        spread: 0.0,
                        color: Rgba([255, 255, 255, 128]),
                        variable: None,
                    }),
                    is_visible: true,
                },
            ]),
            ..Default::default()
        },
        PaintUpdate {
            item: photo,
            fills: Some(vec![Fill {
                kind: FillKind::Image { asset: PHOTO.into(), fit: ImageFit::Fill, scale: 1.0 },
                opacity: 1.0,
                is_visible: true,
            }]),
            blend: Some(BlendMode::Multiply),
            ..Default::default()
        },
        PaintUpdate {
            item: nav,
            effects: Some(vec![Effect { kind: EffectKind::BackgroundBlur { radius: 16.0 }, is_visible: true }]),
            ..Default::default()
        },
        PaintUpdate {
            item: title,
            effects: Some(vec![Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true }]),
            ..Default::default()
        },
    ];
    for update in updates {
        let update = PaintUpdate { board, ..update };
        command::apply(&mut workspace, &Command::Paint(PaintCommand::Update(update)), &stamp()).unwrap();
    }
    (workspace, board, root)
}

fn code_of(workspace: &Workspace, board: BoardId, root: Id) -> CodeExport {
    let palette = Palette::of(workspace, board);
    export(&workspace.board(board).unwrap().doc, &palette, &[], root).unwrap()
}

/// The declarations of the rule for `class`, one per line.
fn rule<'a>(css: &'a str, class: &str) -> &'a str {
    let start = css.find(&format!(".{class} {{")).unwrap_or_else(|| panic!("no .{class} in {css}"));
    let rest = &css[start..];
    &rest[..rest.find("}\n").unwrap()]
}

#[test]
fn a_screen_with_gradient_shadows_an_image_fill_and_a_blurred_nav_bar_exports_with_no_paint_notes() {
    let (workspace, board, root) = landing();
    let code = code_of(&workspace, board, root);
    assert_eq!(code.notes, Vec::<CodeNote>::new(), "{:?}", code.notes);
    let hero = rule(&code.css, "hero");
    assert!(hero.contains("background-image: linear-gradient(90deg, #F25B02 0%, #B71A43 100%);"), "{hero}");
    assert!(hero.contains("background-color: #101010;"), "{hero}");
    let card = rule(&code.css, "card");
    assert!(card.contains("box-shadow: 0px 4px 4px #00000040, inset 0px 1px 2px #FFFFFF80;"), "{card}");
    let photo = rule(&code.css, "photo");
    assert!(photo.contains("background-image: url(assets/0123456789abcdef.png);"), "{photo}");
    assert!(photo.contains("background-size: cover;") && photo.contains("background-repeat: no-repeat;"), "{photo}");
    assert!(photo.contains("mix-blend-mode: multiply;"), "{photo}");
    let nav = rule(&code.css, "nav");
    assert!(nav.contains("backdrop-filter: blur(8px);\n  -webkit-backdrop-filter: blur(8px);"), "{nav}");
    assert!(rule(&code.css, "title").contains("text-shadow: 0px 4px 4px #00000040;"));
    assert_eq!(code.assets, [PHOTO]);
}

#[test]
fn the_tailwind_page_carries_the_same_paint_as_classes() {
    let (workspace, board, root) = landing();
    let code = code_of(&workspace, board, root);
    let tailwind = &code.tailwind;
    assert!(tailwind.contains("[background-image:linear-gradient(90deg,_#F25B02_0%,_#B71A43_100%)]"), "{tailwind}");
    assert!(tailwind.contains("[box-shadow:0px_4px_4px_#00000040,_inset_0px_1px_2px_#FFFFFF80]"), "{tailwind}");
    assert!(tailwind.contains("[backdrop-filter:blur(8px)]"), "{tailwind}");
    assert!(tailwind.contains("[mix-blend-mode:multiply]"), "{tailwind}");
    assert!(tailwind.contains("bg-[color:#101010]"), "{tailwind}");
}

fn update(workspace: &mut Workspace, board: BoardId, name: &str, apply: impl FnOnce(&mut PaintUpdate)) {
    let item = workspace.board(board).unwrap().doc.items.iter().find(|item| item.name == name).unwrap().id;
    let mut update = PaintUpdate { board, item, ..Default::default() };
    apply(&mut update);
    command::apply(workspace, &Command::Paint(PaintCommand::Update(update)), &stamp()).unwrap();
}

#[test]
fn stacked_fills_are_layers_with_the_top_one_first_and_the_item_fill_under_them() {
    let (mut workspace, board, root) = landing();
    let solid = |color: Rgba, opacity: f32| Fill { kind: FillKind::Solid { color }, opacity, is_visible: true };
    let radial = FillKind::Radial {
        stops: vec![
            GradientStop::new(0.0, Rgba::rgb(255, 255, 255)),
            GradientStop::new(1.0, Rgba([255, 255, 255, 0])),
        ],
    };
    update(&mut workspace, board, "Card", |update| {
        update.fills = Some(vec![
            solid(Rgba::rgb(0, 0, 255), 1.0),
            Fill { kind: radial, opacity: 1.0, is_visible: true },
            Fill { is_visible: false, ..solid(Rgba::rgb(9, 9, 9), 1.0) },
            solid(Rgba::rgb(255, 0, 0), 0.5),
        ]);
    });
    let code = code_of(&workspace, board, root);
    let card = rule(&code.css, "card");
    let expected = concat!(
        "background-image: linear-gradient(#FF000080, #FF000080), ",
        "radial-gradient(ellipse farthest-side at 50% 50%, #FFFFFF 0%, transparent 100%), ",
        "linear-gradient(#0000FF, #0000FF);"
    );
    assert!(card.contains(expected), "{card}");
    assert!(card.contains("background-color: #FFFFFF;"), "{card}");
    assert!(!card.contains("background-size"), "gradients need no size: {card}");
}

#[test]
fn an_angle_turns_from_the_panels_zero_at_the_right_to_css_zero_at_the_top() {
    let (mut workspace, board, root) = landing();
    for (angle, css) in [(0.0, "90deg"), (90.0, "180deg"), (-90.0, "0deg"), (180.0, "270deg")] {
        let stops = vec![
            GradientStop::new(0.25, Rgba::rgb(0, 0, 0)),
            GradientStop::new(0.0, Rgba::rgb(255, 255, 255)),
        ];
        let kind = FillKind::Linear { angle_degrees: angle, stops };
        update(&mut workspace, board, "Hero", |update| {
            update.fills = Some(vec![Fill { kind, opacity: 1.0, is_visible: true }]);
        });
        let code = code_of(&workspace, board, root);
        let expected = format!("linear-gradient({css}, #FFFFFF 0%, #000000 25%)");
        assert!(rule(&code.css, "hero").contains(&expected), "{angle}: {}", rule(&code.css, "hero"));
    }
}

#[test]
fn image_fills_carry_their_fit_scale_and_repeat_and_stack_with_gradients() {
    let (mut workspace, board, root) = landing();
    let image =
        |fit, scale| Fill { kind: FillKind::Image { asset: PHOTO.into(), fit, scale }, opacity: 1.0, is_visible: true };
    let overlay = Fill { kind: FillKind::Solid { color: Rgba([0, 0, 0, 100]) }, opacity: 1.0, is_visible: true };
    update(&mut workspace, board, "Photo", |update| {
        update.fills = Some(vec![image(ImageFit::Tile, 0.5), overlay, image(ImageFit::Fit, 1.0)]);
    });
    let palette = Palette::of(&workspace, board);
    let doc = &workspace.board(board).unwrap().doc;
    let size = |asset: &str| (asset == PHOTO).then(|| v2(100.0, 60.0));
    let code = export_with(doc, &palette, &[], root, &size).unwrap();
    let photo = rule(&code.css, "photo");
    assert!(photo.contains("background-size: contain, auto, 50px 30px;"), "{photo}");
    assert!(photo.contains("background-position: center, 0 0, 0 0;"), "{photo}");
    assert!(photo.contains("background-repeat: no-repeat, no-repeat, repeat;"), "{photo}");
    let without_size = code_of(&workspace, board, root);
    let messages: Vec<&str> = without_size.notes.iter().map(|note| note.message.as_str()).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("scale is left at 100 %"));
}

#[test]
fn strokes_are_rings_by_their_alignment_and_effects_come_after_them() {
    let (mut workspace, board, root) = landing();
    let card = workspace.board(board).unwrap().doc.items.iter().find(|item| item.name == "Card").unwrap().id;
    let style = crate::command::ItemStyle {
        board,
        item: card,
        stroke: Some(Rgba::rgb(0, 0, 0)),
        stroke_width: Some(2.0),
        ..Default::default()
    };
    command::apply(&mut workspace, &Command::ItemStyle(style), &stamp()).unwrap();
    for (align, ring) in [
        (StrokeAlign::Inside, "inset 0 0 0 2px #000000"),
        (StrokeAlign::Outside, "0 0 0 2px #000000"),
        (StrokeAlign::Center, "inset 0 0 0 1px #000000, 0 0 0 1px #000000"),
    ] {
        update(&mut workspace, board, "Card", |update| {
            update.stroke = Some(StrokeStyle { align: Some(align), ..Default::default() });
        });
        let code = code_of(&workspace, board, root);
        let card = rule(&code.css, "card");
        assert!(card.contains(&format!("box-shadow: {ring}, 0px 4px 4px #00000040, inset")), "{align:?}: {card}");
        assert!(!card.contains("outline"), "{card}");
    }
}

#[test]
fn a_dashed_stroke_is_an_outline_moved_to_where_the_ring_would_be() {
    let (mut workspace, board, root) = landing();
    let card = workspace.board(board).unwrap().doc.items.iter().find(|item| item.name == "Card").unwrap().id;
    let style = crate::command::ItemStyle {
        board,
        item: card,
        stroke: Some(Rgba::rgb(0, 0, 0)),
        stroke_width: Some(2.0),
        ..Default::default()
    };
    command::apply(&mut workspace, &Command::ItemStyle(style), &stamp()).unwrap();
    for (align, dashes, offset, line) in [
        (StrokeAlign::Inside, vec![4.0, 2.0], "-2px", "dashed"),
        (StrokeAlign::Outside, vec![4.0, 2.0], "0px", "dashed"),
        (StrokeAlign::Center, vec![4.0, 2.0], "-1px", "dashed"),
        (StrokeAlign::Inside, vec![2.0, 4.0], "-2px", "dotted"),
    ] {
        update(&mut workspace, board, "Card", |update| {
            update.stroke = Some(StrokeStyle { align: Some(align), dashes, ..Default::default() });
        });
        let code = code_of(&workspace, board, root);
        let card = rule(&code.css, "card");
        assert!(card.contains(&format!("outline: 2px {line} #000000;\n  outline-offset: {offset};")), "{align:?}: {card}");
        assert!(card.contains("box-shadow: 0px 4px 4px #00000040, inset"), "no ring is left: {card}");
        let notes: Vec<&str> = code.notes.iter().map(|note| note.message.as_str()).collect();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("dashed stroke") && notes[0].contains("dash lengths"), "{notes:?}");
    }
}

#[test]
fn an_image_fill_that_is_all_a_rectangle_paints_gives_its_opacity_to_the_element() {
    let (mut workspace, board, root) = landing();
    let photo = workspace.board(board).unwrap().doc.items.iter().find(|item| item.name == "Photo").unwrap().id;
    let bare = crate::command::ItemStyle { board, item: photo, fill: Some(Rgba([0, 0, 0, 0])), ..Default::default() };
    command::apply(&mut workspace, &Command::ItemStyle(bare), &stamp()).unwrap();
    let faded = |opacity: f32| Fill {
        kind: FillKind::Image { asset: PHOTO.into(), fit: ImageFit::Fill, scale: 1.0 },
        opacity,
        is_visible: true,
    };
    update(&mut workspace, board, "Photo", |update| update.fills = Some(vec![faded(0.4)]));
    let code = code_of(&workspace, board, root);
    assert!(rule(&code.css, "photo").contains("opacity: 0.4;"), "{}", rule(&code.css, "photo"));
    assert_eq!(code.notes, Vec::<CodeNote>::new(), "{:?}", code.notes);

    // Next to a colour or a stroke, the fade can't be limited to the picture: it stays a note.
    let overlay = Fill { kind: FillKind::Solid { color: Rgba([0, 0, 0, 100]) }, opacity: 1.0, is_visible: true };
    update(&mut workspace, board, "Photo", |update| update.fills = Some(vec![overlay, faded(0.4)]));
    let code = code_of(&workspace, board, root);
    assert!(!rule(&code.css, "photo").contains("opacity: 0.4;"), "{}", rule(&code.css, "photo"));
    assert!(code.notes.iter().any(|note| note.message.contains("image fill's opacity (40 %)")), "{:?}", code.notes);
}

#[test]
fn an_inner_shadow_on_text_is_left_out_with_a_note_that_says_what_to_do() {
    let (mut workspace, board, root) = landing();
    update(&mut workspace, board, "Title", |update| {
        update.effects = Some(vec![Effect { kind: EffectKind::InnerShadow(Shadow::new_drop()), is_visible: true }]);
    });
    let code = code_of(&workspace, board, root);
    assert!(!rule(&code.css, "title").contains("shadow"), "{}", rule(&code.css, "title"));
    let note = code.notes.iter().find(|note| note.message.contains("inner shadow")).expect("a note");
    assert!(note.message.contains("on text") && note.message.contains("SVG export"), "{note:?}");
}

#[test]
fn a_layer_blur_is_a_filter_of_half_its_radius() {
    let (mut workspace, board, root) = landing();
    update(&mut workspace, board, "Photo", |update| {
        update.effects = Some(vec![Effect { kind: EffectKind::LayerBlur { radius: 10.0 }, is_visible: true }]);
    });
    let code = code_of(&workspace, board, root);
    assert!(rule(&code.css, "photo").contains("filter: blur(5px);"), "{}", rule(&code.css, "photo"));
}

#[test]
fn an_image_card_writes_its_adjustments_and_a_video_card_is_a_looping_video() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "width": 400, "height": 300, "children": [
        { "type": "image", "name": "Photo", "x": 0, "y": 0, "width": 200, "height": 100, "asset": PHOTO },
        { "type": "image", "name": "Clip", "x": 200, "y": 0, "width": 200, "height": 100, "asset": "clip0123.mp4" },
    ]});
    let (mut workspace, board, root) = screen(node);
    let find = |workspace: &Workspace, name: &str| {
        workspace.board(board).unwrap().doc.items.iter().find(|item| item.name == name).unwrap().id
    };
    let (photo, clip) = (find(&workspace, "Photo"), find(&workspace, "Clip"));
    let adjust = ImageAdjust { board, item: photo, brightness: Some(-20), contrast: Some(10), saturation: Some(50) };
    command::apply(&mut workspace, &Command::Image(ImageCommand::Adjust(adjust)), &stamp()).unwrap();
    let doc = &mut workspace.board_mut(board).unwrap().doc;
    let ItemKind::Media { media, .. } = &mut doc.item_mut(clip).unwrap().kind else { panic!("not media") };
    *media = crate::assets::MediaKind::Video;
    let code = code_of(&workspace, board, root);
    assert!(rule(&code.css, "photo").contains("filter: saturate(1.5) contrast(1.1) brightness(0.8);"), "{}", code.css);
    assert!(
        code.html
            .contains("<video class=\"clip\" src=\"assets/clip0123.mp4\" autoplay muted loop playsinline></video>"),
        "{}",
        code.html
    );
    assert!(rule(&code.css, "clip").contains("object-fit: cover;"));
    assert!(code.assets.contains(&"clip0123.mp4".to_owned()));
    assert!(code.tailwind.contains("<video class=\"") && code.tailwind.contains(" autoplay muted loop playsinline>"));
}

#[test]
fn a_node_with_no_paint_still_writes_one_background_and_hidden_effects_write_nothing() {
    let (mut workspace, board, root) = landing();
    update(&mut workspace, board, "Card", |update| {
        update.effects = Some(vec![Effect { kind: EffectKind::LayerBlur { radius: 6.0 }, is_visible: false }]);
    });
    let code = code_of(&workspace, board, root);
    let card = rule(&code.css, "card");
    assert!(card.contains("background: #FFFFFF;") && !card.contains("filter") && !card.contains("shadow"), "{card}");
}

// ----------------------------------------------------------------------------------- merged design values

/// Runs `edit` on the item called `name` straight in the document (the tests of other crates' commands cover how
/// the fields get set; these tests are about what the writer makes of them).
fn edit_item(workspace: &mut Workspace, board: BoardId, name: &str, edit: impl FnOnce(&mut Item)) {
    let doc = &mut workspace.board_mut(board).unwrap().doc;
    edit(doc.items.iter_mut().find(|item| item.name == name).unwrap());
}

#[test]
fn per_corner_radii_are_one_border_radius_clockwise_from_the_top_left_on_boxes_and_images() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "width": 400, "height": 300, "children": [
        { "type": "rect", "name": "Card", "x": 0, "y": 0, "width": 100, "height": 100, "fill": "#FFFFFF" },
        { "type": "image", "name": "Photo", "x": 100, "y": 0, "width": 100, "height": 100, "asset": PHOTO },
        { "type": "image", "name": "Avatar", "x": 200, "y": 0, "width": 100, "height": 100, "asset": "aaaa.png" },
    ]});
    let (mut workspace, board, root) = screen(node);
    let radii = crate::corners::CornerRadii::from_array([1.0, 2.0, 3.0, 4.0]);
    edit_item(&mut workspace, board, "Card", |item| item.corners = Some(radii));
    edit_item(&mut workspace, board, "Photo", |item| item.corners = Some(radii));
    edit_item(&mut workspace, board, "Avatar", |item| item.corners = Some(crate::corners::CornerRadii::uniform(8.0)));
    let code = code_of(&workspace, board, root);
    assert!(rule(&code.css, "card").contains("border-radius: 1px 2px 3px 4px;"), "{}", code.css);
    assert!(rule(&code.css, "photo").contains("border-radius: 1px 2px 3px 4px;"), "{}", code.css);
    assert!(rule(&code.css, "avatar").contains("border-radius: 8px;"), "{}", code.css);
    let tailwind = &code.tailwind;
    assert!(tailwind.contains("rounded-tl-[1px] rounded-tr-[2px] rounded-br-[3px] rounded-bl-[4px]"), "{tailwind}");
}

#[test]
fn a_box_without_per_corner_radii_keeps_its_single_radius() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "width": 100, "height": 100, "children": [
        { "type": "rect", "name": "Card", "x": 0, "y": 0, "width": 100, "height": 100, "radius": 6 },
    ]});
    let code = exported(node);
    assert!(rule(&code.css, "card").contains("border-radius: 6px;"), "{}", code.css);
}

#[test]
fn a_different_width_per_side_is_a_border_with_one_width_per_side() {
    let (mut workspace, board, root) = landing();
    edit_item(&mut workspace, board, "Card", |item| {
        item.style.stroke = Rgba::rgb(0, 0, 255);
        item.style.stroke_width = 4.0;
        let paint = item.paint.get_or_insert_with(Default::default);
        paint.stroke.sides = Some(crate::paint::SideWidths { top: 1.0, right: 2.0, bottom: 4.0, left: 0.0 });
    });
    let code = code_of(&workspace, board, root);
    let card = rule(&code.css, "card");
    let expected = concat!(
        "border-style: solid;\n  border-color: #0000FF;\n  border-width: 1px 2px 4px 0px;\n",
        "  box-sizing: border-box;"
    );
    assert!(card.contains(expected), "{card}");
    assert!(!card.contains("inset 0 0 0"), "no rings next to the border: {card}");
    let tailwind = &code.tailwind;
    assert!(tailwind.contains("border-t-[1px] border-r-[2px] border-b-[4px] border-l-[0px]"), "{tailwind}");
    assert!(tailwind.contains("border-solid") && tailwind.contains("box-border"), "{tailwind}");
    assert!(tailwind.contains("border-[color:#0000FF]"), "{tailwind}");
}

#[test]
fn an_angular_gradient_is_a_conic_gradient_from_the_top_turned_by_the_angle() {
    let (mut workspace, board, root) = landing();
    for (angle, from) in [(-90.0, "0deg"), (0.0, "90deg"), (90.0, "180deg")] {
        let stops = vec![
            GradientStop::new(1.0, Rgba::rgb(0, 0, 255)),
            GradientStop::new(0.0, Rgba::rgb(255, 0, 0)),
        ];
        update(&mut workspace, board, "Hero", |update| {
            let kind = FillKind::Angular { angle_degrees: angle, stops };
            update.fills = Some(vec![Fill { kind, opacity: 1.0, is_visible: true }]);
        });
        let code = code_of(&workspace, board, root);
        let expected = format!("background-image: conic-gradient(from {from}, #FF0000 0%, #0000FF 100%);");
        assert!(rule(&code.css, "hero").contains(&expected), "{angle}: {}", rule(&code.css, "hero"));
    }
}

#[test]
fn stops_and_shadows_bound_to_a_colour_variable_are_var_references() {
    let (mut workspace, board, root) = landing();
    update(&mut workspace, board, "Hero", |update| {
        let mut bound = GradientStop::new(0.0, Rgba::rgb(255, 255, 255));
        bound.variable = Some("surface".into());
        let stops = vec![bound, GradientStop::new(1.0, Rgba::rgb(0, 0, 0))];
        let kind = FillKind::Linear { angle_degrees: 0.0, stops };
        update.fills = Some(vec![Fill { kind, opacity: 1.0, is_visible: true }]);
        let mut shadow = Shadow::new_drop();
        shadow.variable = Some("surface".into());
        update.effects = Some(vec![Effect { kind: EffectKind::DropShadow(shadow), is_visible: true }]);
    });
    let code = code_of(&workspace, board, root);
    let hero = rule(&code.css, "hero");
    assert!(hero.contains("linear-gradient(90deg, var(--surface) 0%, #000000 100%)"), "{hero}");
    assert!(hero.contains("box-shadow: 0px 4px 4px var(--surface);"), "{hero}");
}

#[test]
fn a_stop_that_names_no_variable_of_the_project_is_its_plain_colour() {
    let (mut workspace, board, root) = landing();
    edit_item(&mut workspace, board, "Hero", |item| {
        let mut stop = GradientStop::new(0.0, Rgba::rgb(1, 2, 3));
        stop.variable = Some("gone".into());
        let kind = FillKind::Radial { stops: vec![stop, GradientStop::new(1.0, Rgba::rgb(4, 5, 6))] };
        item.paint.get_or_insert_with(Default::default).fills = vec![Fill { kind, opacity: 1.0, is_visible: true }];
    });
    let code = code_of(&workspace, board, root);
    assert!(rule(&code.css, "hero").contains("#010203 0%, #040506 100%"), "{}", rule(&code.css, "hero"));
}

#[test]
fn a_background_blur_is_a_backdrop_filter_of_half_its_radius_as_the_canvas_blurs() {
    let (mut workspace, board, root) = landing();
    update(&mut workspace, board, "Nav", |update| {
        update.effects = Some(vec![Effect { kind: EffectKind::BackgroundBlur { radius: 20.0 }, is_visible: true }]);
    });
    let code = code_of(&workspace, board, root);
    let nav = rule(&code.css, "nav");
    // The canvas and the SVG export blur with a standard deviation of half the radius (`media/glass.rs`).
    assert!(nav.contains("backdrop-filter: blur(10px);"), "{nav}");
    assert!(nav.contains("-webkit-backdrop-filter: blur(10px);"), "{nav}");
}

#[test]
fn a_text_with_a_gradient_fill_is_clipped_to_its_glyphs() {
    let (mut workspace, board, root) = landing();
    update(&mut workspace, board, "Title", |update| {
        let stops = vec![
            GradientStop::new(0.0, Rgba::rgb(242, 91, 2)),
            GradientStop::new(1.0, Rgba::rgb(183, 26, 67)),
        ];
        let kind = FillKind::Linear { angle_degrees: 0.0, stops };
        update.fills = Some(vec![Fill { kind, opacity: 1.0, is_visible: true }]);
    });
    let code = code_of(&workspace, board, root);
    let title = rule(&code.css, "title");
    let expected = concat!(
        "background: linear-gradient(90deg, #F25B02 0%, #B71A43 100%);\n",
        "  -webkit-background-clip: text;\n  background-clip: text;\n  color: transparent;"
    );
    assert!(title.contains(expected), "{title}");
    assert_eq!(title.matches("color:").count(), 1, "the text colour is replaced, not repeated: {title}");
    assert!(code.tailwind.contains("bg-clip-text"), "{}", code.tailwind);
}

#[test]
fn the_space_and_baseline_values_of_auto_layout_have_tailwind_classes() {
    let row = |justify: &str, align: &str| {
        exported(json!({ "type": "frame", "key": "root", "name": "Row", "width": 300, "layout": "horizontal",
            "justify": justify, "align": align, "children": [
                { "type": "text", "name": "A", "text": "a" }, { "type": "text", "name": "B", "text": "b", "font_size": 30 }
            ]}))
    };
    let around = row("space_around", "baseline");
    assert!(rule(&around.css, "row").contains("justify-content: space-around;"), "{}", around.css);
    assert!(rule(&around.css, "row").contains("align-items: baseline;"), "{}", around.css);
    assert!(around.tailwind.contains("justify-around") && around.tailwind.contains("items-baseline"));
    let evenly = row("space_evenly", "center");
    assert!(rule(&evenly.css, "row").contains("justify-content: space-evenly;"), "{}", evenly.css);
    assert!(evenly.tailwind.contains("justify-evenly"), "{}", evenly.tailwind);
}

#[test]
fn number_variables_named_for_a_ratio_or_weight_have_no_px() {
    let (mut workspace, board, root) = landing();
    let set: crate::variables::VariablesSet = serde_json::from_value(json!({ "board": board, "variables": [
        { "name": "opacity-muted", "value": 0.6 },
        { "name": "line-height-body", "value": 1.5 },
        { "name": "weight-bold", "value": 700 },
        { "name": "space-4", "value": 16 }
    ]}))
    .unwrap();
    let apply = Command::Variables(crate::variables::VariablesCommand::Set(set));
    command::apply(&mut workspace, &apply, &stamp()).unwrap();
    let css = code_of(&workspace, board, root).css;
    assert!(css.contains("--opacity-muted: 0.6;"), "{css}");
    assert!(css.contains("--line-height-body: 1.5;"), "{css}");
    assert!(css.contains("--weight-bold: 700;"), "{css}");
    assert!(css.contains("--space-4: 16px;"), "{css}");
}
