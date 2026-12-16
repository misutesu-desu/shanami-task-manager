use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Vec2};
use shanami_prototypes::*;

struct List(Workload);
impl eframe::App for List {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let delta = ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowDown) || i.raw_scroll_delta.y < 0. {
                1
            } else if i.key_pressed(egui::Key::ArrowUp) || i.raw_scroll_delta.y > 0. {
                -1
            } else {
                0
            }
        });
        self.0.advance(delta);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::WHITE))
            .show(ctx, |ui| {
                let painter = ui.painter();
                let crimson = Color32::from_rgb(192, 32, 48);
                painter.rect_filled(
                    Rect::from_min_size(Pos2::ZERO, Vec2::splat(16.)),
                    0.,
                    if self.0.marker() {
                        crimson
                    } else {
                        Color32::BLACK
                    },
                );
                for (i, v) in self.0.graph.iter().enumerate() {
                    let x = 24. + i as f32 * 13.;
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(x, 92. - v * 88.), Pos2::new(x + 11., 92.)),
                        0.,
                        crimson,
                    );
                }
                for (i, row) in self.0.view().iter().enumerate() {
                    painter.text(
                        Pos2::new(24., 100. + 22. * i as f32),
                        Align2::LEFT_TOP,
                        row,
                        FontId::monospace(14.),
                        Color32::BLACK,
                    );
                }
            });
    }
}

fn main() -> eframe::Result {
    let data = Workload::load(std::env::args_os().nth(1).unwrap());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WIDTH as f32, HEIGHT as f32])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(TITLE, options, Box::new(move |_| Ok(Box::new(List(data)))))
}
