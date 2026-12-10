use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Repetir: desativado",
            Self::All => "Repetir: todas",
            Self::One => "Repetir: uma",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub video_id: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_artist")]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub artwork: String,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default)]
    pub webpage_url: String,
    #[serde(default)]
    pub url: String,
}

fn default_title() -> String {
    "Sem título".to_string()
}

fn default_artist() -> String {
    "Artista desconhecido".to_string()
}

fn default_source() -> String {
    "online".to_string()
}

impl Track {
    pub fn normalize(mut self) -> Option<Self> {
        self.id = self.id.trim().to_string();
        self.video_id = self.video_id.trim().to_string();
        self.title = self.title.trim().to_string();
        if self.title.is_empty() {
            self.title = default_title();
        }
        self.artist = self.artist.trim().to_string();
        if self.artist.is_empty() {
            self.artist = default_artist();
        }
        self.album = self.album.trim().to_string();
        self.source = self.source.trim().to_string();
        if self.source.is_empty() {
            self.source = default_source();
        }
        if self.webpage_url.is_empty() && !self.url.is_empty() {
            self.webpage_url = self.url.clone();
        } else if self.url.is_empty() && !self.webpage_url.is_empty() {
            self.url = self.webpage_url.clone();
        }

        let mut vid = if !self.video_id.is_empty() {
            self.video_id.clone()
        } else {
            self.id.clone()
        };

        if vid.starts_with("http") {
            vid = extract_youtube_id(&vid).unwrap_or_default();
        }
        if vid.is_empty() && !self.webpage_url.is_empty() {
            if let Some(extracted) = extract_youtube_id(&self.webpage_url) {
                vid = extracted;
            }
        }

        let is_yt = is_valid_youtube_id(&vid)
            || self.webpage_url.to_lowercase().contains("youtube.com")
            || self.webpage_url.to_lowercase().contains("youtu.be")
            || matches!(self.source.to_lowercase().as_str(), "youtube" | "yt");

        if !is_yt {
            if self.id.is_empty() && self.title.is_empty() {
                return None;
            }
            if self.id.is_empty() {
                self.id = format!("{}:{}:{}", self.source, self.title, self.artist);
            }
            self.video_id = String::new();
            return Some(self);
        }

        let valid_vid = if is_valid_youtube_id(&vid) {
            vid
        } else {
            extract_youtube_id(&self.webpage_url).unwrap_or_default()
        };

        if valid_vid.is_empty() && self.webpage_url.is_empty() && self.title.is_empty() {
            return None;
        }

        if self.webpage_url.is_empty() && !valid_vid.is_empty() {
            self.webpage_url = format!("https://www.youtube.com/watch?v={}", valid_vid);
            self.url = self.webpage_url.clone();
        }
        if self.artwork.is_empty() && !valid_vid.is_empty() {
            self.artwork = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", valid_vid);
        }

        self.video_id = valid_vid.clone();
        if self.id.is_empty() {
            self.id = if !valid_vid.is_empty() {
                valid_vid
            } else {
                format!("{}:{}:{}", self.source, self.title, self.artist)
            };
        }
        Some(self)
    }

    pub fn unique_key(&self) -> String {
        if !self.video_id.is_empty() {
            return self.video_id.clone();
        }
        if !self.id.is_empty() {
            return self.id.clone();
        }
        format!("{}::{}", self.title.to_lowercase(), self.artist.to_lowercase())
    }

    pub fn watch_url(&self) -> String {
        if is_valid_youtube_id(&self.video_id) {
            return format!("https://www.youtube.com/watch?v={}", self.video_id);
        }
        youtube_watch_url(&self.webpage_url)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerState {
    #[serde(default = "default_volume")]
    pub volume: u8,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub repeat_mode: RepeatMode,
    #[serde(default)]
    pub queue: Vec<Track>,
    #[serde(default = "default_index")]
    pub current_index: isize,
    #[serde(default)]
    pub playlists: BTreeMap<String, Vec<Track>>,
    #[serde(default = "default_playlist_name")]
    pub current_playlist_name: String,
    #[serde(default)]
    pub mini_player: bool,
    #[serde(default)]
    pub video_window: bool,
    #[serde(default)]
    pub position_seconds: f64,
    #[serde(default)]
    pub recent_tracks: Vec<Track>,
    #[serde(default)]
    pub artist_plays: BTreeMap<String, u32>,
}

fn default_volume() -> u8 {
    crate::config::DEFAULT_VOLUME
}

fn default_index() -> isize {
    -1
}

fn default_playlist_name() -> String {
    "Fila".to_string()
}

impl Default for PlayerState {
    fn default() -> Self {
        let mut playlists = BTreeMap::new();
        playlists.insert("Favoritas".to_string(), Vec::new());
        Self {
            volume: crate::config::DEFAULT_VOLUME,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
            queue: Vec::new(),
            current_index: -1,
            playlists,
            current_playlist_name: "Fila".to_string(),
            mini_player: false,
            video_window: false,
            position_seconds: 0.0,
            recent_tracks: Vec::new(),
            artist_plays: BTreeMap::new(),
        }
    }
}

pub fn fmt_time(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds.floor() as u64
    } else {
        0
    };
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{}:{:02}", m, s)
    }
}

pub fn safe_name(text: &str, fallback: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: String = collapsed.chars().take(120).collect();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

pub fn is_valid_youtube_id(value: &str) -> bool {
    let v = value.trim();
    v.len() == 11
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !v.chars().all(|c| c.is_ascii_digit())
}

pub fn extract_youtube_id(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        return None;
    }
    if is_valid_youtube_id(u) {
        return Some(u.to_string());
    }
    for marker in ["?v=", "&v=", "youtu.be/", "/shorts/", "/embed/"] {
        if let Some(pos) = u.find(marker) {
            let rest = &u[pos + marker.len()..];
            let candidate: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .take(11)
                .collect();
            if is_valid_youtube_id(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn youtube_watch_url(video_id_or_url: &str) -> String {
    let val = video_id_or_url.trim();
    if val.is_empty() {
        return String::new();
    }
    if let Some(vid) = extract_youtube_id(val) {
        return format!("https://www.youtube.com/watch?v={}", vid);
    }
    if val.starts_with("http://") || val.starts_with("https://") {
        let lower = val.to_lowercase();
        if lower.contains("youtube.com/") || lower.contains("youtu.be/") {
            return String::new();
        }
        return val.to_string();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fmt_time() {
        assert_eq!(fmt_time(0.0), "0:00");
        assert_eq!(fmt_time(65.0), "1:05");
        assert_eq!(fmt_time(3661.0), "1:01:01");
    }

    #[test]
    fn test_youtube_id_extraction() {
        assert!(is_valid_youtube_id("dQw4w9WgXcQ"));
        assert!(!is_valid_youtube_id("12345678901"));
        assert_eq!(
            extract_youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_id("https://youtu.be/dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".to_string())
        );
    }

    #[test]
    fn test_track_normalize_itunes_and_youtube() {
        let itunes = Track {
            id: "itunes:123".to_string(),
            video_id: String::new(),
            title: "  Song Name ".to_string(),
            artist: " Artist ".to_string(),
            album: String::new(),
            duration: 210.0,
            artwork: String::new(),
            source: "itunes".to_string(),
            webpage_url: String::new(),
            url: String::new(),
        }
        .normalize()
        .unwrap();
        assert_eq!(itunes.title, "Song Name");
        assert_eq!(itunes.video_id, "");

        let yt = Track {
            id: String::new(),
            video_id: String::new(),
            title: "Video".to_string(),
            artist: "Channel".to_string(),
            album: String::new(),
            duration: 180.0,
            artwork: String::new(),
            source: "youtube".to_string(),
            webpage_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            url: String::new(),
        }
        .normalize()
        .unwrap();
        assert_eq!(yt.video_id, "dQw4w9WgXcQ");
        assert!(yt.artwork.contains("dQw4w9WgXcQ"));
    }
}
