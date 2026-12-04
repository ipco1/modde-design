//! Rich text playground: the editor on the left, the same text as a card on the right, with the zoom and the
//! layout cache in play. Not part of the app; it exercises `fc-app/src/richtext` on its own.
//!
//! `cargo run -p fc-app --example richtext`

#[path = "../src/richtext/mod.rs"]
#[expect(dead_code, reason = "the demo uses the editor and the cache, not every part the app uses")]
mod richtext;
#[path = "../src/theme.rs"]
#[expect(dead_code, reason = "the demo paints with a few of the app's tokens, not the whole theme")]
mod theme;

use eframe::egui;
use richtext::cache::LayoutCache;
use richtext::editor::RichEditor;
use richtext::layout::{HitTarget, LayoutParams};
use richtext::look::RichLook;

/// Width of both text areas in world units (a wide note).
const TEXT_WIDTH: f32 = 320.0;
const MARGIN: f32 = 24.0;

// ponytail: sample text, written for the demo.
const SAMPLE: &str = "# Kiroween mood board
Notes for the **haunted lighthouse** scene, with *fog*, ++salt++ and ~~sunshine~~.
-# Last edited by @ana

## Palette
- [x] Cold teal for the sea
- [ ] [Rust orange]{color=orange} for the lamp room
  - ==Check== the reference in [the moodboard](fc://board/12)
1. Fog layer
2. Lamp sweep

> The light has not turned in forty years.
! The keeper's log is in the [museum](https://example.com).
!warning Don't use pure black for the night sky.

```text
sweep: 12 s
```
---
:::+ Shot list
Wide, then close on the lamp {.center}
:::
| Shot | Length |
| --- | ---: |
| Wide | 4 s |
| Lamp | 2 s |
#lighthouse #fog";

struct Demo {
    source: String,
    cache: LayoutCache,
    zoom: f32,
    last_click: Option<String>,
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.painter().rect_filled(ui.max_rect(), 0.0, theme::bg_canvas());
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.zoom, 0.5..=2.0).text("zoom"));
            if let Some(click) = &self.last_click {
                ui.label(format!("last click: {click}"));
            }
        });
        let params = LayoutParams { width: TEXT_WIDTH, scale: self.zoom, look: RichLook::default() };
        let column_width = TEXT_WIDTH * self.zoom + 2.0 * MARGIN;
        ui.horizontal_top(|ui| {
            egui::ScrollArea::vertical().id_salt("editor").max_width(column_width).show(ui, |ui| {
                card_frame().show(ui, |ui| {
                    let id = egui::Id::unique("rich_text_demo_editor");
                    RichEditor::new(id, &mut self.source, params.clone()).hint("Start typing…").show(ui);
                });
            });
            egui::ScrollArea::vertical().id_salt("card").max_width(column_width).show(ui, |ui| {
                card_frame().show(ui, |ui| {
                    let shown = self.cache.display_now(ui.ctx(), &self.source, &params);
                    let size = egui::vec2(TEXT_WIDTH * self.zoom, shown.layout.height() * self.zoom);
                    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                    let placed = shown.place(ui.ctx(), rect.min, 0.0);
                    shown.paint(ui.painter(), &placed, 1.0);
                    if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.clicked()) {
                        // The layout is drawn `factor` times its size while the zoom slider moves.
                        let on_layout = rect.min + (pointer - rect.min) / shown.factor;
                        self.click(shown.layout.hit(rect.min, on_layout).cloned());
                    }
                });
            });
        });
    }
}

impl Demo {
    fn click(&mut self, target: Option<HitTarget>) {
        let Some(target) = target else { return };
        let edited = match &target {
            HitTarget::Check { line } => fc_core::richtext::edit::toggle_check(&self.source, *line),
            HitTarget::Fold { line } => fc_core::richtext::edit::toggle_fold(&self.source, *line),
            HitTarget::Link(_) => None,
        };
        if let Some(source) = edited {
            self.source = source;
        }
        self.last_click = Some(format!("{target:?}"));
    }
}

fn card_frame() -> egui::Frame {
    egui::Frame::new().fill(theme::bg_panel()).corner_radius(8).inner_margin(egui::Margin::same(MARGIN as i8))
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Rich text").with_inner_size([1000.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Rich text",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(Demo { source: SAMPLE.to_owned(), cache: LayoutCache::default(), zoom: 1.0, last_click: None }))
        }),
    )
}
