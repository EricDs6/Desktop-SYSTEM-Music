use crate::artwork::ArtworkCache;
use crate::config::Palette;
use crate::discovery::fold_text;
use crate::models::{fmt_time, Track};
use crate::ui::{draw_artwork, draw_playlist_tile, paint_vertical_gradient, pill_button};
use egui::{Color32, Pos2, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Ui, Vec2};

pub struct TrackListContext<'a> {
    pub eyebrow: &'a str,
    pub heading: &'a str,
    pub tracks: &'a [Track],
    pub is_queue: bool,
    pub playlist_name: Option<&'a str>,
    pub hero_color: Color32,
    pub is_searching: bool,
    pub is_loading_audio: bool,
    pub current_index: isize,
    pub current_key: Option<&'a str>,
    pub empty_msg: &'a str,
    pub filter_query: &'a mut String,
}

pub enum TrackListAction {
    PlayTrack(usize, Track),
    PlayAll,
    AddAllToQueue,
    ClearQueue,
    RenamePlaylist(String),
    DeletePlaylist(String),
    AddTrackToQueue(Track),
    AddTrackToPlaylist(Track),
    MoveQueueTrack(usize, isize),
    RemoveTrack(usize),
}

pub fn render_track_list(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    mut ctx: TrackListContext<'_>,
) -> Option<TrackListAction> {
    let full_rect = ui.max_rect();
    let mut action: Option<TrackListAction> = None;

    if ctx.is_queue || ctx.playlist_name.is_some() {
        render_hero_banner(ui, artwork, full_rect, &mut ctx, &mut action);
    } else {
        render_search_header(ui, &ctx, &mut action);
    }

    if ctx.tracks.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(ctx.empty_msg).size(14.0).color(Palette::TEXT_DIM));
        });
        return action;
    }

    let filter_fold = if ctx.is_queue || ctx.playlist_name.is_some() {
        fold_text(ctx.filter_query)
    } else {
        String::new()
    };
    let is_filtered = !filter_fold.is_empty();

    let visible: Vec<(usize, &Track)> = ctx
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            if !is_filtered {
                return true;
            }
            fold_text(&t.title).contains(&filter_fold)
                || fold_text(&t.artist).contains(&filter_fold)
                || fold_text(&t.album).contains(&filter_fold)
        })
        .collect();

    if visible.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Nenhuma faixa corresponde ao filtro.")
                    .size(14.0)
                    .color(Palette::TEXT_DIM),
            );
        });
        return action;
    }

    render_table_header(ui, full_rect);

    let can_remove = ctx.is_queue || ctx.playlist_name.is_some();
    let total_len = ctx.tracks.len();
    ScrollArea::vertical()
        .id_salt("main_track_list")
        .show(ui, |ui| {
            for (idx, track) in visible {
                let is_current = if ctx.is_queue {
                    ctx.current_index == idx as isize
                } else {
                    ctx.current_key == Some(track.unique_key().as_str())
                };
                if let Some(row_act) = render_track_row(
                    ui,
                    artwork,
                    idx,
                    total_len,
                    track,
                    is_current,
                    is_current && ctx.is_loading_audio,
                    !ctx.is_queue,
                    ctx.is_queue && !is_filtered,
                    can_remove,
                ) {
                    action = Some(row_act);
                }
            }
        });

    action
}

fn render_hero_banner(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    full_rect: Rect,
    ctx: &mut TrackListContext<'_>,
    action: &mut Option<TrackListAction>,
) {
    let banner_rect = Rect::from_min_size(
        Pos2::new(full_rect.left(), ui.cursor().top()),
        Vec2::new(full_rect.width(), 196.0),
    );
    paint_vertical_gradient(ui, banner_rect, ctx.hero_color, Palette::MAIN, 0.0);

    ui.allocate_new_ui(
        egui::UiBuilder::new().max_rect(banner_rect.shrink2(Vec2::new(22.0, 18.0))),
        |ui| {
            ui.horizontal(|ui| {
                let first_art = ctx.tracks.first().map(|t| t.artwork.as_str());
                let is_fav = ctx.playlist_name == Some("Favoritas");
                draw_playlist_tile(
                    ui,
                    artwork,
                    first_art,
                    is_fav,
                    ctx.is_queue,
                    Vec2::splat(144.0),
                    8.0,
                );
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(ctx.eyebrow)
                            .size(11.0)
                            .strong()
                            .color(Palette::TEXT),
                    );
                    ui.label(
                        RichText::new(ctx.heading)
                            .size(34.0)
                            .strong()
                            .color(Palette::TEXT),
                    );
                    ui.add_space(6.0);
                    let total_secs: f64 = ctx.tracks.iter().map(|t| t.duration.max(0.0)).sum();
                    let mins = (total_secs / 60.0).round() as u64;
                    let meta = if mins > 0 {
                        format!("{} faixa(s)  •  {} min", ctx.tracks.len(), mins)
                    } else {
                        format!("{} faixa(s)", ctx.tracks.len())
                    };
                    ui.label(RichText::new(meta).size(12.5).color(Palette::TEXT_MUTED));
                });
            });
        },
    );
    ui.advance_cursor_after_rect(banner_rect);

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(22.0);
        if !ctx.tracks.is_empty() {
            let play_btn = ui.add(
                egui::Button::new(RichText::new("▶").size(22.0).color(Color32::BLACK))
                    .fill(Palette::ACCENT)
                    .rounding(Rounding::same(26.0))
                    .min_size(Vec2::splat(52.0)),
            );
            if play_btn.on_hover_text("Tocar tudo").clicked() {
                *action = Some(TrackListAction::PlayAll);
            }
            ui.add_space(10.0);
            if pill_button(ui, "+ Adicionar à fila", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                *action = Some(TrackListAction::AddAllToQueue);
            }
        }
        if ctx.is_queue
            && !ctx.tracks.is_empty()
            && pill_button(ui, "Limpar fila", Palette::PANEL_ALT, Palette::TEXT).clicked()
        {
            *action = Some(TrackListAction::ClearQueue);
        }
        if let Some(pl_name) = ctx.playlist_name {
            if pl_name != "Favoritas" {
                if pill_button(ui, "Renomear", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                    *action = Some(TrackListAction::RenamePlaylist(pl_name.to_string()));
                }
                if pill_button(ui, "Excluir playlist", Palette::DANGER, Palette::TEXT).clicked() {
                    *action = Some(TrackListAction::DeletePlaylist(pl_name.to_string()));
                }
            }
        }

        if !ctx.tracks.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(22.0);
                egui::Frame::none()
                    .fill(Palette::PANEL_ALT)
                    .rounding(Rounding::same(16.0))
                    .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                Vec2::new(160.0, 20.0),
                                egui::TextEdit::singleline(ctx.filter_query)
                                    .frame(false)
                                    .hint_text("Filtrar nesta lista..."),
                            );
                            if !ctx.filter_query.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("✕")
                                                .size(11.0)
                                                .color(Palette::TEXT_MUTED),
                                        )
                                        .fill(Color32::TRANSPARENT),
                                    )
                                    .clicked()
                            {
                                ctx.filter_query.clear();
                            }
                        });
                    });
            });
        }
    });
    ui.add_space(12.0);
}

fn render_search_header(
    ui: &mut Ui,
    ctx: &TrackListContext<'_>,
    action: &mut Option<TrackListAction>,
) {
    ui.horizontal(|ui| {
        ui.add_space(22.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(ctx.heading)
                    .size(24.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            let sub = if ctx.is_searching {
                "Buscando no catálogo...".to_string()
            } else {
                format!("{} resultado(s)", ctx.tracks.len())
            };
            ui.label(RichText::new(sub).size(12.5).color(Palette::TEXT_MUTED));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(22.0);
            if !ctx.tracks.is_empty() {
                if pill_button(ui, "▶ Tocar tudo", Palette::ACCENT, Color32::BLACK).clicked() {
                    *action = Some(TrackListAction::PlayAll);
                }
                if pill_button(ui, "+ Fila", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                    *action = Some(TrackListAction::AddAllToQueue);
                }
            }
        });
    });
    ui.add_space(10.0);
}

fn render_table_header(ui: &mut Ui, full_rect: Rect) {
    ui.horizontal(|ui| {
        ui.add_space(26.0);
        ui.add_sized(
            Vec2::new(28.0, 20.0),
            egui::Label::new(RichText::new("#").size(11.5).color(Palette::TEXT_DIM)),
        );
        ui.add_space(8.0);
        ui.label(RichText::new("TÍTULO").size(11.0).strong().color(Palette::TEXT_DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(32.0);
            ui.label(RichText::new("🕒").size(12.0).color(Palette::TEXT_DIM));
            ui.add_space(135.0);
        });
    });
    ui.add_space(4.0);
    let sep_y = ui.cursor().top();
    ui.painter().line_segment(
        [
            Pos2::new(full_rect.left() + 20.0, sep_y),
            Pos2::new(full_rect.right() - 20.0, sep_y),
        ],
        Stroke::new(1.0_f32, Palette::BORDER),
    );
    ui.add_space(6.0);
}

#[allow(clippy::too_many_arguments)]
fn render_track_row(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    idx: usize,
    total_len: usize,
    track: &Track,
    is_current: bool,
    is_loading: bool,
    show_add_queue: bool,
    can_reorder: bool,
    can_remove: bool,
) -> Option<TrackListAction> {
    let mut action = None;
    let row_w = (ui.available_width() - 28.0).max(300.0);

    ui.horizontal(|ui| {
        ui.add_space(14.0);
        let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, 54.0), Sense::hover());
        let hovered = ui.rect_contains_pointer(row_rect);

        if is_current {
            ui.painter()
                .rect_filled(row_rect, Rounding::same(6.0), Palette::ROW_CURRENT);
        } else if hovered {
            ui.painter()
                .rect_filled(row_rect, Rounding::same(6.0), Palette::ROW_HOVER);
        }

        // Non-overlapping single-click zone for the track info (left side)
        let actions_reserve = if can_reorder { 300.0 } else { 250.0 };
        let play_zone_rect = Rect::from_min_max(
            row_rect.min,
            Pos2::new(
                (row_rect.right() - actions_reserve).max(row_rect.left() + 120.0),
                row_rect.bottom(),
            ),
        );
        let play_zone_resp = ui.interact(
            play_zone_rect,
            ui.id().with(("track_play_zone", idx)),
            Sense::click(),
        );
        if play_zone_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if play_zone_resp.clicked() {
            action = Some(TrackListAction::PlayTrack(idx, track.clone()));
        }

        let inner = row_rect.shrink2(Vec2::new(10.0, 6.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal(|ui| {
                if is_loading {
                    ui.add_sized(Vec2::new(24.0, 40.0), egui::Spinner::new().size(14.0));
                } else {
                    let idx_text = if is_current {
                        "♪".to_string()
                    } else if hovered {
                        "▶".to_string()
                    } else {
                        format!("{}", idx + 1)
                    };
                    let idx_col = if is_current || hovered {
                        Palette::ACCENT
                    } else {
                        Palette::TEXT_DIM
                    };
                    ui.add_sized(
                        Vec2::new(24.0, 40.0),
                        egui::Label::new(RichText::new(idx_text).size(13.0).color(idx_col)),
                    );
                }

                draw_artwork(ui, artwork, &track.artwork, Vec2::splat(40.0), 4.0);
                ui.add_space(10.0);

                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - actions_reserve).max(140.0));
                    ui.add(
                        egui::Label::new(
                            RichText::new(&track.title)
                                .size(14.0)
                                .strong()
                                .color(if is_current {
                                    Palette::ACCENT
                                } else {
                                    Palette::TEXT
                                }),
                        )
                        .truncate(),
                    );
                    let sub = if track.album.is_empty() {
                        track.artist.clone()
                    } else {
                        format!("{}  •  {}", track.artist, track.album)
                    };
                    ui.add(
                        egui::Label::new(RichText::new(sub).size(12.0).color(Palette::TEXT_MUTED))
                            .truncate(),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if can_remove
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("🗑").size(13.0).color(Palette::TEXT_MUTED),
                                )
                                .fill(Color32::TRANSPARENT),
                            )
                            .on_hover_text("Remover")
                            .clicked()
                    {
                        action = Some(TrackListAction::RemoveTrack(idx));
                    }
                    if can_reorder {
                        ui.add_enabled_ui(idx + 1 < total_len, |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("↓").size(13.0).color(Palette::TEXT_MUTED),
                                    )
                                    .fill(Color32::TRANSPARENT),
                                )
                                .on_hover_text("Mover para baixo")
                                .clicked()
                            {
                                action = Some(TrackListAction::MoveQueueTrack(idx, 1));
                            }
                        });
                        ui.add_enabled_ui(idx > 0, |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("↑").size(13.0).color(Palette::TEXT_MUTED),
                                    )
                                    .fill(Color32::TRANSPARENT),
                                )
                                .on_hover_text("Mover para cima")
                                .clicked()
                            {
                                action = Some(TrackListAction::MoveQueueTrack(idx, -1));
                            }
                        });
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+ Playlist")
                                    .size(11.5)
                                    .color(Palette::TEXT_MUTED),
                            )
                            .fill(Palette::PANEL_ALT)
                            .rounding(Rounding::same(12.0)),
                        )
                        .on_hover_text("Adicionar a uma playlist")
                        .clicked()
                    {
                        action = Some(TrackListAction::AddTrackToPlaylist(track.clone()));
                    }
                    if show_add_queue
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Fila").size(11.5).color(Palette::TEXT_MUTED),
                                )
                                .fill(Palette::PANEL_ALT)
                                .rounding(Rounding::same(12.0)),
                            )
                            .on_hover_text("Adicionar à fila")
                            .clicked()
                    {
                        action = Some(TrackListAction::AddTrackToQueue(track.clone()));
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("▶").size(12.5).color(Palette::TEXT),
                            )
                            .fill(Color32::TRANSPARENT),
                        )
                        .on_hover_text("Tocar agora")
                        .clicked()
                    {
                        action = Some(TrackListAction::PlayTrack(idx, track.clone()));
                    }
                    if track.duration > 0.0 {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(fmt_time(track.duration))
                                .size(12.0)
                                .color(Palette::TEXT_DIM),
                        );
                    }
                });
            });
        });
    });

    action
}
