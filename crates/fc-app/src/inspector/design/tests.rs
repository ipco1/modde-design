//! The Design properties panel at the kit's width: whatever is selected, in both themes and at every display scale,
//! no section is wider than its column and the panel stays 240 points (a row that is too wide would widen the docked
//! panel into the canvas, or be cut off at its edge).

use crate::app::FrankApp;
use crate::theme::{self, ThemeMode};
use crate::tool::Tool;
use crate::widgets::{self, panel::overflow};
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::auto_layout::{LayoutChild, LayoutCommand, LayoutSet};
use fc_core::command::{self, ItemStyle};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::NumberValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::kinds::{Frame, Polygon};
use fc_core::paint::{
    Effect, EffectKind, Fill, FillKind, GradientStop, PaintCommand, PaintUpdate, Shadow, StrokeCap, StrokeStyle,
};
use fc_core::{BoardKind, Command, Id, ItemKind, Rgba, v2};

const WINDOW: egui::Vec2 = vec2(1440.0, 900.0);
/// Display scales a Windows machine runs at.
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

struct Panel {
    ctx: egui::Context,
    app: FrankApp,
}

impl Panel {
    /// An app on a fresh design space.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-design-panel-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        let space = command::BoardCreate {
            parent: project.boards[0],
            name: "Space".into(),
            kind: BoardKind::Design,
            at: None,
            wall: None,
            index: None,
        };
        let space = app.dispatch(Command::BoardCreate(space)).unwrap().boards[0];
        app.open_board(space);
        app.show_inspector = true;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        Panel { ctx, app }
    }

    fn create(&mut self, kind: ItemKind, pos: fc_core::V2, size: fc_core::V2) -> Id {
        let board = self.app.current;
        let create =
            command::ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
        self.app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    fn design_apply(&mut self, item: Id, props: NodeProps) {
        let ops = vec![DesignOp::Update(UpdateOp { node: NodeRef::Id(item), props })];
        let apply = DesignApply { board: self.app.current, ops };
        self.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
    }

    /// Draws the panel as the shell docks it, a few frames, and returns its rect, its content's rect and the
    /// sections that went past their column in the last frame.
    fn show(&mut self, mode: ThemeMode, scale: f32) -> (Rect, Rect, Vec<(String, f32)>) {
        theme::set_mode(&self.ctx, mode);
        self.ctx.set_pixels_per_point(scale);
        let mut rects = (Rect::NOTHING, Rect::NOTHING);
        for _ in 0..4 {
            overflow::clear(&self.ctx);
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(input, |ui| {
                let panel = egui::Panel::right("inspector")
                    .resizable(false)
                    .exact_size(theme::PANEL_RIGHT_WIDTH)
                    .frame(widgets::docked_frame())
                    .show(ui, |ui| {
                        crate::inspector::show(app, ui);
                        ui.min_rect()
                    });
                rects = (panel.response.rect, panel.inner);
            });
            output.textures_delta.clear(); // no renderer in tests
        }
        (rects.0, rects.1, overflow::found(&self.ctx))
    }

    /// Selects `items`, shows the panel in both themes at every scale and checks that it fits.
    fn assert_fits(&mut self, what: &str, items: &[Id]) {
        self.app.sel.items = items.to_vec();
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            for scale in SCALES {
                let (panel, content, over) = self.show(mode, scale);
                let at = format!("{what}, {mode:?}, scale {scale}");
                assert!(over.is_empty(), "{at}: sections wider than their column: {over:?}");
                assert_eq!(panel.width(), theme::PANEL_RIGHT_WIDTH, "{at}: the panel is 240 wide ({panel:?})");
                let docked = (panel.left() - (WINDOW.x - theme::PANEL_RIGHT_WIDTH)).abs() < 0.5; // pixel snapping
                assert!(docked, "{at}: docked on the right ({panel:?})");
                assert!(content.right() <= panel.right() + 0.5, "{at}: content {content:?} past the panel {panel:?}");
            }
        }
    }
}

fn gradient(kind: fn(Vec<GradientStop>) -> FillKind) -> Fill {
    let stops = vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))];
    Fill { kind: kind(stops), opacity: 0.5, is_visible: true }
}

/// A rectangle with everything the panel has rows for: a stroke with dashes and caps, extra fills of each kind, three
/// effects, a radius per corner and a blend mode.
fn loaded_rectangle(panel: &mut Panel) -> Id {
    let board = panel.app.current;
    let rect = panel.create(ItemKind::Rect { radius: 8.0 }, v2(0.0, 0.0), v2(160.0, 90.0));
    let style = ItemStyle {
        board,
        item: rect,
        fill: Some(Rgba([14, 124, 123, 128])),
        stroke: Some(Rgba::rgb(0, 0, 0)),
        stroke_width: Some(2.0),
        ..Default::default()
    };
    panel.app.dispatch(Command::ItemStyle(style)).unwrap();
    let fills = vec![
        Fill::solid(Rgba([10, 20, 30, 255])),
        gradient(|stops| FillKind::Linear { angle_degrees: 90.0, stops }),
        gradient(|stops| FillKind::Radial { stops }),
    ];
    let effects = vec![
        Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true },
        Effect { kind: EffectKind::InnerShadow(Shadow::new_drop()), is_visible: false },
        Effect { kind: EffectKind::BackgroundBlur { radius: 12.0 }, is_visible: true },
    ];
    let stroke = StrokeStyle { dashes: vec![6.0, 3.0], cap: StrokeCap::Round, ..Default::default() };
    let update = PaintUpdate {
        board,
        item: rect,
        fills: Some(fills),
        effects: Some(effects),
        stroke: Some(stroke),
        blend: Some(fc_core::paint::BlendMode::ColorDodge),
        ..Default::default()
    };
    panel.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
    let corners = fc_core::corners::CornerRadiiUpdate { top_left: Some(12.0), top_right: Some(0.0), ..Default::default() };
    panel.design_apply(rect, NodeProps { corner_radii: Some(corners), ..Default::default() });
    rect
}

#[test]
fn the_column_is_216_wide_and_two_fields_share_it_as_the_kit_does() {
    assert_eq!(widgets::panel::COLUMN_WIDTH, 216.0);
    let ctx = egui::Context::default();
    let mut widths = (0.0, 0.0);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_max_width(widgets::panel::COLUMN_WIDTH);
        widths = (super::rows::half(ui), super::rows::half_with_button(ui));
    });
    output.textures_delta.clear(); // no renderer in tests
    assert_eq!(widths, (104.0, 88.0), "X and Y are 104 wide; W, H and the lock button leave 88 for each field");
}

#[test]
fn a_quarter_turn_stays_between_zero_and_a_full_turn() {
    let quarter = std::f32::consts::FRAC_PI_2;
    assert!((super::turned_a_quarter(0.0) - quarter).abs() < 1e-6);
    let is_zero = |turn: f32| turn < 1e-4 || std::f32::consts::TAU - turn < 1e-4;
    assert!(is_zero(super::turned_a_quarter(3.0 * quarter)), "a full turn is no turn");
    assert!(is_zero(super::turned_a_quarter(-quarter)));
}

#[test]
fn a_loaded_rectangle_with_every_row_fits_the_column() {
    let mut panel = Panel::new("rectangle");
    let rect = loaded_rectangle(&mut panel);
    panel.assert_fits("a loaded rectangle", &[rect]);
}

#[test]
fn text_a_polygon_and_an_empty_selection_fit_the_column() {
    let mut panel = Panel::new("others");
    let text = panel.create(
        ItemKind::Text { text: "A headline long enough to be cut off in a field".into(), font_size: 24.0 },
        v2(0.0, 0.0),
        v2(200.0, 40.0),
    );
    let star = panel.create(ItemKind::Polygon(Polygon::star()), v2(300.0, 0.0), v2(100.0, 100.0));
    panel.assert_fits("a text label", &[text]);
    panel.assert_fits("a star", &[star]);
    panel.assert_fits("two layers", &[text, star]);
    panel.assert_fits("nothing selected", &[]);
    panel.app.tool = Tool::Frame;
    panel.assert_fits("the frame tool", &[text]);
}

#[test]
fn a_frame_with_auto_layout_and_its_children_fit_the_column() {
    let mut panel = Panel::new("auto-layout");
    let frame = panel.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(600.0, 160.0));
    let a = panel.create(ItemKind::Rect { radius: 0.0 }, v2(-150.0, 0.0), v2(100.0, 40.0));
    let b = panel.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 40.0));
    let board = panel.app.current;
    let set = LayoutSet { board, item: frame, ..Default::default() };
    panel.app.dispatch(Command::Layout(LayoutCommand::Set(set))).unwrap();
    let limits = LayoutChild { board, item: a, min_width: Some(40.0), max_width: Some(300.0), ..Default::default() };
    panel.app.dispatch(Command::Layout(LayoutCommand::Child(limits))).unwrap();
    panel.assert_fits("a frame with auto layout", &[frame]);
    panel.assert_fits("a child with limits", &[a]);
    panel.assert_fits("a child without", &[b]);
}

#[test]
fn a_frame_without_auto_layout_shows_its_constraints_and_presets_folded() {
    let mut panel = Panel::new("plain-frame");
    let frame = panel.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
    let child = panel.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(80.0, 40.0));
    panel.design_apply(child, NodeProps { radius: Some(NumberValue::Number(4.0)), ..Default::default() });
    panel.assert_fits("a plain frame", &[frame]);
    panel.assert_fits("a rectangle in a plain frame", &[child]);
}
