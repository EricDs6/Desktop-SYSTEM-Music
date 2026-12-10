use crate::artwork::ArtworkCache;
use crate::config::{Palette, VIDEO_WINDOW_HEIGHT, VIDEO_WINDOW_WIDTH};
use crate::models::Track;
use crate::ui::{draw_artwork, pill_button};
use egui::{RichText, Vec2, ViewportBuilder, ViewportCommand, ViewportId};

pub enum VideoWindowAction {
    TogglePlay,
    Next,
    Prev,
    Close,
}

pub fn show_video_window(
    ctx: &egui::Context,
    artwork: &mut ArtworkCache,
    track: Option<&Track>,
    is_playing: bool,
) -> Option<VideoWindowAction> {
    let mut action = None;
    let vp_id = ViewportId::from_hash_of("spotify_video_window");

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title("Vídeo / Tocando agora")
            .with_inner_size([VIDEO_WINDOW_WIDTH, VIDEO_WINDOW_HEIGHT])
            .with_min_inner_size([640.0, 480.0])
            .with_resizable(true),
        |ctx, _class| {
            if ctx.input(|i| i.viewport().close_requested()) {
                action = Some(VideoWindowAction::Close);
            }

            egui::TopBottomPanel::top("video_header")
                .frame(
                    egui::Frame::side_top_panel(&ctx.style())
                        .fill(Palette::MAIN_ALT)
                        .inner_margin(egui::Margin::symmetric(18.0, 12.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Tocando agora")
                                .size(19.0)
                                .strong()
                                .color(Palette::TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let url = track.map(|t| t.watch_url()).unwrap_or_default();
                            ui.add_enabled_ui(!url.is_empty(), |ui| {
                                if pill_button(
                                    ui,
                                    "Copiar link",
                                    Palette::PANEL_ALT,
                                    Palette::TEXT,
                                )
                                .clicked()
                                {
                                    ctx.copy_text(url.clone());
                                }
                                if pill_button(
                                    ui,
                                    "▶ Ver vídeo",
                                    Palette::ACCENT,
                                    egui::Color32::BLACK,
                                )
                                .clicked()
                                {
                                    let _ = open::that(&url);
                                }
                            });
                        });
                    });
                });

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::central_panel(&ctx.style())
                        .fill(Palette::MAIN)
                        .inner_margin(egui::Margin::same(24.0)),
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(16.0);
                        let art_url = track.map(|t| t.artwork.as_str()).unwrap_or("");
                        draw_artwork(ui, artwork, art_url, Vec2::splat(300.0), 14.0);
                        ui.add_space(20.0);

                        let title = track
                            .map(|t| t.title.as_str())
                            .unwrap_or("Nenhuma música tocando");
                        let artist = track
                            .map(|t| t.artist.as_str())
                            .unwrap_or("Selecione uma faixa no player principal");
                        ui.label(
                            RichText::new(title)
                                .size(22.0)
                                .strong()
                                .color(Palette::TEXT),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(artist)
                                .size(15.0)
                                .color(Palette::TEXT_MUTED),
                        );
                        if let Some(t) = track {
                            if !t.album.is_empty() {
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(&t.album)
                                        .size(12.5)
                                        .color(Palette::TEXT_DIM),
                                );
                            }
                        }

                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            let pad = ((ui.available_width() - 180.0) * 0.5).max(0.0);
                            ui.add_space(pad);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("⏮").size(22.0).color(Palette::TEXT))
                                        .fill(Palette::PANEL_ALT)
                                        .min_size(Vec2::splat(48.0)),
                                )
                                .clicked()
                            {
                                action = Some(VideoWindowAction::Prev);
                            }
                            ui.add_space(12.0);
                            let icon = if is_playing { "⏸" } else { "▶" };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(icon).size(22.0).color(egui::Color32::BLACK),
                                    )
                                    .fill(Palette::ACCENT)
                                    .min_size(Vec2::splat(56.0)),
                                )
                                .clicked()
                            {
                                action = Some(VideoWindowAction::TogglePlay);
                            }
                            ui.add_space(12.0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("⏭").size(22.0).color(Palette::TEXT))
                                        .fill(Palette::PANEL_ALT)
                                        .min_size(Vec2::splat(48.0)),
                                )
                                .clicked()
                            {
                                action = Some(VideoWindowAction::Next);
                            }
                        });
                    });
                });
        },
    );

    if matches!(action, Some(VideoWindowAction::Close)) {
        ctx.send_viewport_cmd_to(vp_id, ViewportCommand::Close);
    }

    action
}
