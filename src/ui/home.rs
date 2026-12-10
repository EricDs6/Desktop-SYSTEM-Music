use crate::artwork::ArtworkCache;
use crate::config::Palette;
use crate::models::Track;
use crate::ui::sidebar::ActiveView;
use crate::ui::{draw_artwork, draw_playlist_tile, paint_vertical_gradient};
use egui::{Color32, Pos2, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HomeFilter {
    #[default]
    All,
    Music,
    Playlists,
}

pub enum HomeAction {
    SetFilter(HomeFilter),
    OpenView(ActiveView),
    PlayView(ActiveView),
    PlayTrack(Track),
    QueueTrack(Track),
    RefreshSuggestions,
}

pub struct HomeContext<'a> {
    pub filter: HomeFilter,
    pub queue: &'a [Track],
    pub playlists: &'a BTreeMap<String, Vec<Track>>,
    pub recent_tracks: &'a [Track],
    pub suggestions: &'a [Track],
    pub based_on: &'a str,
    pub is_loading_suggestions: bool,
}

enum QuickCardTarget {
    View(ActiveView),
    Track(Track),
}

struct QuickCard {
    title: String,
    art: Option<String>,
    is_fav: bool,
    is_queue: bool,
    has_items: bool,
    target: QuickCardTarget,
}

pub fn render_home_shortcuts(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    ctx: HomeContext<'_>,
) -> Option<HomeAction> {
    let mut action: Option<HomeAction> = None;

    let full_rect = ui.max_rect();
    let banner_rect = Rect::from_min_size(
        Pos2::new(full_rect.left(), ui.cursor().top()),
        Vec2::new(full_rect.width(), 140.0),
    );
    paint_vertical_gradient(ui, banner_rect, Palette::HERO_GREEN_TOP, Palette::MAIN, 10.0);

    ScrollArea::vertical().id_salt("home_scroll").show(ui, |ui| {
        ui.add_space(16.0);

        // Top filter chips: Tudo | Músicas | Playlists
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            for (f, label) in [
                (HomeFilter::All, "Tudo"),
                (HomeFilter::Music, "Músicas"),
                (HomeFilter::Playlists, "Playlists"),
            ] {
                let selected = ctx.filter == f;
                let (bg, fg) = if selected {
                    (Palette::TEXT, Color32::BLACK)
                } else {
                    (Palette::PANEL_ALT, Palette::TEXT)
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(12.5).strong().color(fg))
                            .fill(bg)
                            .rounding(Rounding::same(16.0))
                            .min_size(Vec2::new(0.0, 30.0)),
                    )
                    .clicked()
                {
                    action = Some(HomeAction::SetFilter(f));
                }
                ui.add_space(4.0);
            }
        });

        ui.add_space(14.0);

        // Compact 4-column quick-access grid (max 8 tiles, Spotify style)
        let mut quick_cards: Vec<QuickCard> = Vec::new();
        if ctx.filter != HomeFilter::Music {
            quick_cards.push(QuickCard {
                title: "Favoritas".to_string(),
                art: ctx
                    .playlists
                    .get("Favoritas")
                    .and_then(|v| v.first())
                    .map(|t| t.artwork.clone()),
                is_fav: true,
                is_queue: false,
                has_items: ctx
                    .playlists
                    .get("Favoritas")
                    .map(|v| !v.is_empty())
                    .unwrap_or(false),
                target: QuickCardTarget::View(ActiveView::Playlist("Favoritas".to_string())),
            });
            quick_cards.push(QuickCard {
                title: "Fila de reprodução".to_string(),
                art: ctx.queue.first().map(|t| t.artwork.clone()),
                is_fav: false,
                is_queue: true,
                has_items: !ctx.queue.is_empty(),
                target: QuickCardTarget::View(ActiveView::Queue),
            });
            for (name, items) in ctx.playlists {
                if name == "Favoritas" {
                    continue;
                }
                if quick_cards.len() >= 8 {
                    break;
                }
                quick_cards.push(QuickCard {
                    title: name.clone(),
                    art: items.first().map(|t| t.artwork.clone()),
                    is_fav: false,
                    is_queue: false,
                    has_items: !items.is_empty(),
                    target: QuickCardTarget::View(ActiveView::Playlist(name.clone())),
                });
            }
        }
        if ctx.filter != HomeFilter::Playlists {
            for t in ctx.recent_tracks.iter().chain(ctx.suggestions.iter()) {
                if quick_cards.len() >= 8 {
                    break;
                }
                quick_cards.push(QuickCard {
                    title: t.title.clone(),
                    art: Some(t.artwork.clone()),
                    is_fav: false,
                    is_queue: false,
                    has_items: true,
                    target: QuickCardTarget::Track(t.clone()),
                });
            }
        }

        if !quick_cards.is_empty() {
            render_quick_grid(ui, artwork, &quick_cards, &mut action);
            ui.add_space(22.0);
        }

        // Main recommendation section: "Escolhido para você" + "Sugestões para você"
        if ctx.filter != HomeFilter::Playlists {
            render_recommendations_section(ui, artwork, &ctx, &mut action);
            ui.add_space(22.0);
        }

        // "Recentes" row
        if ctx.filter != HomeFilter::Playlists && !ctx.recent_tracks.is_empty() {
            render_square_shelf(
                ui,
                artwork,
                "Recentes",
                ctx.recent_tracks,
                8,
                "home_recent_shelf",
                &mut action,
            );
            ui.add_space(20.0);
        }

        // Extra suggestions shelf when there are more than 4 suggestions
        if ctx.filter != HomeFilter::Playlists && ctx.suggestions.len() > 5 {
            render_square_shelf(
                ui,
                artwork,
                "Descobertas para você",
                &ctx.suggestions[5..],
                8,
                "home_more_suggestions",
                &mut action,
            );
            ui.add_space(20.0);
        }
    });

    action
}

fn render_quick_grid(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    cards: &[QuickCard],
    action: &mut Option<HomeAction>,
) {
    let avail = (ui.available_width() - 40.0).max(400.0);
    let cols = if avail >= 860.0 {
        4
    } else if avail >= 600.0 {
        3
    } else {
        2
    };
    let gap = 8.0;
    let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);

    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.vertical(|ui| {
            for (row_idx, row) in cards.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (col_idx, card) in row.iter().enumerate() {
                        let size = Vec2::new(card_w, 48.0);
                        ui.allocate_ui_with_layout(
                            size,
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_size(size);
                                ui.set_max_size(size);
                                let rect = ui.max_rect();
                                let hovered = ui.rect_contains_pointer(rect);
                                let bg = if hovered {
                                    Palette::PANEL_HOVER
                                } else {
                                    Color32::from_rgba_unmultiplied(0x2A, 0x2A, 0x2A, 0xB8)
                                };
                                ui.painter().rect_filled(rect, Rounding::same(6.0), bg);

                                let click_resp = ui.interact(
                                    rect,
                                    ui.id().with(("quick_card", row_idx, col_idx)),
                                    Sense::click(),
                                );
                                if click_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if click_resp.clicked() {
                                    match &card.target {
                                        QuickCardTarget::View(v) => {
                                            *action = Some(HomeAction::OpenView(v.clone()));
                                        }
                                        QuickCardTarget::Track(t) => {
                                            *action = Some(HomeAction::PlayTrack(t.clone()));
                                        }
                                    }
                                }

                                draw_playlist_tile(
                                    ui,
                                    artwork,
                                    card.art.as_deref(),
                                    card.is_fav,
                                    card.is_queue,
                                    Vec2::splat(48.0),
                                    6.0,
                                );
                                ui.add_space(8.0);
                                let text_w = (card_w - (if hovered && card.has_items { 102.0 } else { 64.0 })).max(50.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(text_w, 48.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&card.title)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(Palette::TEXT),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );

                                if hovered && card.has_items {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.add_space(8.0);
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("▶")
                                                            .size(12.0)
                                                            .color(Color32::BLACK),
                                                    )
                                                    .fill(Palette::ACCENT)
                                                    .rounding(Rounding::same(15.0))
                                                    .min_size(Vec2::splat(30.0)),
                                                )
                                                .clicked()
                                            {
                                                match &card.target {
                                                    QuickCardTarget::View(v) => {
                                                        *action =
                                                            Some(HomeAction::PlayView(v.clone()));
                                                    }
                                                    QuickCardTarget::Track(t) => {
                                                        *action =
                                                            Some(HomeAction::PlayTrack(t.clone()));
                                                    }
                                                }
                                            }
                                        },
                                    );
                                }
                            },
                        );
                    }
                });
                ui.add_space(8.0);
            }
        });
    });
}

fn render_recommendations_section(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    ctx: &HomeContext<'_>,
    action: &mut Option<HomeAction>,
) {
    let avail = (ui.available_width() - 40.0).max(400.0);
    let left_w = (avail * 0.44).clamp(320.0, 440.0);
    let right_w = (avail - left_w - 20.0).max(220.0);

    ui.horizontal(|ui| {
        ui.add_space(20.0);

        // Left: "Escolhido para você" featured card
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.label(
                RichText::new("Escolhido para você")
                    .size(20.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(10.0);

            if let Some(featured) = ctx.suggestions.first() {
                egui::Frame::none()
                    .fill(Palette::PANEL)
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::same(14.0))
                    .show(ui, |ui| {
                        ui.set_width((left_w - 28.0).max(260.0));
                        ui.horizontal(|ui| {
                            draw_artwork(
                                ui,
                                artwork,
                                &featured.artwork,
                                Vec2::splat(136.0),
                                8.0,
                            );
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                let info_w = (left_w - 196.0).max(110.0);
                                ui.set_max_width(info_w);
                                let eyebrow = if ctx.based_on.is_empty() {
                                    "Sugestão para você".to_string()
                                } else {
                                    format!("Baseado em {}", ctx.based_on)
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(eyebrow)
                                            .size(11.0)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&featured.title)
                                            .size(18.0)
                                            .strong()
                                            .color(Palette::TEXT),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&featured.artist)
                                            .size(12.5)
                                            .color(Palette::TEXT_MUTED),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("▶")
                                                    .size(15.0)
                                                    .color(Color32::BLACK),
                                            )
                                            .fill(Palette::TEXT)
                                            .rounding(Rounding::same(18.0))
                                            .min_size(Vec2::splat(36.0)),
                                        )
                                        .on_hover_text("Tocar agora")
                                        .clicked()
                                    {
                                        *action = Some(HomeAction::PlayTrack(featured.clone()));
                                    }
                                    ui.add_space(6.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("+")
                                                    .size(16.0)
                                                    .color(Palette::TEXT_MUTED),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::new(1.0_f32, Palette::TEXT_DIM))
                                            .rounding(Rounding::same(16.0))
                                            .min_size(Vec2::splat(32.0)),
                                        )
                                        .on_hover_text("Adicionar à fila")
                                        .clicked()
                                    {
                                        *action = Some(HomeAction::QueueTrack(featured.clone()));
                                    }
                                });
                            });
                        });
                    });
            } else {
                egui::Frame::none()
                    .fill(Palette::PANEL)
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::same(18.0))
                    .show(ui, |ui| {
                        ui.set_width((left_w - 36.0).max(260.0));
                        ui.set_min_height(136.0);
                        ui.horizontal(|ui| {
                            if ctx.is_loading_suggestions {
                                ui.spinner();
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Buscando sugestões com base no que você ouve...")
                                        .size(13.0)
                                        .color(Palette::TEXT_MUTED),
                                );
                            } else {
                                ui.label(
                                    RichText::new("Toque uma música para receber recomendações.")
                                        .size(13.0)
                                        .color(Palette::TEXT_MUTED),
                                );
                            }
                        });
                    });
            }
        });

        ui.add_space(20.0);

        // Right: "Para você" square album cards
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Sugestões para você")
                        .size(20.0)
                        .strong()
                        .color(Palette::TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Atualizar")
                                    .size(12.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            )
                            .fill(Color32::TRANSPARENT),
                        )
                        .clicked()
                    {
                        *action = Some(HomeAction::RefreshSuggestions);
                    }
                });
            });
            ui.add_space(10.0);

            let slice = if ctx.suggestions.len() > 1 {
                &ctx.suggestions[1..]
            } else {
                &[]
            };
            let max_cards = ((right_w + 12.0) / 146.0).floor().max(1.0) as usize;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (i, track) in slice.iter().take(max_cards).enumerate() {
                    render_square_track_card(
                        ui,
                        artwork,
                        track,
                        134.0,
                        ("home_rec_card", i),
                        action,
                    );
                }
            });
        });
    });
}

fn render_square_shelf(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    title: &str,
    tracks: &[Track],
    max_items: usize,
    salt: &str,
    action: &mut Option<HomeAction>,
) {
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.label(
            RichText::new(title)
                .size(20.0)
                .strong()
                .color(Palette::TEXT),
        );
    });
    ui.add_space(10.0);

    let avail = (ui.available_width() - 40.0).max(300.0);
    let per_row = ((avail + 12.0) / 152.0).floor().max(2.0) as usize;

    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (i, track) in tracks.iter().take(max_items.min(per_row)).enumerate() {
                render_square_track_card(ui, artwork, track, 140.0, (salt, i), action);
            }
        });
    });
}

fn render_square_track_card(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    track: &Track,
    card_w: f32,
    id_salt: (&str, usize),
    action: &mut Option<HomeAction>,
) {
    let card_h = card_w + 54.0;
    let size = Vec2::new(card_w, card_h);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            let rect = ui.max_rect();
            let hovered = ui.rect_contains_pointer(rect);
            if hovered {
                ui.painter()
                    .rect_filled(rect, Rounding::same(8.0), Palette::PANEL_HOVER);
            }

            let resp = ui.interact(rect, ui.id().with(id_salt), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                *action = Some(HomeAction::PlayTrack(track.clone()));
            }

            let inner = rect.shrink(6.0);
            ui.allocate_ui_with_layout(
                inner.size(),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    let art_size = card_w - 12.0;
                    draw_artwork(ui, artwork, &track.artwork, Vec2::splat(art_size), 8.0);
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&track.title)
                                .size(13.0)
                                .strong()
                                .color(Palette::TEXT),
                        )
                        .truncate(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(&track.artist)
                                .size(11.5)
                                .color(Palette::TEXT_MUTED),
                        )
                        .truncate(),
                    );
                },
            );

            if hovered {
                let btn_center = Pos2::new(rect.right() - 26.0, rect.top() + card_w - 28.0);
                let btn_rect = Rect::from_center_size(btn_center, Vec2::splat(36.0));
                ui.painter()
                    .circle_filled(btn_center, 18.0, Palette::ACCENT);
                ui.painter().text(
                    btn_center,
                    egui::Align2::CENTER_CENTER,
                    "▶",
                    egui::FontId::proportional(14.0),
                    Color32::BLACK,
                );
                let play_resp = ui.interact(
                    btn_rect,
                    ui.id().with((id_salt.0, "play", id_salt.1)),
                    Sense::click(),
                );
                if play_resp.clicked() {
                    *action = Some(HomeAction::PlayTrack(track.clone()));
                }
            }
        },
    );
}
