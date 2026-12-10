use crate::artwork::ArtworkCache;
use crate::config::{Palette, MINI_PLAYER_HEIGHT, MINI_PLAYER_WIDTH};
use crate::models::{fmt_time, Track};
use crate::ui::{draw_artwork, seek_preview, seek_slider};
use egui::{RichText, Rounding, Vec2, ViewportBuilder, ViewportCommand, ViewportId};

pub enum MiniPlayerAction {
    TogglePlay,
    Next,
    Prev,
    Seek(f64),
    RestoreMain,
    Close,
}

pub fn show_mini_player(
    ctx: &egui::Context,
    artwork: &mut ArtworkCache,
    track: Option<&Track>,
    is_playing: bool,
    position_secs: f64,
    duration_secs: f64,
) -> Option<MiniPlayerAction> {
    let mut action = None;
    let vp_id = ViewportId::from_hash_of("spotify_mini_player");

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title("Mini Player")
            .with_inner_size([MINI_PLAYER_WIDTH, MINI_PLAYER_HEIGHT])
            .with_min_inner_size([320.0, 155.0])
            .with_always_on_top()
            .with_resizable(true),
        |ctx, _class| {
            if ctx.input(|i| i.viewport().close_requested()) {
                action = Some(MiniPlayerAction::Close);
            }

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::central_panel(&ctx.style())
                        .fill(Palette::PLAYER_BG)
                        .inner_margin(egui::Margin::same(12.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let art_url = track.map(|t| t.artwork.as_str()).unwrap_or("");
                        draw_artwork(ui, artwork, art_url, Vec2::splat(92.0), 8.0);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                let title = track
                                    .map(|t| t.title.as_str())
                                    .unwrap_or("Nada tocando");
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(title)
                                            .size(13.5)
                                            .strong()
                                            .color(Palette::TEXT),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button("⤢")
                                            .on_hover_text("Voltar para janela principal")
                                            .clicked()
                                        {
                                            action = Some(MiniPlayerAction::RestoreMain);
                                        }
                                    },
                                );
                            });

                            let artist = track
                                .map(|t| t.artist.as_str())
                                .unwrap_or("Selecione uma música");
                            ui.add(
                                egui::Label::new(
                                    RichText::new(artist)
                                        .size(11.5)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .truncate(),
                            );

                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("⏮").clicked() {
                                    action = Some(MiniPlayerAction::Prev);
                                }
                                let play_icon = if is_playing { "⏸" } else { "▶" };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(play_icon)
                                                .size(15.0)
                                                .color(egui::Color32::BLACK),
                                        )
                                        .fill(Palette::TEXT)
                                        .rounding(Rounding::same(16.0))
                                        .min_size(Vec2::splat(32.0)),
                                    )
                                    .clicked()
                                {
                                    action = Some(MiniPlayerAction::TogglePlay);
                                }
                                if ui.button("⏭").clicked() {
                                    action = Some(MiniPlayerAction::Next);
                                }
                            });
                        });
                    });

                    ui.add_space(8.0);
                    let max_dur = duration_secs.max(1.0);
                    let pos = position_secs.clamp(0.0, max_dur);
                    let seek_id = egui::Id::new("mini_seek_slider");
                    ui.horizontal(|ui| {
                        let label_pos = seek_preview(ui, seek_id).unwrap_or(position_secs);
                        ui.label(
                            RichText::new(fmt_time(label_pos))
                                .size(10.5)
                                .color(Palette::TEXT_DIM),
                        );
                        let slider_w = (ui.available_width() - 48.0).max(80.0);
                        if let Some(target) = seek_slider(ui, seek_id, pos, max_dur, slider_w) {
                            action = Some(MiniPlayerAction::Seek(target));
                        }
                        ui.label(
                            RichText::new(fmt_time(duration_secs))
                                .size(10.5)
                                .color(Palette::TEXT_DIM),
                        );
                    });
                });
        },
    );

    if matches!(action, Some(MiniPlayerAction::Close | MiniPlayerAction::RestoreMain)) {
        ctx.send_viewport_cmd_to(vp_id, ViewportCommand::Close);
    }

    action
}
