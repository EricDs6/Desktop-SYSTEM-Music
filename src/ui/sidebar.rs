use crate::artwork::ArtworkCache;
use crate::config::Palette;
use crate::models::Track;
use crate::ui::draw_playlist_tile;
use egui::{Color32, RichText, Rounding, ScrollArea, Sense, Ui, Vec2};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveView {
    Search,
    Queue,
    Playlist(String),
}

pub enum SidebarAction {
    SelectView(ActiveView),
    OpenCreatePlaylist,
}

pub fn render_sidebar(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    active: &ActiveView,
    playlists: &BTreeMap<String, Vec<Track>>,
    queue: &[Track],
) -> Option<SidebarAction> {
    let mut action = None;

    // Single Spotify Library Card (#121212)
    egui::Frame::none()
        .fill(Palette::SIDEBAR)
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(10.0, 12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height());

            // Library Header ("Sua Biblioteca" + "+ Criar")
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("📚").size(16.0).color(Palette::TEXT_MUTED));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Sua Biblioteca")
                        .size(15.0)
                        .strong()
                        .color(Palette::TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let create_btn = ui.add(
                        egui::Button::new(
                            RichText::new("+ Criar")
                                .size(12.5)
                                .strong()
                                .color(Palette::TEXT),
                        )
                        .fill(Palette::PANEL_ALT)
                        .rounding(Rounding::same(16.0))
                        .min_size(Vec2::new(72.0, 30.0)),
                    );
                    if create_btn.on_hover_text("Criar nova playlist").clicked() {
                        action = Some(SidebarAction::OpenCreatePlaylist);
                    }
                });
            });

            ui.add_space(10.0);

            // Filter chips (Spotify-style pills)
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                for chip in ["Playlists", "Fila"] {
                    let is_queue_chip = chip == "Fila";
                    let selected = (is_queue_chip && *active == ActiveView::Queue)
                        || (!is_queue_chip && matches!(active, ActiveView::Playlist(_)));
                    let (bg, fg) = if selected {
                        (Palette::TEXT, Color32::BLACK)
                    } else {
                        (Palette::PANEL_ALT, Palette::TEXT)
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(chip).size(12.0).strong().color(fg))
                                .fill(bg)
                                .rounding(Rounding::same(14.0))
                                .min_size(Vec2::new(0.0, 28.0)),
                        )
                        .clicked()
                    {
                        if is_queue_chip {
                            action = Some(SidebarAction::SelectView(ActiveView::Queue));
                        } else if let Some(first_pl) = playlists.keys().next() {
                            action = Some(SidebarAction::SelectView(ActiveView::Playlist(
                                first_pl.clone(),
                            )));
                        }
                    }
                }
            });

            ui.add_space(10.0);

            // Library list (Queue + Favoritas + User playlists)
            let avail_h = (ui.available_height() - 8.0).max(80.0);
            ScrollArea::vertical()
                .id_salt("sidebar_playlists")
                .max_height(avail_h)
                .show(ui, |ui| {
                    let queue_art = queue.first().map(|t| t.artwork.as_str());
                    let queue_sub = if queue.len() == 1 {
                        "Fila • 1 música".to_string()
                    } else {
                        format!("Fila • {} músicas", queue.len())
                    };
                    if library_row(
                        ui,
                        artwork,
                        "Fila de reprodução",
                        &queue_sub,
                        queue_art,
                        false,
                        true,
                        *active == ActiveView::Queue,
                    ) {
                        action = Some(SidebarAction::SelectView(ActiveView::Queue));
                    }

                    for (name, tracks) in playlists {
                        let is_active = matches!(active, ActiveView::Playlist(p) if p == name);
                        let is_fav = name == "Favoritas";
                        let first_art = tracks.first().map(|t| t.artwork.as_str());
                        let sub = if tracks.len() == 1 {
                            "Playlist • 1 música".to_string()
                        } else {
                            format!("Playlist • {} músicas", tracks.len())
                        };

                        if library_row(
                            ui,
                            artwork,
                            name,
                            &sub,
                            first_art,
                            is_fav,
                            false,
                            is_active,
                        ) {
                            action = Some(SidebarAction::SelectView(ActiveView::Playlist(
                                name.clone(),
                            )));
                        }
                    }
                });
        });

    action
}

#[allow(clippy::too_many_arguments)]
fn library_row(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    name: &str,
    sub: &str,
    art_url: Option<&str>,
    is_fav: bool,
    is_queue: bool,
    active: bool,
) -> bool {
    let desired = Vec2::new(ui.available_width(), 60.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let hovered = resp.hovered();

    if active || hovered {
        let fill = if active {
            Palette::SIDEBAR_ACTIVE
        } else {
            Palette::PANEL_SOFT
        };
        ui.painter().rect_filled(rect, Rounding::same(8.0), fill);
    }

    let inner_rect = rect.shrink2(Vec2::new(6.0, 6.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.horizontal(|ui| {
            draw_playlist_tile(
                ui,
                artwork,
                art_url,
                is_fav,
                is_queue,
                Vec2::splat(48.0),
                6.0,
            );
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(name)
                            .size(13.5)
                            .strong()
                            .color(if active { Palette::ACCENT } else { Palette::TEXT }),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(RichText::new(sub).size(11.5).color(Palette::TEXT_MUTED))
                        .truncate(),
                );
            });
        });
    });

    resp.clicked()
}
