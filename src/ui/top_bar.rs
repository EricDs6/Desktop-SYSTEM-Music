use crate::config::Palette;
use crate::ui::pill_button;
use egui::{Color32, RichText, Rounding, Stroke, Ui, Vec2};

pub enum TopBarAction {
    GoHome,
    GoBack,
    GoForward,
    SearchChanged,
    SearchSubmit(String),
    ClearSearch,
    OpenImportTxt,
    OpenImportSpotify,
    ExportLibraryTxt,
}

#[allow(clippy::too_many_arguments)]
pub fn render_top_bar(
    ui: &mut Ui,
    search_query: &mut String,
    status_message: &str,
    is_home: bool,
    can_back: bool,
    can_forward: bool,
) -> Option<TopBarAction> {
    let mut action = None;

    ui.horizontal_centered(|ui| {
        ui.add_space(10.0);

        // Back / Forward navigation arrows
        ui.add_enabled_ui(can_back, |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("‹").size(20.0).color(Palette::TEXT))
                        .fill(Palette::SIDEBAR)
                        .rounding(Rounding::same(16.0))
                        .min_size(Vec2::splat(32.0)),
                )
                .on_hover_text("Voltar")
                .clicked()
            {
                action = Some(TopBarAction::GoBack);
            }
        });
        ui.add_enabled_ui(can_forward, |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("›").size(20.0).color(Palette::TEXT))
                        .fill(Palette::SIDEBAR)
                        .rounding(Rounding::same(16.0))
                        .min_size(Vec2::splat(32.0)),
                )
                .on_hover_text("Avançar")
                .clicked()
            {
                action = Some(TopBarAction::GoForward);
            }
        });

        ui.add_space(12.0);

        // Home button + Search bar (centered Spotify style)
        let home_bg = if is_home {
            Palette::PANEL_ALT
        } else {
            Palette::SIDEBAR
        };
        let home_fg = if is_home {
            Palette::TEXT
        } else {
            Palette::TEXT_MUTED
        };
        if ui
            .add(
                egui::Button::new(RichText::new("🏠").size(16.0).color(home_fg))
                    .fill(home_bg)
                    .rounding(Rounding::same(20.0))
                    .min_size(Vec2::splat(38.0)),
            )
            .on_hover_text("Início")
            .clicked()
        {
            action = Some(TopBarAction::GoHome);
        }

        ui.add_space(6.0);

        let search_w = (ui.available_width() - 520.0).clamp(200.0, 420.0);
        egui::Frame::none()
            .fill(Palette::PANEL_ALT)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Rounding::same(22.0))
            .inner_margin(egui::Margin::symmetric(14.0, 6.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🔍").size(14.5).color(Palette::TEXT_MUTED));
                    ui.add_space(4.0);
                    let edit_w = (search_w - 50.0).max(160.0);
                    let search_edit = ui.add_sized(
                        Vec2::new(edit_w, 24.0),
                        egui::TextEdit::singleline(search_query)
                            .frame(false)
                            .hint_text("O que você quer ouvir?"),
                    );
                    if search_edit.changed() {
                        action = Some(TopBarAction::SearchChanged);
                    }
                    if search_edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        action = Some(TopBarAction::SearchSubmit(search_query.clone()));
                    }
                    if !search_query.is_empty()
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("✕").size(12.0).color(Palette::TEXT_MUTED),
                                )
                                .fill(Color32::TRANSPARENT),
                            )
                            .clicked()
                    {
                        action = Some(TopBarAction::ClearSearch);
                    }
                });
            });

        ui.add_space(4.0);
        if pill_button(ui, "Buscar", Palette::ACCENT, Color32::BLACK).clicked() {
            action = Some(TopBarAction::SearchSubmit(search_query.clone()));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(10.0);
            if pill_button(ui, "Importar Spotify", Palette::PANEL_ALT, Palette::ACCENT).clicked() {
                action = Some(TopBarAction::OpenImportSpotify);
            }
            if pill_button(ui, "Importar TXT", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                action = Some(TopBarAction::OpenImportTxt);
            }
            if pill_button(ui, "Exportar TXT", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                action = Some(TopBarAction::ExportLibraryTxt);
            }
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(status_message)
                        .size(11.5)
                        .color(Palette::TEXT_MUTED),
                )
                .truncate(),
            );
        });
    });

    action
}
