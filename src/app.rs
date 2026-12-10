use crate::artwork::ArtworkCache;
use crate::audio::{prepare_playable, AudioPlayer};
use crate::config::{Palette, SAVE_DEBOUNCE_MS, SEARCH_LIMIT};
use crate::discovery::DiscoveryClient;
use crate::models::{PlayerState, RepeatMode, Track};
use crate::spotify_import::{fetch_public_playlist, ImportedSpotifyPlaylist};
use crate::state_store::{load_state, save_state};
use crate::ui::dialogs::{
    CreatePlaylistModal, ImportDestination, ImportSpotifyModal, ImportTxtAction, ImportTxtModal,
    PlaylistPickerModal, RenamePlaylistModal,
};
use crate::ui::home::{render_home_shortcuts, HomeAction, HomeContext, HomeFilter};
use crate::ui::mini_player::{show_mini_player, MiniPlayerAction};
use crate::ui::player_bar::{render_player_bar, PlayerBarAction};
use crate::ui::sidebar::{render_sidebar, ActiveView, SidebarAction};
use crate::ui::top_bar::{render_top_bar, TopBarAction};
use crate::ui::track_list::{render_track_list, TrackListAction, TrackListContext};
use crate::ui::video_window::{show_video_window, VideoWindowAction};
use crate::youtube_client::{prune_cache, YouTubeClient, CACHE_MAX_BYTES};
use egui::{Rounding, Stroke};
use rand::seq::SliceRandom;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

enum AppEvent {
    SearchFinished {
        request_id: u64,
        query: String,
        result: Result<Vec<Track>, String>,
    },
    AudioReady {
        request_id: u64,
        path: PathBuf,
        resolved_track: Track,
    },
    AudioFailed {
        request_id: u64,
        error: String,
    },
    ImportProgress {
        done: usize,
        total: usize,
        last_title: String,
    },
    ImportFinished {
        destination: ImportDestination,
        tracks: Vec<Track>,
        cancelled: bool,
    },
    SpotifyImportFinished {
        result: Result<ImportedSpotifyPlaylist, String>,
    },
    SuggestionsReady {
        tracks: Vec<Track>,
        based_on: String,
    },
}

pub struct SpotifyApp {
    state: PlayerState,
    audio: AudioPlayer,
    discovery: DiscoveryClient,
    youtube: YouTubeClient,
    artwork: ArtworkCache,

    active_view: ActiveView,
    view_history: Vec<ActiveView>,
    view_history_pos: usize,
    home_filter: HomeFilter,
    suggestions: Vec<Track>,
    suggestions_based_on: String,
    is_loading_suggestions: bool,
    search_query: String,
    search_results: Vec<Track>,
    list_filter: String,
    is_searching: bool,
    pending_debounce_at: Option<Instant>,

    is_loading_audio: bool,
    play_request_id: u64,
    last_nonzero_volume: u8,
    pending_resume_pos: Option<f64>,
    shuffle_bag: Vec<usize>,
    play_history: Vec<usize>,
    status_message: String,

    create_playlist_modal: CreatePlaylistModal,
    rename_playlist_modal: RenamePlaylistModal,
    playlist_picker_modal: PlaylistPickerModal,
    import_txt_modal: ImportTxtModal,
    import_spotify_modal: ImportSpotifyModal,
    import_cancel_flag: Option<Arc<AtomicBool>>,

    dirty_since: Option<Instant>,
    event_tx: Sender<AppEvent>,
    event_rx: Receiver<AppEvent>,
}

impl SpotifyApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_style(&cc.egui_ctx);
        let state = load_state();
        let initial_vol = state.volume;
        let pending_resume_pos = if state.current_index >= 0 && state.position_seconds > 1.0 {
            Some(state.position_seconds)
        } else {
            None
        };
        let (event_tx, event_rx) = mpsc::channel();
        let youtube = YouTubeClient::new();

        // Extract bundled tools and trim the audio cache without blocking the first frame.
        {
            let yt = youtube.clone();
            thread::spawn(move || {
                prune_cache(CACHE_MAX_BYTES);
                yt.warm_up();
            });
        }

        let mut app = Self {
            state,
            audio: AudioPlayer::new(initial_vol),
            discovery: DiscoveryClient::new(),
            youtube,
            artwork: ArtworkCache::new(),

            active_view: ActiveView::Search,
            view_history: vec![ActiveView::Search],
            view_history_pos: 0,
            home_filter: HomeFilter::All,
            suggestions: Vec::new(),
            suggestions_based_on: String::new(),
            is_loading_suggestions: false,
            search_query: String::new(),
            search_results: Vec::new(),
            list_filter: String::new(),
            is_searching: false,
            pending_debounce_at: None,

            is_loading_audio: false,
            play_request_id: 0,
            last_nonzero_volume: if initial_vol > 0 { initial_vol } else { 70 },
            pending_resume_pos,
            shuffle_bag: Vec::new(),
            play_history: Vec::new(),
            status_message: "Pronto".to_string(),

            create_playlist_modal: CreatePlaylistModal::new(),
            rename_playlist_modal: RenamePlaylistModal::new(),
            playlist_picker_modal: PlaylistPickerModal::new(),
            import_txt_modal: ImportTxtModal::new(),
            import_spotify_modal: ImportSpotifyModal::new(),
            import_cancel_flag: None,

            dirty_since: None,
            event_tx,
            event_rx,
        };
        app.rebuild_shuffle_bag();
        app.trigger_suggestions();
        app
    }

    fn mark_dirty(&mut self) {
        self.dirty_since = Some(Instant::now());
    }

    fn current_track(&self) -> Option<&Track> {
        if self.state.current_index < 0 {
            return None;
        }
        self.state.queue.get(self.state.current_index as usize)
    }

    fn trigger_search(&mut self, query: String) {
        let q = query.trim().to_string();
        self.pending_debounce_at = None;
        if q.is_empty() {
            // Invalidate any in-flight search so it can't repopulate the cleared results.
            self.discovery.begin_request();
            self.search_results.clear();
            self.is_searching = false;
            return;
        }
        let req_id = self.discovery.begin_request();
        self.is_searching = true;
        self.status_message = format!("Buscando \"{}\"...", q);

        let discovery = self.discovery.clone();
        let youtube = self.youtube.clone();
        let tx = self.event_tx.clone();

        thread::spawn(move || {
            let res = match discovery.search(&q, SEARCH_LIMIT, Some(req_id)) {
                Ok(tracks) if !tracks.is_empty() => Ok(tracks),
                // A newer search superseded this one: don't waste a YouTube request.
                _ if !discovery.is_latest(req_id) => return,
                _ => youtube.search(&q, SEARCH_LIMIT),
            };
            if !discovery.is_latest(req_id) {
                return;
            }
            let _ = tx.send(AppEvent::SearchFinished {
                request_id: req_id,
                query: q,
                result: res,
            });
        });
    }

    fn switch_view(&mut self, view: ActiveView) {
        if self.active_view != view {
            self.list_filter.clear();
            self.active_view = view.clone();
            self.view_history.truncate(self.view_history_pos + 1);
            self.view_history.push(view);
            self.view_history_pos = self.view_history.len() - 1;
        }
    }

    fn go_back(&mut self) {
        if self.view_history_pos > 0 {
            self.view_history_pos -= 1;
            self.list_filter.clear();
            self.active_view = self.view_history[self.view_history_pos].clone();
        }
    }

    fn go_forward(&mut self) {
        if self.view_history_pos + 1 < self.view_history.len() {
            self.view_history_pos += 1;
            self.list_filter.clear();
            self.active_view = self.view_history[self.view_history_pos].clone();
        }
    }

    fn go_home(&mut self) {
        self.search_query.clear();
        self.search_results.clear();
        self.is_searching = false;
        self.pending_debounce_at = None;
        self.switch_view(ActiveView::Search);
    }

    fn trigger_suggestions(&mut self) {
        if self.is_loading_suggestions {
            return;
        }
        self.is_loading_suggestions = true;

        // Build seed artists from listening history, then queue/playlists.
        let mut seeds: Vec<String> = Vec::new();
        let mut artist_counts: Vec<(&String, &u32)> = self.state.artist_plays.iter().collect();
        artist_counts.sort_by(|a, b| b.1.cmp(a.1));
        for (artist, _) in artist_counts.into_iter().take(3) {
            if !artist.is_empty() && !seeds.contains(artist) {
                seeds.push(artist.clone());
            }
        }
        for t in self
            .state
            .recent_tracks
            .iter()
            .chain(self.state.queue.iter())
            .chain(self.state.playlists.values().flat_map(|v| v.iter()))
        {
            if seeds.len() >= 4 {
                break;
            }
            let a = t.artist.trim();
            if !a.is_empty()
                && a != "Artista desconhecido"
                && a != "Música"
                && !seeds.iter().any(|s| s.eq_ignore_ascii_case(a))
            {
                seeds.push(a.to_string());
            }
        }

        let based_on = seeds.first().cloned().unwrap_or_default();
        let exclude: HashSet<String> = self
            .state
            .recent_tracks
            .iter()
            .take(8)
            .map(Track::unique_key)
            .collect();

        let discovery = self.discovery.clone();
        let tx = self.event_tx.clone();
        thread::spawn(move || {
            let tracks = discovery.fetch_suggestions(&seeds, &exclude, 14);
            let _ = tx.send(AppEvent::SuggestionsReady { tracks, based_on });
        });
    }

    fn record_play(&mut self, track: &Track) {
        let key = track.unique_key();
        self.state.recent_tracks.retain(|t| t.unique_key() != key);
        self.state.recent_tracks.insert(0, track.clone());
        self.state.recent_tracks.truncate(24);

        let artist = track.artist.trim();
        if !artist.is_empty() && artist != "Artista desconhecido" && artist != "Música" {
            let count = self.state.artist_plays.entry(artist.to_string()).or_insert(0);
            *count = count.saturating_add(1);
        }
        self.mark_dirty();
    }

    fn rebuild_shuffle_bag(&mut self) {
        let len = self.state.queue.len();
        if !self.state.shuffle || len <= 1 {
            self.shuffle_bag.clear();
            return;
        }
        let mut indices: Vec<usize> = (0..len)
            .filter(|&i| i as isize != self.state.current_index)
            .collect();
        indices.shuffle(&mut rand::thread_rng());
        self.shuffle_bag = indices;
    }

    fn peek_next_index(&self) -> Option<usize> {
        let len = self.state.queue.len();
        if len == 0 {
            return None;
        }
        if self.state.shuffle && len > 1 {
            return self.shuffle_bag.last().copied();
        }
        let cur = if self.state.current_index >= 0 {
            self.state.current_index as usize
        } else {
            return Some(0);
        };
        if cur + 1 < len {
            Some(cur + 1)
        } else if self.state.repeat_mode == RepeatMode::All {
            Some(0)
        } else {
            None
        }
    }

    fn play_queue_index(&mut self, index: usize) {
        let Some(track) = self.state.queue.get(index).cloned() else {
            return;
        };
        let prev = self.state.current_index;
        if prev >= 0 && prev as usize != index {
            self.pending_resume_pos = None;
            self.state.position_seconds = 0.0;
        }
        self.state.current_index = index as isize;
        self.shuffle_bag.retain(|&i| i != index);
        self.mark_dirty();
        self.start_loading_track(track);
    }

    fn play_track_now(&mut self, track: Track) {
        self.pending_resume_pos = None;
        self.state.position_seconds = 0.0;
        let key = track.unique_key();
        if let Some(pos) = self
            .state
            .queue
            .iter()
            .position(|t| t.unique_key() == key)
        {
            self.play_queue_index(pos);
        } else {
            self.state.queue.push(track);
            let idx = self.state.queue.len() - 1;
            self.rebuild_shuffle_bag();
            self.play_queue_index(idx);
        }
    }

    fn start_loading_track(&mut self, track: Track) {
        self.audio.stop();
        self.play_request_id += 1;
        let req_id = self.play_request_id;
        self.is_loading_audio = true;
        self.status_message = format!("Carregando: {} - {}", track.title, track.artist);

        let youtube = self.youtube.clone();
        let tx = self.event_tx.clone();

        thread::spawn(move || {
            // Download + (if needed) ffmpeg transcode happen here, never on the UI thread.
            let msg = match youtube.resolve_and_download(&track).and_then(|(path, resolved)| {
                let ff = youtube.ffmpeg_path().map(|p| p.as_path());
                prepare_playable(&path, ff).map(|playable| (playable, resolved))
            }) {
                Ok((path, resolved_track)) => AppEvent::AudioReady {
                    request_id: req_id,
                    path,
                    resolved_track,
                },
                Err(error) => AppEvent::AudioFailed { request_id: req_id, error },
            };
            let _ = tx.send(msg);
        });
    }

    fn prefetch_next_track(&self) {
        let Some(next_idx) = self.peek_next_index() else {
            return;
        };
        let Some(next_track) = self.state.queue.get(next_idx).cloned() else {
            return;
        };
        let youtube = self.youtube.clone();
        thread::spawn(move || {
            if let Ok((path, _)) = youtube.resolve_and_download(&next_track) {
                let ff = youtube.ffmpeg_path().map(|p| p.as_path());
                let _ = prepare_playable(&path, ff);
            }
        });
    }

    fn toggle_play(&mut self) {
        if self.audio.is_active() {
            self.audio.toggle_pause();
            if !self.audio.is_playing() {
                self.state.position_seconds = self.audio.position_seconds();
                self.mark_dirty();
            }
        } else if self.state.current_index >= 0 {
            self.play_queue_index(self.state.current_index as usize);
        } else if !self.state.queue.is_empty() {
            self.play_queue_index(0);
        }
    }

    fn next_track(&mut self, from_auto_end: bool) {
        let len = self.state.queue.len();
        if len == 0 {
            return;
        }
        let cur = if self.state.current_index >= 0 {
            self.state.current_index as usize
        } else {
            0
        };

        if from_auto_end && self.state.repeat_mode == RepeatMode::One {
            self.play_queue_index(cur);
            return;
        }

        if self.state.shuffle && len > 1 {
            if self.shuffle_bag.is_empty() {
                if self.state.repeat_mode == RepeatMode::All || !from_auto_end {
                    self.rebuild_shuffle_bag();
                } else {
                    self.audio.stop();
                    self.state.position_seconds = 0.0;
                    self.status_message = "Fim da fila".to_string();
                    return;
                }
            }
            if let Some(next) = self.shuffle_bag.pop() {
                if self.play_history.last().copied() != Some(cur) {
                    self.play_history.push(cur);
                }
                self.play_queue_index(next);
                return;
            }
        }

        if cur + 1 < len {
            if self.play_history.last().copied() != Some(cur) {
                self.play_history.push(cur);
            }
            self.play_queue_index(cur + 1);
        } else if self.state.repeat_mode == RepeatMode::All || !from_auto_end {
            if self.play_history.last().copied() != Some(cur) {
                self.play_history.push(cur);
            }
            self.play_queue_index(0);
        } else {
            self.audio.stop();
            self.state.position_seconds = 0.0;
            self.status_message = "Fim da fila".to_string();
        }
    }

    fn prev_track(&mut self) {
        let len = self.state.queue.len();
        if len == 0 {
            return;
        }
        if self.audio.position_seconds() > 3.0 {
            self.audio.seek(0.0);
            self.state.position_seconds = 0.0;
            return;
        }
        if self.state.shuffle {
            while let Some(prev) = self.play_history.pop() {
                if prev < len {
                    self.play_queue_index(prev);
                    return;
                }
            }
        }
        let cur = if self.state.current_index >= 0 {
            self.state.current_index as usize
        } else {
            0
        };
        let prev = if cur == 0 { len - 1 } else { cur - 1 };
        self.play_queue_index(prev);
    }

    fn add_tracks_to_destination(&mut self, dest: ImportDestination, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        let count = tracks.len();
        match dest {
            ImportDestination::Queue => {
                for t in tracks {
                    let k = t.unique_key();
                    if !self.state.queue.iter().any(|q| q.unique_key() == k) {
                        self.state.queue.push(t);
                    }
                }
                if self.state.current_index < 0 && !self.state.queue.is_empty() {
                    self.state.current_index = 0;
                }
                self.rebuild_shuffle_bag();
                self.status_message = format!("{} faixa(s) adicionada(s) à fila", count);
            }
            ImportDestination::ExistingPlaylist(name) => {
                let entry = self.state.playlists.entry(name.clone()).or_default();
                for t in tracks {
                    let k = t.unique_key();
                    if !entry.iter().any(|p| p.unique_key() == k) {
                        entry.push(t);
                    }
                }
                self.status_message = format!("{} faixa(s) adicionada(s) a \"{}\"", count, name);
            }
            ImportDestination::NewPlaylist(raw_name) => {
                let name = if raw_name.trim().is_empty() {
                    "Nova Playlist".to_string()
                } else {
                    raw_name.trim().to_string()
                };
                let entry = self.state.playlists.entry(name.clone()).or_default();
                for t in tracks {
                    let k = t.unique_key();
                    if !entry.iter().any(|p| p.unique_key() == k) {
                        entry.push(t);
                    }
                }
                self.switch_view(ActiveView::Playlist(name.clone()));
                self.status_message = format!("Playlist \"{}\" criada com {} faixa(s)", name, count);
            }
        }
        self.mark_dirty();
    }

    fn export_library_txt(&mut self) {
        let (content, total_tracks) =
            crate::state_store::format_library_txt(&self.state.playlists);
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("biblioteca.txt")
            .add_filter("Arquivo de texto", &["txt"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, content) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("biblioteca.txt");
                self.status_message = format!(
                    "Biblioteca exportada ({} música(s)) em {}",
                    total_tracks, name
                );
            }
            Err(e) => {
                self.status_message = format!("Erro ao exportar biblioteca: {}", e);
            }
        }
    }

    fn start_import_txt(&mut self, path: PathBuf, destination: ImportDestination) {
        let Ok(content) = std::fs::read_to_string(&path) else {
            self.import_txt_modal.status_text = "Erro ao ler o arquivo .txt.".to_string();
            return;
        };
        let lines: Vec<String> = content
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            self.import_txt_modal.status_text = "O arquivo está vazio.".to_string();
            return;
        }

        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.import_cancel_flag = Some(cancel_flag.clone());
        self.import_txt_modal.running = true;
        self.import_txt_modal.done_count = 0;
        self.import_txt_modal.total_count = lines.len();
        self.import_txt_modal.status_text = "Importando...".to_string();

        let discovery = self.discovery.clone();
        let youtube = self.youtube.clone();
        let tx = self.event_tx.clone();

        thread::spawn(move || {
            let total = lines.len();
            let mut imported = Vec::new();
            for (idx, line) in lines.into_iter().enumerate() {
                if cancel_flag.load(Ordering::SeqCst) {
                    let _ = tx.send(AppEvent::ImportFinished {
                        destination,
                        tracks: imported,
                        cancelled: true,
                    });
                    return;
                }
                let found = match discovery.search(&line, 1, None) {
                    Ok(mut v) if !v.is_empty() => Some(v.remove(0)),
                    _ => youtube.search(&line, 1).ok().and_then(|mut v| v.pop()),
                };
                if let Some(t) = found {
                    let _ = tx.send(AppEvent::ImportProgress {
                        done: idx + 1,
                        total,
                        last_title: format!("{} - {}", t.title, t.artist),
                    });
                    imported.push(t);
                } else {
                    let _ = tx.send(AppEvent::ImportProgress {
                        done: idx + 1,
                        total,
                        last_title: format!("Não encontrada: {}", line),
                    });
                }
            }
            let _ = tx.send(AppEvent::ImportFinished {
                destination,
                tracks: imported,
                cancelled: false,
            });
        });
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AppEvent::SearchFinished {
                    request_id,
                    query,
                    result,
                } => {
                    if !self.discovery.is_latest(request_id) {
                        continue;
                    }
                    self.is_searching = false;
                    match result {
                        Ok(tracks) => {
                            self.status_message =
                                format!("{} resultado(s) para \"{}\"", tracks.len(), query);
                            self.search_results = tracks;
                        }
                        Err(err) => {
                            self.status_message = err;
                        }
                    }
                    ctx.request_repaint();
                }
                AppEvent::AudioReady {
                    request_id,
                    path,
                    resolved_track,
                } => {
                    if request_id != self.play_request_id {
                        continue;
                    }
                    self.is_loading_audio = false;
                    if self.state.current_index >= 0 {
                        if let Some(slot) = self.state.queue.get_mut(self.state.current_index as usize)
                        {
                            if slot.video_id.is_empty() {
                                slot.video_id = resolved_track.video_id.clone();
                            }
                            if slot.webpage_url.is_empty() {
                                slot.webpage_url = resolved_track.webpage_url.clone();
                                slot.url = resolved_track.url.clone();
                            }
                        }
                    }
                    let start_pos = self.pending_resume_pos.take().unwrap_or(0.0);
                    match self.audio.play_file(&path, start_pos) {
                        Ok(dur) => {
                            if dur > 0.0 && self.state.current_index >= 0 {
                                if let Some(slot) =
                                    self.state.queue.get_mut(self.state.current_index as usize)
                                {
                                    if slot.duration <= 0.0 {
                                        slot.duration = dur;
                                    }
                                }
                            }
                            self.status_message = format!(
                                "Tocando: {} - {}",
                                resolved_track.title, resolved_track.artist
                            );
                            self.record_play(&resolved_track);
                            self.prefetch_next_track();
                        }
                        Err(err) => {
                            self.status_message = err;
                        }
                    }
                    ctx.request_repaint();
                }
                AppEvent::AudioFailed { request_id, error } => {
                    if request_id != self.play_request_id {
                        continue;
                    }
                    self.is_loading_audio = false;
                    self.status_message = format!("Falha ao carregar: {}", error);
                    ctx.request_repaint();
                }
                AppEvent::ImportProgress {
                    done,
                    total,
                    last_title,
                } => {
                    self.import_txt_modal.done_count = done;
                    self.import_txt_modal.total_count = total;
                    self.import_txt_modal.status_text = last_title;
                    ctx.request_repaint();
                }
                AppEvent::ImportFinished {
                    destination,
                    tracks,
                    cancelled,
                } => {
                    self.import_txt_modal.running = false;
                    self.import_cancel_flag = None;
                    let count = tracks.len();
                    self.add_tracks_to_destination(destination, tracks);
                    self.import_txt_modal.status_text = if cancelled {
                        format!("Importação cancelada ({} adicionadas).", count)
                    } else {
                        format!("Concluído! {} música(s) importada(s).", count)
                    };
                    ctx.request_repaint();
                }
                AppEvent::SpotifyImportFinished { result } => {
                    self.import_spotify_modal.loading = false;
                    match result {
                        Ok(pl) => {
                            let count = pl.tracks.len();
                            let name = pl.name.clone();
                            self.add_tracks_to_destination(
                                ImportDestination::NewPlaylist(pl.name),
                                pl.tracks,
                            );
                            self.import_spotify_modal.status_text =
                                format!("Playlist \"{}\" importada com {} músicas!", name, count);
                            self.import_spotify_modal.url_input.clear();
                            self.import_spotify_modal.open = false;
                        }
                        Err(err) => {
                            self.import_spotify_modal.error_text = Some(err);
                            self.import_spotify_modal.status_text.clear();
                        }
                    }
                    ctx.request_repaint();
                }
                AppEvent::SuggestionsReady { tracks, based_on } => {
                    self.is_loading_suggestions = false;
                    if !tracks.is_empty() {
                        self.suggestions = tracks;
                        self.suggestions_based_on = based_on;
                    }
                    ctx.request_repaint();
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space) {
                self.toggle_play();
            } else if i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowRight) {
                self.next_track(false);
            } else if i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowLeft) {
                self.prev_track();
            } else if i.key_pressed(egui::Key::ArrowRight) {
                let target = self.audio.position_seconds() + 5.0;
                self.audio.seek(target);
            } else if i.key_pressed(egui::Key::ArrowLeft) {
                let target = (self.audio.position_seconds() - 5.0).max(0.0);
                self.audio.seek(target);
            }
        });
    }

    fn handle_player_bar_action(&mut self, action: PlayerBarAction) {
        match action {
            PlayerBarAction::TogglePlay => self.toggle_play(),
            PlayerBarAction::Next => self.next_track(false),
            PlayerBarAction::Prev => self.prev_track(),
            PlayerBarAction::ToggleShuffle => {
                self.state.shuffle = !self.state.shuffle;
                self.rebuild_shuffle_bag();
                self.mark_dirty();
            }
            PlayerBarAction::CycleRepeat => {
                self.state.repeat_mode = self.state.repeat_mode.next();
                self.mark_dirty();
            }
            PlayerBarAction::Seek(sec) => {
                self.audio.seek(sec);
            }
            PlayerBarAction::SetVolume(vol) => {
                self.state.volume = vol;
                if vol > 0 {
                    self.last_nonzero_volume = vol;
                }
                self.audio.set_volume(vol);
                self.mark_dirty();
            }
            PlayerBarAction::ToggleMute => {
                if self.state.volume > 0 {
                    self.last_nonzero_volume = self.state.volume;
                    self.state.volume = 0;
                } else {
                    self.state.volume = self.last_nonzero_volume.max(20);
                }
                self.audio.set_volume(self.state.volume);
                self.mark_dirty();
            }
            PlayerBarAction::ToggleMiniPlayer => {
                self.state.mini_player = !self.state.mini_player;
                self.mark_dirty();
            }
            PlayerBarAction::ToggleVideoWindow => {
                self.state.video_window = !self.state.video_window;
                self.mark_dirty();
            }
        }
    }

    fn render_main_content(&mut self, ui: &mut egui::Ui) {
        // Spotify Home quick-access grid + recommendations when Search is empty
        if self.active_view == ActiveView::Search
            && self.search_query.trim().is_empty()
            && self.search_results.is_empty()
        {
            if let Some(act) = render_home_shortcuts(
                ui,
                &mut self.artwork,
                HomeContext {
                    filter: self.home_filter,
                    queue: &self.state.queue,
                    playlists: &self.state.playlists,
                    recent_tracks: &self.state.recent_tracks,
                    suggestions: &self.suggestions,
                    based_on: &self.suggestions_based_on,
                    is_loading_suggestions: self.is_loading_suggestions,
                },
            ) {
                match act {
                    HomeAction::SetFilter(f) => self.home_filter = f,
                    HomeAction::OpenView(v) => self.switch_view(v),
                    HomeAction::PlayView(v) => {
                        match &v {
                            ActiveView::Queue => {
                                if !self.state.queue.is_empty() {
                                    self.play_queue_index(0);
                                }
                            }
                            ActiveView::Playlist(name) => {
                                if let Some(items) = self.state.playlists.get(name).cloned() {
                                    if !items.is_empty() {
                                        self.state.queue = items;
                                        self.play_history.clear();
                                        self.rebuild_shuffle_bag();
                                        self.play_queue_index(0);
                                    }
                                }
                            }
                            ActiveView::Search => {}
                        }
                        self.switch_view(v);
                    }
                    HomeAction::PlayTrack(track) => self.play_track_now(track),
                    HomeAction::QueueTrack(track) => {
                        self.add_tracks_to_destination(ImportDestination::Queue, vec![track]);
                    }
                    HomeAction::RefreshSuggestions => self.trigger_suggestions(),
                }
            }
            return;
        }

        let (eyebrow, heading, tracks, is_queue, playlist_name, hero_color, empty_msg) =
            match &self.active_view {
                ActiveView::Search => (
                    "BUSCA",
                    if self.search_query.trim().is_empty() {
                        "Ouvir agora".to_string()
                    } else {
                        format!("Resultados para \"{}\"", self.search_query.trim())
                    },
                    self.search_results.clone(),
                    false,
                    None,
                    Palette::HERO_GREEN_TOP,
                    "Nenhuma música encontrada para essa busca.",
                ),
                ActiveView::Queue => (
                    "FILA DE REPRODUÇÃO",
                    "Fila".to_string(),
                    self.state.queue.clone(),
                    true,
                    None,
                    Palette::HERO_BLUE_TOP,
                    "A fila está vazia. Busque músicas ou importe um .txt.",
                ),
                ActiveView::Playlist(name) => {
                    let items = self.state.playlists.get(name).cloned().unwrap_or_default();
                    let top = if name == "Favoritas" {
                        Palette::HERO_PURPLE_TOP
                    } else {
                        Palette::HERO_GREEN_TOP
                    };
                    (
                        "PLAYLIST PÚBLICA",
                        name.clone(),
                        items,
                        false,
                        Some(name.clone()),
                        top,
                        "Esta playlist ainda não tem músicas.",
                    )
                }
            };

        let current_key = self.current_track().map(Track::unique_key);
        let list_action = render_track_list(
            ui,
            &mut self.artwork,
            TrackListContext {
                eyebrow,
                heading: &heading,
                tracks: &tracks,
                is_queue,
                playlist_name: playlist_name.as_deref(),
                hero_color,
                is_searching: self.is_searching,
                is_loading_audio: self.is_loading_audio,
                current_index: self.state.current_index,
                current_key: current_key.as_deref(),
                empty_msg,
                filter_query: &mut self.list_filter,
            },
        );

        if let Some(act) = list_action {
            match act {
                TrackListAction::PlayTrack(idx, track) => {
                    if is_queue {
                        self.play_queue_index(idx);
                    } else {
                        self.play_track_now(track);
                    }
                }
                TrackListAction::PlayAll => {
                    self.state.queue = tracks;
                    self.play_history.clear();
                    self.rebuild_shuffle_bag();
                    self.play_queue_index(0);
                }
                TrackListAction::AddAllToQueue => {
                    self.add_tracks_to_destination(ImportDestination::Queue, tracks);
                }
                TrackListAction::ClearQueue => {
                    self.audio.stop();
                    self.play_request_id += 1;
                    self.is_loading_audio = false;
                    self.pending_resume_pos = None;
                    self.state.position_seconds = 0.0;
                    self.state.queue.clear();
                    self.state.current_index = -1;
                    self.shuffle_bag.clear();
                    self.play_history.clear();
                    self.mark_dirty();
                }
                TrackListAction::RenamePlaylist(pl_name) => {
                    self.rename_playlist_modal.open_for(&pl_name);
                }
                TrackListAction::DeletePlaylist(pl_name) => {
                    self.state.playlists.remove(&pl_name);
                    self.switch_view(ActiveView::Search);
                    self.mark_dirty();
                }
                TrackListAction::AddTrackToQueue(track) => {
                    self.add_tracks_to_destination(ImportDestination::Queue, vec![track]);
                }
                TrackListAction::AddTrackToPlaylist(track) => {
                    self.playlist_picker_modal.open_for(vec![track]);
                }
                TrackListAction::MoveQueueTrack(idx, delta) => {
                    self.move_queue_track(idx, delta);
                }
                TrackListAction::RemoveTrack(idx) => {
                    self.remove_track_at(idx, is_queue, playlist_name.as_deref());
                }
            }
        }
    }

    fn move_queue_track(&mut self, idx: usize, delta: isize) {
        let len = self.state.queue.len();
        let target_isize = idx as isize + delta;
        if idx >= len || target_isize < 0 || (target_isize as usize) >= len {
            return;
        }
        let target = target_isize as usize;
        self.state.queue.swap(idx, target);
        let cur = self.state.current_index;
        if cur == idx as isize {
            self.state.current_index = target as isize;
        } else if cur == target as isize {
            self.state.current_index = idx as isize;
        }
        self.rebuild_shuffle_bag();
        self.mark_dirty();
    }

    fn remove_track_at(&mut self, idx: usize, is_queue: bool, playlist_name: Option<&str>) {
        if is_queue {
            if idx < self.state.queue.len() {
                let cur = self.state.current_index;
                self.state.queue.remove(idx);
                if self.state.queue.is_empty() {
                    self.audio.stop();
                    self.state.current_index = -1;
                } else if cur >= 0 && cur as usize == idx {
                    let next_i = idx.min(self.state.queue.len() - 1);
                    if self.audio.is_active() || self.is_loading_audio {
                        self.play_queue_index(next_i);
                    } else {
                        self.state.current_index = next_i as isize;
                    }
                    } else if cur >= 0 && (cur as usize) > idx {
                        self.state.current_index -= 1;
                    }
                    self.rebuild_shuffle_bag();
                    self.play_history.clear();
                    self.mark_dirty();
                }
            } else if let Some(pl_name) = playlist_name {
            if let Some(items) = self.state.playlists.get_mut(pl_name) {
                if idx < items.len() {
                    items.remove(idx);
                    self.mark_dirty();
                }
            }
        }
    }
}

impl eframe::App for SpotifyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.artwork.poll(ctx);
        self.process_events(ctx);
        self.handle_shortcuts(ctx);

        // Debounced search
        if let Some(at) = self.pending_debounce_at {
            if Instant::now() >= at {
                let q = self.search_query.clone();
                self.trigger_search(q);
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }

        // Auto-advance on track finish
        if self.audio.is_finished() {
            self.next_track(true);
        }

        // Repaint smoothly while playing or loading
        if self.audio.is_playing() || self.is_loading_audio || self.is_searching {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        // Debounced save
        if let Some(since) = self.dirty_since {
            let wait = Duration::from_millis(SAVE_DEBOUNCE_MS);
            let elapsed = since.elapsed();
            if elapsed >= wait {
                save_state(&self.state);
                self.dirty_since = None;
            } else {
                // Wake up even when idle so the state is actually written.
                ctx.request_repaint_after(wait - elapsed);
            }
        }

        // Global Top Bar (#000000 Spotify style: < > | Home | Search | Imports)
        let is_home = self.active_view == ActiveView::Search
            && self.search_query.trim().is_empty()
            && self.search_results.is_empty();
        let can_back = self.view_history_pos > 0;
        let can_forward = self.view_history_pos + 1 < self.view_history.len();
        let mut top_action = None;
        egui::TopBottomPanel::top("global_top_bar")
            .exact_height(54.0)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(Palette::BG)
                    .stroke(Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(4.0, 6.0)),
            )
            .show(ctx, |ui| {
                top_action = render_top_bar(
                    ui,
                    &mut self.search_query,
                    &self.status_message,
                    is_home,
                    can_back,
                    can_forward,
                );
            });
        if let Some(act) = top_action {
            match act {
                TopBarAction::GoHome => self.go_home(),
                TopBarAction::GoBack => self.go_back(),
                TopBarAction::GoForward => self.go_forward(),
                TopBarAction::SearchChanged => {
                    self.switch_view(ActiveView::Search);
                    self.pending_debounce_at =
                        Some(Instant::now() + Duration::from_millis(320));
                }
                TopBarAction::SearchSubmit(q) => {
                    self.switch_view(ActiveView::Search);
                    self.trigger_search(q);
                }
                TopBarAction::ClearSearch => {
                    self.search_query.clear();
                    self.trigger_search(String::new());
                }
                TopBarAction::OpenImportTxt => {
                    self.import_txt_modal.open = true;
                }
                TopBarAction::OpenImportSpotify => {
                    self.import_spotify_modal.error_text = None;
                    self.import_spotify_modal.status_text.clear();
                    self.import_spotify_modal.open = true;
                }
                TopBarAction::ExportLibraryTxt => {
                    self.export_library_txt();
                }
            }
        }

        // Bottom player bar (#000000 Spotify style)
        let cur_track = self.current_track().cloned();
        let pos = if self.audio.is_active() {
            self.audio.position_seconds()
        } else {
            self.pending_resume_pos.unwrap_or(0.0)
        };
        let dur = {
            let audio_dur = self.audio.duration_seconds();
            if audio_dur > 0.0 {
                audio_dur
            } else {
                cur_track.as_ref().map(|t| t.duration).unwrap_or(0.0)
            }
        };

        let mut bar_action = None;
        egui::TopBottomPanel::bottom("player_bar")
            .exact_height(88.0)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(Palette::PLAYER_BG)
                    .stroke(Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(8.0, 8.0)),
            )
            .show(ctx, |ui| {
                bar_action = render_player_bar(
                    ui,
                    &mut self.artwork,
                    cur_track.as_ref(),
                    self.audio.is_playing(),
                    self.is_loading_audio,
                    pos,
                    dur,
                    self.state.volume,
                    self.state.shuffle,
                    self.state.repeat_mode,
                    self.state.mini_player,
                    self.state.video_window,
                );
            });
        if let Some(act) = bar_action {
            self.handle_player_bar_action(act);
        }

        // Left sidebar (rounded #121212 cards on #000000 gutter)
        let mut side_action = None;
        egui::SidePanel::left("sidebar")
            .exact_width(276.0)
            .resizable(false)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(Palette::BG)
                    .stroke(Stroke::NONE)
                    .inner_margin(egui::Margin {
                        left: 8.0,
                        right: 4.0,
                        top: 8.0,
                        bottom: 4.0,
                    }),
            )
            .show(ctx, |ui| {
                side_action = render_sidebar(
                    ui,
                    &mut self.artwork,
                    &self.active_view,
                    &self.state.playlists,
                    &self.state.queue,
                );
            });
        if let Some(act) = side_action {
            match act {
                SidebarAction::SelectView(v) => self.switch_view(v),
                SidebarAction::OpenCreatePlaylist => self.create_playlist_modal.open = true,
            }
        }

        // Main panel (rounded #121212 card on #000000 gutter)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(Palette::BG)
                    .inner_margin(egui::Margin {
                        left: 4.0,
                        right: 8.0,
                        top: 8.0,
                        bottom: 4.0,
                    }),
            )
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Palette::MAIN)
                    .rounding(Rounding::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(ui.available_height());
                        self.render_main_content(ui);
                    });
            });

        // Modals
        if let Some(new_name) = self.create_playlist_modal.show(ctx) {
            self.state.playlists.entry(new_name.clone()).or_default();
            self.switch_view(ActiveView::Playlist(new_name));
            self.mark_dirty();
        }

        if let Some((old_name, new_name)) = self
            .rename_playlist_modal
            .show(ctx, &self.state.playlists)
        {
            if let Some(tracks) = self.state.playlists.remove(&old_name) {
                self.state.playlists.insert(new_name.clone(), tracks);
                if matches!(&self.active_view, ActiveView::Playlist(p) if p == &old_name) {
                    self.switch_view(ActiveView::Playlist(new_name));
                }
                self.mark_dirty();
            }
        }

        if let Some((dest, tracks)) = self
            .playlist_picker_modal
            .show(ctx, &self.state.playlists)
        {
            self.add_tracks_to_destination(dest, tracks);
        }

        if let Some(act) = self.import_txt_modal.show(ctx, &self.state.playlists) {
            match act {
                ImportTxtAction::Start { path, destination } => {
                    self.start_import_txt(path, destination);
                }
                ImportTxtAction::Cancel => {
                    if let Some(flag) = &self.import_cancel_flag {
                        flag.store(true, Ordering::SeqCst);
                    }
                }
            }
        }

        if let Some(url) = self.import_spotify_modal.show(ctx) {
            self.import_spotify_modal.loading = true;
            self.import_spotify_modal.status_text = "Buscando playlist no Spotify...".to_string();
            let tx = self.event_tx.clone();
            thread::spawn(move || {
                let result = fetch_public_playlist(&url);
                let _ = tx.send(AppEvent::SpotifyImportFinished { result });
            });
        }

        // Secondary viewports: Mini Player & Video Window
        if self.state.mini_player {
            if let Some(act) = show_mini_player(
                ctx,
                &mut self.artwork,
                cur_track.as_ref(),
                self.audio.is_playing(),
                pos,
                dur,
            ) {
                match act {
                    MiniPlayerAction::TogglePlay => self.toggle_play(),
                    MiniPlayerAction::Next => self.next_track(false),
                    MiniPlayerAction::Prev => self.prev_track(),
                    MiniPlayerAction::Seek(sec) => {
                        self.audio.seek(sec);
                    }
                    MiniPlayerAction::RestoreMain | MiniPlayerAction::Close => {
                        self.state.mini_player = false;
                        self.mark_dirty();
                    }
                }
            }
        }

        if self.state.video_window {
            if let Some(act) =
                show_video_window(ctx, &mut self.artwork, cur_track.as_ref(), self.audio.is_playing())
            {
                match act {
                    VideoWindowAction::TogglePlay => self.toggle_play(),
                    VideoWindowAction::Next => self.next_track(false),
                    VideoWindowAction::Prev => self.prev_track(),
                    VideoWindowAction::Close => {
                        self.state.video_window = false;
                        self.mark_dirty();
                    }
                }
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.audio.is_active() {
            self.state.position_seconds = self.audio.position_seconds();
        } else if let Some(pending) = self.pending_resume_pos {
            self.state.position_seconds = pending;
        }
        save_state(&self.state);
    }
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Palette::PANEL;
    visuals.panel_fill = Palette::MAIN;
    visuals.extreme_bg_color = Palette::BG;
    visuals.widgets.inactive.bg_fill = Palette::PANEL_ALT;
    visuals.widgets.hovered.bg_fill = Palette::PANEL_HOVER;
    visuals.widgets.active.bg_fill = Palette::PANEL_ACTIVE;
    visuals.selection.bg_fill = Palette::ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    ctx.set_visuals(visuals);
}
