use super::*;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use fc_core::design_tree::check::TextContrast;

const SCREEN: egui::Vec2 = vec2(400.0, 900.0);

/// Where the picker was drawn: its top-left corner.
struct Placed {
    origin: Pos2,
}

fn context<'a>(page_colors: &'a [Rgba], text_contrast: Option<TextContrast>) -> PickerContext<'a> {
    PickerContext { id: Id::unique("picker-test"), page_colors, variables: None, text_contrast }
}

/// One frame of the picker. Returns what it chose and where it sat.
fn frame(
    ctx: &egui::Context,
    events: Vec<Event>,
    picker: &PickerContext<'_>,
    color: Rgba,
) -> (Option<Picked>, Placed) {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), events, ..Default::default() };
    let mut picked = None;
    let mut placed = Placed { origin: Pos2::ZERO };
    let mut output = ctx.run_ui(input, |ui| {
        ui.set_width(240.0);
        placed = Placed { origin: ui.cursor().min };
        picked = show(ui, picker, color);
    });
    output.textures_delta.clear(); // no renderer in tests
    (picked, placed)
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// Presses at `pos` and returns what the picker chose on the press frame (a handle follows the pointer while down).
fn press_at(ctx: &egui::Context, picker: &PickerContext<'_>, color: Rgba, pos: Pos2) -> Option<Picked> {
    frame(ctx, vec![Event::PointerMoved(pos)], picker, color);
    let (pressed, _) = frame(ctx, vec![press(pos, true)], picker, color);
    // A swatch or a row is chosen on release.
    let (released, _) = frame(ctx, vec![press(pos, false)], picker, color);
    pressed.or(released)
}

fn expect_color(picked: Option<Picked>) -> Rgba {
    match picked {
        Some(Picked::Color(color)) => color,
        other => panic!("expected a colour, got {other:?}"),
    }
}

#[test]
fn an_untouched_picker_chooses_nothing() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    assert_eq!(frame(&ctx, Vec::new(), &picker, Rgba::rgb(240, 140, 46)).0, None);
    assert_eq!(frame(&ctx, Vec::new(), &picker, Rgba::rgb(240, 140, 46)).0, None);
}

#[test]
fn a_press_on_the_square_picks_that_saturation_and_brightness_in_the_current_hue() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let red = Rgba::rgb(255, 0, 0);
    frame(&ctx, Vec::new(), &picker, red);
    let square_centre = surface::drawn_rect(&ctx, "square").center();
    let picked = expect_color(press_at(&ctx, &picker, red, square_centre));
    // Half saturation, half brightness of pure red: (128, 64, 64).
    assert_eq!(picked, Rgba([128, 64, 64, 255]));
}

#[test]
fn the_corners_of_the_square_are_white_the_hue_and_black() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let blue = Rgba::rgb(0, 0, 255);
    frame(&ctx, Vec::new(), &picker, blue);
    let square = surface::drawn_rect(&ctx, "square");
    let top_left = square.left_top() + vec2(1.0, 1.0);
    let top_right = square.right_top() + vec2(-1.0, 1.0);
    let bottom = square.center_bottom() + vec2(0.0, -1.0);
    let white = expect_color(press_at(&ctx, &picker, blue, top_left));
    assert!(white.0[..3].iter().all(|channel| *channel >= 250), "{white:?}");
    let hue = expect_color(press_at(&ctx, &picker, blue, top_right));
    assert!(hue.0[2] >= 250 && hue.0[0] <= 5 && hue.0[1] <= 5, "{hue:?}");
    let black = expect_color(press_at(&ctx, &picker, blue, bottom));
    assert!(black.0[..3].iter().all(|channel| *channel <= 5), "{black:?}");
}

#[test]
fn the_hue_track_turns_the_colour_and_keeps_its_opacity() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let start = Rgba([255, 0, 0, 128]);
    frame(&ctx, Vec::new(), &picker, start);
    let track = surface::drawn_rect(&ctx, "hue");
    // A third of the way along the hue track (the knob's travel stops one knob radius inside each end) is green.
    let travel = track.width() - 12.0;
    let green = Pos2::new(track.left() + 6.0 + travel / 3.0, track.center().y);
    let picked = expect_color(press_at(&ctx, &picker, start, green));
    assert!(picked.0[1] > 240 && picked.0[0] < 20 && picked.0[2] < 20, "{picked:?}");
    assert_eq!(picked.0[3], 128);
}

/// Presses down the left edge of the picker, from `from_y` on, until a press chooses something that `wanted` accepts.
fn scan_left_edge(
    ctx: &egui::Context,
    picker: &PickerContext<'_>,
    color: Rgba,
    origin: Pos2,
    from_y: f32,
    wanted: impl Fn(&Picked) -> bool,
) -> Option<Picked> {
    let mut y = from_y;
    while y < SCREEN.y {
        y += 4.0;
        let picked = press_at(ctx, picker, color, Pos2::new(origin.x + 10.0, y));
        if let Some(picked) = picked.filter(&wanted) {
            return Some(picked);
        }
    }
    None
}

#[test]
fn a_page_colour_is_chosen_with_the_opacity_the_field_has() {
    let ctx = egui::Context::default();
    let colors = [Rgba::rgb(10, 20, 30)];
    let picker = context(&colors, None);
    let current = Rgba([200, 200, 200, 128]);
    let (_, placed) = frame(&ctx, Vec::new(), &picker, current);
    let from_y = surface::drawn_rect(&ctx, "square").bottom();
    let wanted = |picked: &Picked| matches!(picked, Picked::Color(color) if color.0[..3] == [10, 20, 30]);
    let chosen = scan_left_edge(&ctx, &picker, current, placed.origin, from_y, wanted);
    assert_eq!(chosen, Some(Picked::Color(Rgba([10, 20, 30, 128]))));
}

#[test]
fn the_picker_follows_a_colour_changed_from_outside_and_keeps_the_hue_of_a_grey() {
    let mut memory = Memory::new(Rgba::rgb(0, 0, 255));
    let blue_hue = memory.hsv.hue;
    memory.follow(Rgba::rgb(128, 128, 128));
    assert_eq!(memory.hsv.saturation, 0.0);
    assert_eq!(memory.hsv.hue, blue_hue, "a grey has no hue of its own");
    memory.follow(Rgba::rgb(255, 0, 0));
    assert_eq!(memory.hsv.to_rgba(), Rgba::rgb(255, 0, 0));
    memory.follow(Rgba::rgb(0, 0, 0));
    assert_eq!(memory.hsv.value, 0.0);
}

#[test]
fn the_contrast_verdict_names_the_ratio_and_what_aa_needs() {
    let target = TextContrast { background: Rgba::rgb(255, 255, 255), needed: 4.5 };
    let dark = ContrastVerdict::of(&target, Rgba::rgb(0, 0, 0));
    assert!(dark.passes);
    assert_eq!(dark.ratio_text(), "21.0:1");
    assert_eq!(dark.note(), "Passes AA");
    let pale = ContrastVerdict::of(&target, Rgba::rgb(0xD4, 0xD4, 0xD8));
    assert!(!pale.passes);
    assert_eq!(pale.note(), "Needs 4.5:1 for AA");
    let large = TextContrast { background: Rgba::rgb(255, 255, 255), needed: 3.0 };
    assert_eq!(ContrastVerdict::of(&large, Rgba::rgb(0xD4, 0xD4, 0xD8)).note(), "Needs 3:1 for AA");
}

#[test]
fn the_variables_tab_lists_colour_variables_and_a_click_picks_one() {
    use fc_core::variables::{Variable, VariableKind, VariableValue};
    let ctx = egui::Context::default();
    let mut palette = Palette { modes: vec!["light".into()], ..Palette::default() };
    let values = [("light".to_owned(), VariableValue::Text("#FF0000".into()))].into_iter().collect();
    let brand = Variable { name: "brand".into(), kind: VariableKind::Color, values, collection: None };
    palette.variables.insert("brand".into(), brand);
    let picker = PickerContext {
        id: Id::unique("variables-test"),
        page_colors: &[],
        variables: Some(VariablesContext { palette: &palette, mode: "light" }),
        text_contrast: None,
    };
    let color = Rgba::rgb(1, 2, 3);
    let memory = Memory { tab: PickerTab::Variables, ..Memory::new(color) };
    ctx.data_mut(|data| data.insert_temp(picker.id, memory));
    let (_, placed) = frame(&ctx, Vec::new(), &picker, color);
    // Below the header, whose tabs would switch back to Custom.
    let picked = scan_left_edge(&ctx, &picker, color, placed.origin, placed.origin.y + 48.0, |_| true);
    assert_eq!(picked, Some(Picked::Variable("brand".into())));
}

#[test]
fn a_picker_without_variables_shows_the_custom_tab_even_if_it_was_left_on_variables() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let color = Rgba::rgb(1, 2, 3);
    ctx.data_mut(|data| data.insert_temp(picker.id, Memory { tab: PickerTab::Variables, ..Memory::new(color) }));
    frame(&ctx, Vec::new(), &picker, color);
    let memory = ctx.data(|data| data.get_temp::<Memory>(picker.id)).unwrap();
    assert!(memory.tab == PickerTab::Custom);
}

/// One frame of the fill picker. Returns the fill it chose.
fn fill_frame(ctx: &egui::Context, events: Vec<Event>, picker: &PickerContext<'_>, fill: &FillKind) -> Option<FillKind> {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), events, ..Default::default() };
    let mut chosen = None;
    let mut output = ctx.run_ui(input, |ui| {
        ui.set_width(240.0);
        chosen = show_fill(ui, picker, fill);
    });
    output.textures_delta.clear(); // no renderer in tests
    chosen
}

/// Presses and releases at `pos` over the fill picker; what it chose on either frame.
fn press_fill_at(ctx: &egui::Context, picker: &PickerContext<'_>, fill: &FillKind, pos: Pos2) -> Option<FillKind> {
    fill_frame(ctx, vec![Event::PointerMoved(pos)], picker, fill);
    let pressed = fill_frame(ctx, vec![press(pos, true)], picker, fill);
    let released = fill_frame(ctx, vec![press(pos, false)], picker, fill);
    pressed.or(released)
}

fn two_stops() -> FillKind {
    use fc_core::paint::GradientStop;
    let stops = vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))];
    FillKind::Linear { angle_degrees: 90.0, stops }
}

#[test]
fn the_header_has_a_custom_tab_and_a_close_button_even_without_variables() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let color = Rgba::rgb(1, 2, 3);
    frame(&ctx, Vec::new(), &picker, color);
    let close = surface::drawn_rect(&ctx, "close");
    assert_eq!(close.size(), vec2(24.0, 24.0), "IconButton/24");
    let square = surface::drawn_rect(&ctx, "square");
    assert!(close.bottom() < square.top(), "the header is above the square");
    // Pressing the close button chooses no colour.
    assert_eq!(press_at(&ctx, &picker, color, close.center()), None);
}

#[test]
fn the_format_list_opens_inline_and_picking_rgb_keeps_the_picker_open() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let color = Rgba::rgb(240, 140, 46);
    frame(&ctx, Vec::new(), &picker, color);
    let select = surface::drawn_rect(&ctx, "format");
    assert_eq!(select.width(), 72.0, "the kit's Format select");
    press_at(&ctx, &picker, color, select.center());
    frame(&ctx, Vec::new(), &picker, color);
    let memory = ctx.data(|data| data.get_temp::<Memory>(picker.id)).unwrap();
    assert!(memory.is_format_open);
    let rgb = surface::drawn_rect(&ctx, "RGB");
    assert!(rgb.top() >= select.bottom(), "the list is under the select, inside the picker");
    press_at(&ctx, &picker, color, rgb.center());
    frame(&ctx, Vec::new(), &picker, color);
    let memory = ctx.data(|data| data.get_temp::<Memory>(picker.id)).unwrap();
    assert!(memory.format == ColorFormat::Rgb);
    assert!(!memory.is_format_open);
}

#[test]
fn a_fill_picker_turns_a_solid_into_a_gradient_from_its_colour() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let solid = FillKind::Solid { color: Rgba::rgb(10, 20, 30) };
    fill_frame(&ctx, Vec::new(), &picker, &solid);
    let linear = surface::drawn_rect(&ctx, "Linear gradient");
    let chosen = press_fill_at(&ctx, &picker, &solid, linear.center());
    let Some(FillKind::Linear { stops, .. }) = chosen else { panic!("expected a linear gradient, got {chosen:?}") };
    assert_eq!(stops[0].color, Rgba::rgb(10, 20, 30));
    assert_eq!(stops.len(), 2);
}

#[test]
fn a_fill_picker_edits_the_selected_stop_only() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let gradient = two_stops();
    fill_frame(&ctx, Vec::new(), &picker, &gradient);
    let square = surface::drawn_rect(&ctx, "square").center();
    let chosen = press_fill_at(&ctx, &picker, &gradient, square);
    let Some(FillKind::Linear { stops, .. }) = chosen else { panic!("expected the gradient back, got {chosen:?}") };
    assert_ne!(stops[0].color, Rgba::rgb(255, 0, 0), "the first stop is the selected one and took the new colour");
    assert_eq!(stops[1].color, Rgba::rgb(0, 0, 255));
}

#[test]
fn an_untouched_fill_picker_chooses_nothing() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let gradient = two_stops();
    assert_eq!(fill_frame(&ctx, Vec::new(), &picker, &gradient), None);
    assert_eq!(fill_frame(&ctx, Vec::new(), &picker, &gradient), None);
}

#[test]
fn a_colour_chosen_on_the_square_lands_in_recent_once_the_pointer_is_up() {
    let ctx = egui::Context::default();
    let picker = context(&[], None);
    let red = Rgba::rgb(255, 0, 0);
    frame(&ctx, Vec::new(), &picker, red);
    assert!(recent::current(&ctx).is_empty());
    let square = surface::drawn_rect(&ctx, "square").center();
    let picked = expect_color(press_at(&ctx, &picker, red, square));
    frame(&ctx, Vec::new(), &picker, picked);
    assert_eq!(recent::current(&ctx).first(), Some(&picked));
}

#[test]
fn a_track_is_a_capsule_whose_ends_close_to_a_point_and_whose_knob_stays_inside() {
    let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), vec2(100.0, 10.0));
    let mesh = surface::capsule_mesh_for_test(rect);
    let (first, last) = (mesh.vertices[0], mesh.vertices[mesh.vertices.len() - 1]);
    assert_eq!(first.pos.y, rect.center().y, "the left end starts as a point");
    assert_eq!(last.pos.y, rect.center().y, "the right end ends as a point");
    let tallest = mesh.vertices.iter().map(|vertex| vertex.pos.y).fold(f32::MAX, f32::min);
    assert_eq!(tallest, rect.top());
    assert!(mesh.vertices.iter().all(|vertex| rect.expand(0.01).contains(vertex.pos)));
}
