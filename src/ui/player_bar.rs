use crate::artwork::ArtworkCache;
use crate::config::Palette;
use crate::models::{fmt_time, RepeatMode, Track};
use crate::ui::{draw_artwork, seek_preview, seek_slider, spotify_slider};
use egui::{Color32, RichText, Rounding, Ui, Vec2};

pub enum PlayerBarAction {
    TogglePlay,
    Next,
    Prev,
    ToggleShuffle,
    CycleRepeat,
    Seek(f64),
    SetVolume(u8),
    ToggleMute,
    ToggleMiniPlayer,
    ToggleVideoWindow,
}

#[allow(clippy::too_many_arguments)]
pub fn render_player_bar(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    current_track: Option<&Track>,
    is_playing: bool,
    is_loading: bool,
    position_secs: f64,
    duration_secs: f64,
    volume: u8,
    shuffle: bool,
    repeat_mode: RepeatMode,
    mini_open: bool,
    video_open: bool,
) -> Option<PlayerBarAction> {
    let mut action = None;

    ui.columns(3, |cols| {
        // Left: now playing info
        cols[0].horizontal(|ui| {
            ui.add_space(8.0);
            let art_url = current_track.map(|t| t.artwork.as_str()).unwrap_or("");
            draw_artwork(ui, artwork, art_url, Vec2::splat(56.0), 6.0);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.add_space(10.0);
                let title = current_track
                    .map(|t| t.title.as_str())
                    .unwrap_or("Nenhuma música tocando");
                let sub = if is_loading {
                    "Carregando áudio..."
                } else {
                    current_track
                        .map(|t| t.artist.as_str())
                        .unwrap_or("Selecione uma faixa")
                };
                ui.add(
                    egui::Label::new(RichText::new(title).size(13.5).strong().color(Palette::TEXT))
                        .truncate(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(sub)
                            .size(11.5)
                            .color(if is_loading { Palette::ACCENT } else { Palette::TEXT_MUTED }),
                    )
                    .truncate(),
                );
            });
        });

        // Center: playback controls + slim Spotify progress bar
        cols[1].vertical_centered(|ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let total_w = 220.0;
                let pad = ((ui.available_width() - total_w) * 0.5).max(0.0);
                ui.add_space(pad);

                let shuf_color = if shuffle {
                    Palette::ACCENT
                } else {
                    Palette::TEXT_MUTED
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new("🔀").size(13.5).color(shuf_color))
                            .fill(Color32::TRANSPARENT)
                            .min_size(Vec2::splat(30.0)),
                    )
                    .on_hover_text("Aleatório")
                    .clicked()
                {
                    action = Some(PlayerBarAction::ToggleShuffle);
                }

                if ui
                    .add(
                        egui::Button::new(RichText::new("⏮").size(16.0).color(Palette::TEXT_MUTED))
                            .fill(Color32::TRANSPARENT)
                            .min_size(Vec2::splat(32.0)),
                    )
                    .on_hover_text("Anterior (Ctrl+←)")
                    .clicked()
                {
                    action = Some(PlayerBarAction::Prev);
                }

                let play_icon = if is_playing { "⏸" } else { "▶" };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(play_icon).size(15.0).color(Color32::BLACK),
                        )
                        .fill(Palette::TEXT)
                        .rounding(Rounding::same(18.0))
                        .min_size(Vec2::splat(34.0)),
                    )
                    .on_hover_text("Tocar / Pausar (Espaço)")
                    .clicked()
                {
                    action = Some(PlayerBarAction::TogglePlay);
                }

                if ui
                    .add(
                        egui::Button::new(RichText::new("⏭").size(16.0).color(Palette::TEXT_MUTED))
                            .fill(Color32::TRANSPARENT)
                            .min_size(Vec2::splat(32.0)),
                    )
                    .on_hover_text("Próxima (Ctrl+→)")
                    .clicked()
                {
                    action = Some(PlayerBarAction::Next);
                }

                let (rep_text, rep_color) = match repeat_mode {
                    RepeatMode::Off => ("🔁", Palette::TEXT_MUTED),
                    RepeatMode::All => ("🔁", Palette::ACCENT),
                    RepeatMode::One => ("🔂", Palette::ACCENT),
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(rep_text).size(13.5).color(rep_color))
                            .fill(Color32::TRANSPARENT)
                            .min_size(Vec2::splat(30.0)),
                    )
                    .on_hover_text(repeat_mode.label())
                    .clicked()
                {
                    action = Some(PlayerBarAction::CycleRepeat);
                }
            });

            ui.add_space(4.0);

            // Slim Spotify progress bar
            let max_dur = duration_secs.max(1.0);
            let pos = position_secs.clamp(0.0, max_dur);
            let seek_id = egui::Id::new("main_seek_slider");
            ui.horizontal(|ui| {
                let label_pos = seek_preview(ui, seek_id).unwrap_or(position_secs);
                ui.label(
                    RichText::new(fmt_time(label_pos))
                        .size(11.0)
                        .color(Palette::TEXT_DIM),
                );
                let slider_w = (ui.available_width() - 56.0).max(100.0);
                if let Some(target) = seek_slider(ui, seek_id, pos, max_dur, slider_w) {
                    action = Some(PlayerBarAction::Seek(target));
                }
                ui.label(
                    RichText::new(fmt_time(duration_secs))
                        .size(11.0)
                        .color(Palette::TEXT_DIM),
                );
            });
        });

        // Right: extra tools + slim volume bar
        cols[2].with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(12.0);

            let mut vol_f = volume as f64;
            let vol_resp = spotify_slider(ui, &mut vol_f, 100.0, 96.0);
            if vol_resp.changed() {
                action = Some(PlayerBarAction::SetVolume(vol_f.round() as u8));
            }

            let vol_icon = if volume == 0 {
                "🔇"
            } else if volume < 45 {
                "🔉"
            } else {
                "🔊"
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(vol_icon).size(14.0).color(Palette::TEXT_MUTED))
                        .fill(Color32::TRANSPARENT)
                        .min_size(Vec2::splat(28.0)),
                )
                .on_hover_text("Silenciar / Restaurar volume")
                .clicked()
            {
                action = Some(PlayerBarAction::ToggleMute);
            }

            ui.add_space(6.0);

            let vid_col = if video_open {
                Palette::ACCENT
            } else {
                Palette::TEXT_MUTED
            };
            if ui
                .add(
                    egui::Button::new(RichText::new("🎬").size(14.0).color(vid_col))
                        .fill(Color32::TRANSPARENT)
                        .min_size(Vec2::splat(28.0)),
                )
                .on_hover_text("Tocando agora / Ver vídeo")
                .clicked()
            {
                action = Some(PlayerBarAction::ToggleVideoWindow);
            }

            let mini_col = if mini_open {
                Palette::ACCENT
            } else {
                Palette::TEXT_MUTED
            };
            if ui
                .add(
                    egui::Button::new(RichText::new("🗗").size(14.0).color(mini_col))
                        .fill(Color32::TRANSPARENT)
                        .min_size(Vec2::splat(28.0)),
                )
                .on_hover_text("Mini Player")
                .clicked()
            {
                action = Some(PlayerBarAction::ToggleMiniPlayer);
            }
        });
    });

    action
}
