use crate::config::state_path;
use crate::models::{PlayerState, Track};
use std::collections::BTreeMap;
use std::fs;

pub fn load_state() -> PlayerState {
    let path = state_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PlayerState::default();
    };
    let Ok(mut state) = serde_json::from_str::<PlayerState>(&raw) else {
        return PlayerState::default();
    };

    state.volume = state.volume.min(100);
    state.queue = state
        .queue
        .into_iter()
        .filter_map(Track::normalize)
        .collect();

    if state.queue.is_empty() {
        state.current_index = -1;
    } else if state.current_index < 0 || (state.current_index as usize) >= state.queue.len() {
        state.current_index = 0;
    }

    let mut cleaned_playlists = BTreeMap::new();
    for (name, items) in state.playlists {
        let cleaned: Vec<Track> = items.into_iter().filter_map(Track::normalize).collect();
        cleaned_playlists.insert(name, cleaned);
    }
    cleaned_playlists
        .entry("Favoritas".to_string())
        .or_insert_with(Vec::new);
    state.playlists = cleaned_playlists;

    if state.current_playlist_name.trim().is_empty() {
        state.current_playlist_name = "Fila".to_string();
    }

    state.recent_tracks = state
        .recent_tracks
        .into_iter()
        .filter_map(Track::normalize)
        .take(24)
        .collect();

    state
}

pub fn save_state(state: &PlayerState) {
    let path = state_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = fs::write(path, json);
    }
}

/// Format all playlists in the library as a `.txt` file compatible with `Importar TXT`.
pub fn format_library_txt(playlists: &BTreeMap<String, Vec<Track>>) -> (String, usize) {
    let mut out = String::new();
    let total_playlists = playlists.len();
    let total_tracks: usize = playlists.values().map(Vec::len).sum();

    out.push_str("# Biblioteca do Spotify App\n");
    out.push_str(&format!(
        "# Playlists: {} | Músicas: {}\n",
        total_playlists, total_tracks
    ));

    for (name, tracks) in playlists {
        out.push('\n');
        let label = if tracks.len() == 1 {
            "1 música".to_string()
        } else {
            format!("{} músicas", tracks.len())
        };
        out.push_str(&format!("# Playlist: {} ({})\n", name, label));
        if tracks.is_empty() {
            out.push_str("# (vazia)\n");
            continue;
        }
        for track in tracks {
            let artist = track.artist.trim();
            let title = track.title.trim();
            if artist.is_empty() || artist == "Artista desconhecido" {
                out.push_str(title);
            } else {
                out.push_str(&format!("{} - {}", artist, title));
            }
            out.push('\n');
        }
    }

    (out, total_tracks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(title: &str, artist: &str) -> Track {
        Track {
            id: format!("id:{}", title),
            video_id: String::new(),
            title: title.to_string(),
            artist: artist.to_string(),
            album: String::new(),
            duration: 180.0,
            artwork: String::new(),
            source: "online".to_string(),
            webpage_url: String::new(),
            url: String::new(),
        }
    }

    #[test]
    fn test_format_library_txt_includes_playlists_and_tracks() {
        let mut playlists = BTreeMap::new();
        playlists.insert("Favoritas".to_string(), vec![sample_track("DtMF", "Bad Bunny")]);
        playlists.insert("Vazia".to_string(), vec![]);
        playlists.insert(
            "Treino".to_string(),
            vec![sample_track("Sem Artista", "Artista desconhecido")],
        );

        let (txt, total) = format_library_txt(&playlists);
        assert_eq!(total, 2);
        assert!(txt.contains("# Playlist: Favoritas (1 música)"));
        assert!(txt.contains("Bad Bunny - DtMF"));
        assert!(txt.contains("# Playlist: Vazia (0 músicas)\n# (vazia)"));
        assert!(txt.contains("# Playlist: Treino (1 música)\nSem Artista\n"));
    }
}
