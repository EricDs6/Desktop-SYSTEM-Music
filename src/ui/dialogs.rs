use crate::config::Palette;
use crate::models::Track;
use crate::ui::pill_button;
use egui::{RichText, Rounding, ScrollArea, Vec2};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum ImportDestination {
    Queue,
    ExistingPlaylist(String),
    NewPlaylist(String),
}

pub struct CreatePlaylistModal {
    pub open: bool,
    pub name: String,
    pub error: Option<String>,
}

impl CreatePlaylistModal {
    pub fn new() -> Self {
        Self {
            open: false,
            name: String::new(),
            error: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<String> {
        if !self.open {
            return None;
        }
        let mut created = None;
        let mut open = self.open;

        egui::Window::new("Nova playlist")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(380.0, 170.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(Palette::PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Escolha um nome para sua nova playlist")
                        .size(12.5)
                        .color(Palette::TEXT_MUTED),
                );
                ui.add_space(8.0);
                let resp = ui.add_sized(
                    Vec2::new(ui.available_width(), 34.0),
                    egui::TextEdit::singleline(&mut self.name).hint_text("Ex: Treino, Rock, Lo-Fi"),
                );
                if let Some(err) = &self.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(11.5).color(Palette::DANGER));
                }
                ui.add_space(14.0);

                let enter_pressed = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if pill_button(ui, "Criar playlist", Palette::ACCENT, egui::Color32::BLACK).clicked()
                        || enter_pressed
                    {
                        let trimmed = self.name.trim().to_string();
                        if trimmed.is_empty() {
                            self.error = Some("Digite um nome válido.".to_string());
                        } else {
                            created = Some(trimmed);
                            self.name.clear();
                            self.error = None;
                        }
                    }
                    if pill_button(ui, "Cancelar", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                        self.open = false;
                        self.name.clear();
                        self.error = None;
                    }
                });
            });

        if !open {
            self.open = false;
        }
        if created.is_some() {
            self.open = false;
        }
        created
    }
}

pub struct RenamePlaylistModal {
    pub open: bool,
    pub old_name: String,
    pub new_name: String,
    pub error: Option<String>,
}

impl RenamePlaylistModal {
    pub fn new() -> Self {
        Self {
            open: false,
            old_name: String::new(),
            new_name: String::new(),
            error: None,
        }
    }

    pub fn open_for(&mut self, name: &str) {
        self.old_name = name.to_string();
        self.new_name = name.to_string();
        self.error = None;
        self.open = true;
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        playlists: &BTreeMap<String, Vec<Track>>,
    ) -> Option<(String, String)> {
        if !self.open {
            return None;
        }
        let mut renamed = None;
        let mut open = self.open;

        egui::Window::new("Renomear playlist")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(380.0, 170.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(Palette::PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("Novo nome para \"{}\"", self.old_name))
                        .size(12.5)
                        .color(Palette::TEXT_MUTED),
                );
                ui.add_space(8.0);
                let resp = ui.add_sized(
                    Vec2::new(ui.available_width(), 34.0),
                    egui::TextEdit::singleline(&mut self.new_name),
                );
                if let Some(err) = &self.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(11.5).color(Palette::DANGER));
                }
                ui.add_space(14.0);

                let enter_pressed =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if pill_button(ui, "Salvar", Palette::ACCENT, egui::Color32::BLACK).clicked()
                        || enter_pressed
                    {
                        let trimmed = self.new_name.trim().to_string();
                        if trimmed.is_empty() {
                            self.error = Some("Digite um nome válido.".to_string());
                        } else if trimmed != self.old_name && playlists.contains_key(&trimmed) {
                            self.error = Some("Já existe uma playlist com esse nome.".to_string());
                        } else {
                            renamed = Some((self.old_name.clone(), trimmed));
                            self.error = None;
                        }
                    }
                    if pill_button(ui, "Cancelar", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                        self.open = false;
                        self.error = None;
                    }
                });
            });

        if !open || renamed.is_some() {
            self.open = false;
        }
        renamed
    }
}

pub struct PlaylistPickerModal {
    pub open: bool,
    pub tracks: Vec<Track>,
    pub new_name: String,
}

impl PlaylistPickerModal {
    pub fn new() -> Self {
        Self {
            open: false,
            tracks: Vec::new(),
            new_name: String::new(),
        }
    }

    pub fn open_for(&mut self, tracks: Vec<Track>) {
        self.tracks = tracks;
        self.new_name.clear();
        self.open = true;
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        playlists: &BTreeMap<String, Vec<Track>>,
    ) -> Option<(ImportDestination, Vec<Track>)> {
        if !self.open {
            return None;
        }
        let mut chosen = None;
        let mut open = self.open;

        egui::Window::new("Adicionar à playlist")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(400.0, 360.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(Palette::PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("{} faixa(s) selecionada(s)", self.tracks.len()))
                        .size(12.5)
                        .color(Palette::TEXT_MUTED),
                );
                ui.add_space(8.0);

                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), 34.0),
                        egui::Button::new(RichText::new("☰  Adicionar à Fila").color(Palette::TEXT))
                            .fill(Palette::PANEL_ALT)
                            .rounding(Rounding::same(8.0)),
                    )
                    .clicked()
                {
                    chosen = Some((ImportDestination::Queue, self.tracks.clone()));
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                    for (name, items) in playlists {
                        let label = format!("♫  {} ({} faixas)", name, items.len());
                        if ui
                            .add_sized(
                                Vec2::new(ui.available_width(), 34.0),
                                egui::Button::new(RichText::new(label).color(Palette::TEXT))
                                    .fill(Palette::PANEL_SOFT)
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            chosen = Some((
                                ImportDestination::ExistingPlaylist(name.clone()),
                                self.tracks.clone(),
                            ));
                        }
                        ui.add_space(4.0);
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        Vec2::new(230.0, 32.0),
                        egui::TextEdit::singleline(&mut self.new_name)
                            .hint_text("Ou criar nova playlist..."),
                    );
                    if pill_button(ui, "Criar +", Palette::ACCENT, egui::Color32::BLACK).clicked() {
                        let trimmed = self.new_name.trim().to_string();
                        if !trimmed.is_empty() {
                            chosen = Some((
                                ImportDestination::NewPlaylist(trimmed),
                                self.tracks.clone(),
                            ));
                        }
                    }
                });
            });

        if !open || chosen.is_some() {
            self.open = false;
        }
        chosen
    }
}

pub struct ImportTxtModal {
    pub open: bool,
    pub file_path: Option<PathBuf>,
    pub dest_mode: usize, // 0 = NewPlaylist, 1 = ExistingPlaylist, 2 = Queue
    pub new_playlist_name: String,
    pub selected_playlist: String,
    pub running: bool,
    pub done_count: usize,
    pub total_count: usize,
    pub status_text: String,
}

pub enum ImportTxtAction {
    Start {
        path: PathBuf,
        destination: ImportDestination,
    },
    Cancel,
}

impl ImportTxtModal {
    pub fn new() -> Self {
        Self {
            open: false,
            file_path: None,
            dest_mode: 0,
            new_playlist_name: "Importadas".to_string(),
            selected_playlist: "Favoritas".to_string(),
            running: false,
            done_count: 0,
            total_count: 0,
            status_text: String::new(),
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        playlists: &BTreeMap<String, Vec<Track>>,
    ) -> Option<ImportTxtAction> {
        if !self.open {
            return None;
        }
        let mut action = None;
        let mut open = self.open;

        egui::Window::new("Importar lista de músicas (.txt)")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(450.0, 310.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(Palette::PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Uma música por linha (ex: Artista - Nome da música)")
                        .size(12.0)
                        .color(Palette::TEXT_MUTED),
                );
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    let path_label = self
                        .file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("Nenhum arquivo selecionado");
                    ui.label(RichText::new(path_label).color(Palette::TEXT));
                    if !self.running
                        && pill_button(ui, "Escolher .txt", Palette::PANEL_ALT, Palette::TEXT).clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Arquivo de texto", &["txt"])
                            .pick_file()
                        {
                            self.file_path = Some(p);
                        }
                    }
                });

                ui.add_space(10.0);
                ui.label(RichText::new("Destino:").size(12.5).strong().color(Palette::TEXT));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.dest_mode, 0, "Nova playlist");
                    ui.radio_value(&mut self.dest_mode, 1, "Playlist existente");
                    ui.radio_value(&mut self.dest_mode, 2, "Fila");
                });

                ui.add_space(6.0);
                if self.dest_mode == 0 {
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 32.0),
                        egui::TextEdit::singleline(&mut self.new_playlist_name)
                            .hint_text("Nome da nova playlist"),
                    );
                } else if self.dest_mode == 1 {
                    if !playlists.contains_key(&self.selected_playlist) {
                        if let Some(first) = playlists.keys().next() {
                            self.selected_playlist = first.clone();
                        }
                    }
                    egui::ComboBox::from_id_salt("import_playlist_combo")
                        .selected_text(&self.selected_playlist)
                        .show_ui(ui, |ui| {
                            for name in playlists.keys() {
                                ui.selectable_value(&mut self.selected_playlist, name.clone(), name);
                            }
                        });
                }

                ui.add_space(12.0);
                if self.running || self.total_count > 0 {
                    let frac = if self.total_count > 0 {
                        self.done_count as f32 / self.total_count as f32
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!("{}/{}", self.done_count, self.total_count)),
                    );
                }
                if !self.status_text.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&self.status_text)
                            .size(11.5)
                            .color(Palette::TEXT_MUTED),
                    );
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if !self.running {
                        let can_start = self.file_path.is_some();
                        ui.add_enabled_ui(can_start, |ui| {
                            if pill_button(ui, "Importar", Palette::ACCENT, egui::Color32::BLACK)
                                .clicked()
                            {
                                if let Some(path) = self.file_path.clone() {
                                    let destination = match self.dest_mode {
                                        0 => ImportDestination::NewPlaylist(
                                            self.new_playlist_name.trim().to_string(),
                                        ),
                                        1 => ImportDestination::ExistingPlaylist(
                                            self.selected_playlist.clone(),
                                        ),
                                        _ => ImportDestination::Queue,
                                    };
                                    action = Some(ImportTxtAction::Start { path, destination });
                                }
                            }
                        });
                    } else if pill_button(ui, "Cancelar", Palette::DANGER, Palette::TEXT).clicked()
                    {
                        action = Some(ImportTxtAction::Cancel);
                    }

                    if pill_button(ui, "Fechar", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                        self.open = false;
                    }
                });
            });

        if !open {
            self.open = false;
        }
        action
    }
}

pub struct ImportSpotifyModal {
    pub open: bool,
    pub url_input: String,
    pub loading: bool,
    pub status_text: String,
    pub error_text: Option<String>,
}

impl ImportSpotifyModal {
    pub fn new() -> Self {
        Self {
            open: false,
            url_input: String::new(),
            loading: false,
            status_text: String::new(),
            error_text: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<String> {
        if !self.open {
            return None;
        }
        let mut submit_url = None;
        let mut open = self.open;

        egui::Window::new("Importar playlist do Spotify")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(470.0, 210.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(Palette::PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Cole o link de uma playlist pública do Spotify (sem login)")
                        .size(12.5)
                        .color(Palette::TEXT_MUTED),
                );
                ui.add_space(10.0);

                let resp = ui.add_sized(
                    Vec2::new(ui.available_width(), 34.0),
                    egui::TextEdit::singleline(&mut self.url_input)
                        .hint_text("https://open.spotify.com/playlist/..."),
                );

                if let Some(err) = &self.error_text {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(11.5).color(Palette::DANGER));
                } else if !self.status_text.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&self.status_text)
                            .size(11.5)
                            .color(Palette::ACCENT),
                    );
                }

                ui.add_space(14.0);
                let enter_pressed =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!self.loading && !self.url_input.trim().is_empty(), |ui| {
                        if pill_button(
                            ui,
                            if self.loading {
                                "Importando..."
                            } else {
                                "Importar playlist"
                            },
                            Palette::ACCENT,
                            egui::Color32::BLACK,
                        )
                        .clicked()
                            || (!self.loading && enter_pressed)
                        {
                            self.error_text = None;
                            submit_url = Some(self.url_input.trim().to_string());
                        }
                    });
                    if pill_button(ui, "Fechar", Palette::PANEL_ALT, Palette::TEXT).clicked() {
                        self.open = false;
                    }
                });
            });

        if !open {
            self.open = false;
        }
        submit_url
    }
}
