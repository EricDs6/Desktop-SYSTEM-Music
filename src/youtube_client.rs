use crate::config::cache_dir;
use crate::discovery::fold_text;
use crate::models::{extract_youtube_id, is_valid_youtube_id, safe_name, Track};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const INNERTUBE_SEARCH_URL: &str = "https://www.youtube.com/youtubei/v1/search?prettyPrint=false";
#[cfg(feature = "bundled-bins")]
const BUNDLED_YT_DLP: &[u8] = include_bytes!("../bundled_bins/yt-dlp.exe");
#[cfg(feature = "bundled-bins")]
const BUNDLED_FFMPEG: &[u8] = include_bytes!("../bundled_bins/ffmpeg.exe");

/// Max size of the audio cache before old files are pruned (2 GiB).
pub const CACHE_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

static YT_DLP: OnceLock<Option<YtDlpInvocation>> = OnceLock::new();
static FFMPEG: OnceLock<Option<PathBuf>> = OnceLock::new();
static DOWNLOAD_LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();

fn yt_dlp() -> Option<&'static YtDlpInvocation> {
    YT_DLP.get_or_init(resolve_yt_dlp).as_ref()
}

fn ffmpeg() -> Option<&'static PathBuf> {
    FFMPEG.get_or_init(resolve_ffmpeg).as_ref()
}

/// Per-video lock so the prefetch thread and the main loader never download the same file at once.
fn download_lock(video_id: &str) -> Arc<Mutex<()>> {
    let map = DOWNLOAD_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(video_id.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn is_temp_artifact(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".part") || lower.ends_with(".ytdl") || lower.ends_with(".tmp") || lower.contains(".part-frag")
}

fn touch(path: &Path) {
    if let Ok(f) = fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// Delete stale temporary files and the least recently used audio files when the cache exceeds `max_bytes`.
pub fn prune_cache(max_bytes: u64) {
    let Ok(entries) = fs::read_dir(cache_dir()) else {
        return;
    };
    let now = SystemTime::now();
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(now);
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if is_temp_artifact(name) {
            let old = now.duration_since(modified).map(|d| d.as_secs() > 3600).unwrap_or(false);
            if old {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        files.push((path, meta.len(), modified));
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|f| f.2);
    for (path, size, _) in files {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

#[cfg(feature = "bundled-bins")]
fn extract_bundled_bin(filename: &str, bytes: &[u8]) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join("spotify_player_bin");
    let _ = fs::create_dir_all(&dir);
    let target = dir.join(filename);
    if target.is_file() {
        if let Ok(meta) = fs::metadata(&target) {
            if meta.len() == bytes.len() as u64 {
                return Some(target);
            }
        }
    }
    let tmp = dir.join(format!("{}.part", filename));
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, &target);
        if target.is_file() {
            return Some(target);
        }
    }
    let _ = fs::remove_file(&tmp);
    None
}

#[derive(Debug, Clone)]
enum YtDlpInvocation {
    Binary(PathBuf),
    PythonModule { exe: String, prefix_args: Vec<String> },
}

impl YtDlpInvocation {
    fn command(&self, args: &[String]) -> Command {
        let mut cmd = match self {
            Self::Binary(path) => Command::new(path),
            Self::PythonModule { exe, prefix_args } => {
                let mut c = Command::new(exe);
                c.args(prefix_args);
                c
            }
        };
        cmd.args(args);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
}

#[derive(Debug, Deserialize)]
struct YtDlpEntry {
    id: Option<String>,
    title: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    webpage_url: Option<String>,
    url: Option<String>,
    thumbnail: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YtDlpSearchOutput {
    #[serde(default)]
    entries: Vec<YtDlpEntry>,
}

#[derive(Clone)]
pub struct YouTubeClient {
    http: reqwest::blocking::Client,
}

impl YouTubeClient {
    pub fn new() -> Self {
        let _ = fs::create_dir_all(cache_dir());
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());

        Self { http }
    }

    /// Resolve/extract yt-dlp and ffmpeg ahead of time. Blocking: call from a worker thread.
    pub fn warm_up(&self) {
        let _ = yt_dlp();
        let _ = ffmpeg();
    }

    /// Path to ffmpeg (resolved lazily; may block the first time).
    pub fn ffmpeg_path(&self) -> Option<&'static PathBuf> {
        ffmpeg()
    }

    /// Fast pure-Rust YouTube search via Innertube HTTP API, with yt-dlp fallback.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Track>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }

        if let Ok(tracks) = self.search_innertube(q, limit) {
            if !tracks.is_empty() {
                return Ok(tracks);
            }
        }

        self.search_yt_dlp(q, limit)
    }

    fn search_innertube(&self, query: &str, limit: usize) -> Result<Vec<Track>, String> {
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20240726.00.00",
                    "hl": "pt",
                    "gl": "BR"
                }
            },
            "query": query,
            "params": "EgIQAQ%3D%3D"
        });

        let resp = self
            .http
            .post(INNERTUBE_SEARCH_URL)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }

        let val: serde_json::Value = resp.json().map_err(|e| e.to_string())?;
        let mut tracks = Vec::new();
        collect_video_renderers(&val, &mut tracks);

        let mut scored: Vec<(f64, Track)> = tracks
            .into_iter()
            .map(|t| {
                let s = official_score(&t.title, &t.artist, t.duration, query);
                (s, t)
            })
            .collect();

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(scored.into_iter().take(limit).map(|(_, t)| t).collect())
    }

    fn search_yt_dlp(&self, query: &str, limit: usize) -> Result<Vec<Track>, String> {
        let inv = yt_dlp().ok_or_else(|| "yt-dlp não encontrado.".to_string())?;

        let fetch_n = limit.max(6).min(15);
        let search_expr = format!("ytsearch{}:{}", fetch_n, query);
        let args = vec![
            "--dump-single-json".to_string(),
            "--flat-playlist".to_string(),
            "--no-warnings".to_string(),
            "--skip-download".to_string(),
            search_expr,
        ];

        let output = inv
            .command(&args)
            .output()
            .map_err(|e| format!("Falha ao buscar: {}", e))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Erro na busca: {}", err.trim()));
        }

        let parsed: YtDlpSearchOutput = serde_json::from_slice(&output.stdout)
            .map_err(|e| format!("Erro ao ler resultados: {}", e))?;

        let mut scored: Vec<(f64, Track)> = Vec::new();
        for entry in parsed.entries {
            let Some(vid) = entry.id.as_deref().filter(|id| is_valid_youtube_id(id)) else {
                continue;
            };
            let title = entry.title.unwrap_or_else(|| "Sem título".to_string());
            let artist = entry
                .channel
                .or(entry.uploader)
                .unwrap_or_else(|| "Música".to_string());
            let duration = entry.duration.unwrap_or(0.0);
            let artwork = entry
                .thumbnail
                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid));
            let webpage_url = entry
                .webpage_url
                .or(entry.url)
                .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={}", vid));

            let score = official_score(&title, &artist, duration, query);
            let track = Track {
                id: vid.to_string(),
                video_id: vid.to_string(),
                title,
                artist,
                album: String::new(),
                duration,
                artwork,
                source: "youtube".to_string(),
                webpage_url: webpage_url.clone(),
                url: webpage_url,
            };
            scored.push((score, track));
        }

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(scored.into_iter().take(limit).map(|(_, t)| t).collect())
    }

    /// Resolve and download native M4A/audio directly without ffmpeg MP3 re-encoding.
    pub fn resolve_and_download(&self, track: &Track) -> Result<(PathBuf, Track), String> {
        let mut resolved = track.clone();

        if !is_valid_youtube_id(&resolved.video_id) {
            if let Some(vid) = extract_youtube_id(&resolved.webpage_url) {
                resolved.video_id = vid.clone();
                resolved.webpage_url = format!("https://www.youtube.com/watch?v={}", vid);
            } else {
                let query = format!("{} - {} official audio", resolved.artist, resolved.title);
                let candidates = self.search(&query, 6)?;
                let best = pick_best_candidate(&candidates, &resolved)
                    .ok_or_else(|| format!("Áudio não encontrado para '{}'.", resolved.title))?;
                resolved.video_id = best.video_id;
                resolved.webpage_url = best.webpage_url;
                if resolved.duration <= 0.0 {
                    resolved.duration = best.duration;
                }
                if resolved.artwork.is_empty() {
                    resolved.artwork = best.artwork;
                }
            }
        }

        let vid = resolved.video_id.clone();
        let cache = cache_dir();
        let _ = fs::create_dir_all(&cache);

        let base_name = format!(
            "{} - {} [{}]",
            safe_name(&resolved.artist, "artist"),
            safe_name(&resolved.title, "track"),
            vid
        );

        // Serialize work on the same video (main loader vs. prefetch).
        let lock = download_lock(&vid);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());

        // 1. Instant cache hit
        if let Some(cached) = find_cached_audio(&cache, &vid, &base_name) {
            touch(&cached);
            return Ok((cached, resolved));
        }

        // 2. Fast direct M4A download (no MP3 transcoding!)
        let inv = yt_dlp().ok_or_else(|| "yt-dlp não encontrado para baixar o áudio.".to_string())?;

        let out_template = cache.join(format!("{}.%(ext)s", base_name));
        let watch_url = format!("https://www.youtube.com/watch?v={}", vid);

        let mut args = vec![
            "-f".to_string(),
            "bestaudio[ext=m4a]/bestaudio/best".to_string(),
            "--no-playlist".to_string(),
            "--no-warnings".to_string(),
            "--no-mtime".to_string(),
            "-o".to_string(),
            out_template.to_string_lossy().to_string(),
        ];

        if let Some(ffmpeg) = ffmpeg() {
            if let Some(parent) = ffmpeg.parent() {
                args.push("--ffmpeg-location".to_string());
                args.push(parent.to_string_lossy().to_string());
            }
        }

        args.push(watch_url);

        let output = inv
            .command(&args)
            .output()
            .map_err(|e| format!("Falha ao baixar áudio: {}", e))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Erro ao baixar áudio: {}", err.trim()));
        }

        if let Some(downloaded) = find_cached_audio(&cache, &vid, &base_name) {
            Ok((downloaded, resolved))
        } else {
            Err("Áudio baixado, mas arquivo não foi encontrado no cache.".to_string())
        }
    }
}

fn collect_video_renderers(val: &serde_json::Value, out: &mut Vec<Track>) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(vid) = vr.get("videoId").and_then(|v| v.as_str()) {
                    if is_valid_youtube_id(vid) {
                        let title = vr
                            .pointer("/title/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Sem título")
                            .to_string();
                        let artist = vr
                            .pointer("/ownerText/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Música")
                            .to_string();
                        let dur_str = vr
                            .pointer("/lengthText/simpleText")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let duration = parse_duration_str(dur_str);
                        let webpage_url = format!("https://www.youtube.com/watch?v={}", vid);
                        let artwork = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid);

                        out.push(Track {
                            id: vid.to_string(),
                            video_id: vid.to_string(),
                            title,
                            artist,
                            album: String::new(),
                            duration,
                            artwork,
                            source: "youtube".to_string(),
                            webpage_url: webpage_url.clone(),
                            url: webpage_url,
                        });
                    }
                }
            }
            for v in map.values() {
                collect_video_renderers(v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_video_renderers(v, out);
            }
        }
        _ => {}
    }
}

fn parse_duration_str(s: &str) -> f64 {
    let parts: Vec<u64> = s
        .trim()
        .split(':')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, sec] => (*m * 60 + *sec) as f64,
        [h, m, sec] => (*h * 3600 + *m * 60 + *sec) as f64,
        _ => 0.0,
    }
}

fn pick_best_candidate(candidates: &[Track], wanted: &Track) -> Option<Track> {
    candidates
        .iter()
        .max_by(|a, b| {
            let sa = candidate_score(a, wanted);
            let sb = candidate_score(b, wanted);
            sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
        })
        .cloned()
}

fn candidate_score(cand: &Track, wanted: &Track) -> f64 {
    let mut score = official_score(
        &cand.title,
        &cand.artist,
        cand.duration,
        &format!("{} {}", wanted.artist, wanted.title),
    );
    if wanted.duration > 10.0 && cand.duration > 10.0 {
        let diff = (wanted.duration - cand.duration).abs();
        if diff <= 5.0 {
            score += 20.0;
        } else if diff <= 15.0 {
            score += 8.0;
        } else if diff > 60.0 {
            score -= 20.0;
        }
    }
    score
}

fn official_score(title: &str, artist: &str, duration: f64, query: &str) -> f64 {
    let t = fold_text(title);
    let a = fold_text(artist);
    let q = fold_text(query);
    let mut score = 0.0;

    for tok in q.split_whitespace() {
        if t.contains(tok) {
            score += 6.0;
        }
        if a.contains(tok) {
            score += 4.0;
        }
    }
    if a.contains("topic") || t.contains("official audio") || t.contains("official") {
        score += 12.0;
    }
    for bad in ["cover", "karaoke", "tutorial", "reaction", "live", "nightcore", "8d"] {
        if !q.contains(bad) && t.contains(bad) {
            score -= 14.0;
        }
    }
    if duration > 0.0 && (duration < 30.0 || duration > 900.0) {
        score -= 10.0;
    }
    score
}

fn find_cached_audio(cache: &Path, video_id: &str, base_name: &str) -> Option<PathBuf> {
    for ext in ["m4a", "mp3", "wav", "ogg", "flac", "webm", "opus"] {
        let exact = cache.join(format!("{}.{}", base_name, ext));
        if exact.is_file() && fs::metadata(&exact).map(|m| m.len() > 10_000).unwrap_or(false) {
            return Some(exact);
        }
    }
    let marker = format!("[{}]", video_id);
    if let Ok(entries) = fs::read_dir(cache) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.contains(&marker) && !is_temp_artifact(name) {
                    if fs::metadata(&path).map(|m| m.len() > 10_000).unwrap_or(false) {
                        return Some(path);
                    }
                }
            }
        }
    }
    None
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// Resolution order: user override next to the .exe (easy to update) -> bundled copy -> PATH -> Python module.
fn resolve_yt_dlp() -> Option<YtDlpInvocation> {
    if let Some(dir) = exe_dir() {
        for candidate in [dir.join("yt-dlp.exe"), dir.join("bin").join("yt-dlp.exe")] {
            if candidate.is_file() {
                return Some(YtDlpInvocation::Binary(candidate));
            }
        }
    }
    #[cfg(feature = "bundled-bins")]
    if let Some(bundled) = extract_bundled_bin("yt-dlp.exe", BUNDLED_YT_DLP) {
        return Some(YtDlpInvocation::Binary(bundled));
    }
    for bin in ["yt-dlp.exe", "yt-dlp"] {
        if which_exists(bin) {
            return Some(YtDlpInvocation::Binary(PathBuf::from(bin)));
        }
    }
    for (exe, prefix) in [
        ("py", vec!["-3", "-m", "yt_dlp"]),
        ("python", vec!["-m", "yt_dlp"]),
    ] {
        let mut cmd = Command::new(exe);
        cmd.args(&prefix).arg("--version");
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                return Some(YtDlpInvocation::PythonModule {
                    exe: exe.to_string(),
                    prefix_args: prefix.into_iter().map(str::to_string).collect(),
                });
            }
        }
    }
    None
}

fn resolve_ffmpeg() -> Option<PathBuf> {
    if let Some(dir) = exe_dir() {
        for candidate in [
            dir.join("ffmpeg.exe"),
            dir.join("ffmpeg").join("bin").join("ffmpeg.exe"),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    #[cfg(feature = "bundled-bins")]
    if let Some(bundled) = extract_bundled_bin("ffmpeg.exe", BUNDLED_FFMPEG) {
        return Some(bundled);
    }
    for bin in ["ffmpeg.exe", "ffmpeg"] {
        if which_exists(bin) {
            return Some(PathBuf::from(bin));
        }
    }
    for (exe, args) in [
        (
            "py",
            vec![
                "-3",
                "-c",
                "import imageio_ffmpeg; print(imageio_ffmpeg.get_ffmpeg_exe())",
            ],
        ),
        (
            "python",
            vec![
                "-c",
                "import imageio_ffmpeg; print(imageio_ffmpeg.get_ffmpeg_exe())",
            ],
        ),
    ] {
        let mut cmd = Command::new(exe);
        cmd.args(&args);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let pb = PathBuf::from(&p);
                if pb.is_file() {
                    return Some(pb);
                }
            }
        }
    }
    None
}

fn which_exists(bin: &str) -> bool {
    let mut cmd = Command::new("where.exe");
    cmd.arg(bin);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    #[ignore]
    fn test_resolve_debug() {
        let client = YouTubeClient::new();
        let t0 = Instant::now();
        let track = Track {
            id: "itunes:1".to_string(),
            video_id: String::new(),
            title: "Me Desculpa Jay Z (feat. 1LUM3)".to_string(),
            artist: "Baco Exu do Blues".to_string(),
            album: "Bluesman".to_string(),
            duration: 212.0,
            artwork: String::new(),
            source: "itunes".to_string(),
            webpage_url: String::new(),
            url: String::new(),
        };
        let dl_res = client.resolve_and_download(&track);
        println!("resolve_and_download ({:?}): {:?}", t0.elapsed(), dl_res.as_ref().map(|(p, _)| p));
        assert!(dl_res.is_ok());
    }
}
