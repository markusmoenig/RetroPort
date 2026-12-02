use egui::{Color32, RichText, Ui};

use crate::catalog::Game;

pub const TOOLBAR_HEIGHT: f32 = 58.0;
const PANEL: Color32 = Color32::from_rgb(29, 43, 37);
const MUTED: Color32 = Color32::from_rgb(172, 191, 180);

pub fn toolbar(ui: &mut Ui, game: &Game, keyboard_hint: &str, notice: Option<&str>) -> bool {
    let mut back = false;
    let controls = format!("{keyboard_hint} · Esc goes back");
    egui::Panel::top("game-toolbar")
        .exact_size(TOOLBAR_HEIGHT)
        .frame(
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(egui::Margin::symmetric(16, 8)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                back = ui.button("Back to library").clicked();
                ui.label(RichText::new(&game.title).strong().size(17.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(notice.unwrap_or(&controls)).color(MUTED));
                });
            });
        });
    back
}
