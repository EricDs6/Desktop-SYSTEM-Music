use crate::models::Track;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ITUNES_SEARCH_URL: &str = "https://itunes.apple.com/search";
const DEFAULT_TTL_SECS: u64 = 180;

const NEGATIVE_TERMS: &[(&str, f64)] = &[
    ("cover", 14.0),
    ("karaoke", 18.0),
    ("instrumental", 12.0),
    ("remix", 10.0),
    ("live", 8.0),
    ("ao vivo", 8.0),
    ("acustico", 8.0),
    ("acoustic", 8.0),
    ("tribute", 16.0),
    ("nightcore", 16.0),
    ("slowed", 14.0),
    ("reverb", 10.0),
    ("8d", 14.0),
    ("sped up", 14.0),
    ("parody", 18.0),
    ("tutorial", 18.0),
    ("lesson", 18.0),
];

#[derive(Debug, Deserialize)]
struct ItunesResponse {
    #[serde(default)]
    results: Vec<ItunesItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItunesItem {
    track_id: Option<u64>,
    track_name: Option<String>,
    artist_name: Option<String>,
    collection_name: Option<String>,
    track_time_millis: Option<u64>,
    artwork_url100: Option<String>,
    artwork_url60: Option<String>,
    track_view_url: Option<String>,
    wrapper_type: Option<String>,
    kind: Option<String>,
}

pub fn fold_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.to_lowercase().chars() {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_alphanumeric() || c.is_whitespace() => c,
            _ => ' ',
        };
        out.push(mapped);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tokens(text: &str) -> Vec<String> {
    fold_text(text)
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn contains_term(haystack: &str, term: &str) -> bool {
    let h = fold_text(haystack);
    let t = fold_text(term);
    if h.is_empty() || t.is_empty() {
        return false;
    }
    format!(" {} ", h).contains(&format!(" {} ", t))
}

fn requested_negative_terms(query: &str) -> HashSet<&'static str> {
    let mut requested = HashSet::new();
    for (term, _) in NEGATIVE_TERMS {
        if contains_term(query, term) {
            requested.insert(*term);
        }
    }
    requested
}

fn relevance_score(query: &str, title: &str, artist: &str, album: &str) -> f64 {
    let q_fold = fold_text(query);
    if q_fold.is_empty() {
        return 0.0;
    }
    let t_fold = fold_text(title);
    let a_fold = fold_text(artist);
    let combined = format!("{} {} {}", t_fold, a_fold, fold_text(album));

    let mut score = 0.0;
    if t_fold == q_fold {
        score += 45.0;
    } else if t_fold.contains(&q_fold) {
        score += 24.0;
    }
    if a_fold == q_fold {
        score += 32.0;
    } else if a_fold.contains(&q_fold) {
        score += 18.0;
    }

    let q_tokens = tokens(&q_fold);
    let mut matched = 0usize;
    for tok in &q_tokens {
        if combined.contains(tok.as_str()) {
            matched += 1;
            if t_fold.contains(tok.as_str()) {
                score += 6.0;
            }
            if a_fold.contains(tok.as_str()) {
                score += 5.0;
            }
        }
    }
    if !q_tokens.is_empty() && matched == q_tokens.len() {
        score += 14.0;
    }
    score
}

fn negative_penalty(query: &str, title: &str, artist: &str, album: &str) -> f64 {
    let requested = requested_negative_terms(query);
    let combined = format!("{} {} {}", title, artist, album);
    let mut penalty = 0.0;
    for (term, weight) in NEGATIVE_TERMS {
        if !requested.contains(term) && contains_term(&combined, term) {
            penalty += *weight;
        }
    }
    penalty
}

struct CacheEntry {
    expires_at: Instant,
    tracks: Vec<Track>,
}

#[derive(Clone)]
pub struct DiscoveryClient {
    http: reqwest::blocking::Client,
    cache: Arc<Mutex<HashMap<String, CacheEntry>>>,
    latest_request_id: Arc<AtomicU64>,
}

impl DiscoveryClient {
    pub fn new() -> Self {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) SpotifyAppRs/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self {
            http,
            cache: Arc::new(Mutex::new(HashMap::new())),
            latest_request_id: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn begin_request(&self) -> u64 {
        self.latest_request_id.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn is_latest(&self, request_id: u64) -> bool {
        self.latest_request_id.load(Ordering::SeqCst) == request_id
    }

    pub fn search(&self, query: &str, limit: usize, request_id: Option<u64>) -> Result<Vec<Track>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }

        if let Some(id) = request_id {
            if !self.is_latest(id) {
                return Err("Busca cancelada.".to_string());
            }
        }

        let cache_key = format!("itunes::{}::{}", fold_text(q), limit);
        if let Ok(guard) = self.cache.lock() {
            if let Some(entry) = guard.get(&cache_key) {
                if Instant::now() < entry.expires_at {
                    return Ok(entry.tracks.clone());
                }
            }
        }

        let fetch_limit = (limit.saturating_mul(2)).clamp(limit.max(1), 50);
        let url = format!(
            "{}?term={}&entity=song&media=music&limit={}&country=BR",
            ITUNES_SEARCH_URL,
            urlencoding::encode(q),
            fetch_limit
        );

        let resp = self
            .http
            .get(&url)
            .send()
            .map_err(|e| format!("Falha ao consultar catálogo: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Erro HTTP {} na busca", resp.status().as_u16()));
        }

        if let Some(id) = request_id {
            if !self.is_latest(id) {
                return Err("Busca cancelada.".to_string());
            }
        }

        let payload: ItunesResponse = resp
            .json()
            .map_err(|e| format!("Resposta inválida do catálogo: {}", e))?;

        let mut scored: Vec<(f64, Track)> = Vec::new();
        let mut seen = HashSet::new();

        for item in payload.results {
            if let Some(wrapper) = item.wrapper_type.as_deref() {
                if wrapper != "track" {
                    continue;
                }
            }
            if let Some(kind) = item.kind.as_deref() {
                if kind != "song" {
                    continue;
                }
            }

            let title = item.track_name.unwrap_or_default().trim().to_string();
            let artist = item.artist_name.unwrap_or_default().trim().to_string();
            let album = item.collection_name.unwrap_or_default().trim().to_string();
            if title.is_empty() || artist.is_empty() {
                continue;
            }

            let dedup = format!("{}::{}", fold_text(&title), fold_text(&artist));
            if !seen.insert(dedup) {
                continue;
            }

            let artwork = item
                .artwork_url100
                .or(item.artwork_url60)
                .unwrap_or_default()
                .replace("100x100bb", "300x300bb")
                .replace("60x60bb", "300x300bb");

            let duration = item
                .track_time_millis
                .map(|ms| ms as f64 / 1000.0)
                .unwrap_or(0.0);

            let id = item
                .track_id
                .map(|tid| format!("itunes:{}", tid))
                .unwrap_or_else(|| format!("itunes:{}:{}", title, artist));

            let track = Track {
                id,
                video_id: String::new(),
                title: title.clone(),
                artist: artist.clone(),
                album: album.clone(),
                duration,
                artwork,
                source: "itunes".to_string(),
                webpage_url: item.track_view_url.clone().unwrap_or_default(),
                url: item.track_view_url.unwrap_or_default(),
            };

            let score = relevance_score(q, &title, &artist, &album)
                - negative_penalty(q, &title, &artist, &album);
            scored.push((score, track));
        }

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let tracks: Vec<Track> = scored.into_iter().take(limit).map(|(_, t)| t).collect();

        if let Ok(mut guard) = self.cache.lock() {
            guard.insert(
                cache_key,
                CacheEntry {
                    expires_at: Instant::now() + Duration::from_secs(DEFAULT_TTL_SECS),
                    tracks: tracks.clone(),
                },
            );
        }

        Ok(tracks)
    }

    /// Fetch diverse track suggestions from a list of seed artists/queries,
    /// interleaving results across seeds and skipping tracks in `exclude_keys`.
    pub fn fetch_suggestions(
        &self,
        seeds: &[String],
        exclude_keys: &HashSet<String>,
        limit: usize,
    ) -> Vec<Track> {
        let fallback = [
            "Pop Brasil".to_string(),
            "Rock Nacional".to_string(),
            "MPB Hits".to_string(),
        ];
        let active_seeds: Vec<&String> = if seeds.is_empty() {
            fallback.iter().collect()
        } else {
            seeds.iter().take(4).collect()
        };

        let mut per_seed: Vec<Vec<Track>> = Vec::with_capacity(active_seeds.len());
        for seed in active_seeds {
            if let Ok(tracks) = self.search(seed, 8, None) {
                if !tracks.is_empty() {
                    per_seed.push(tracks);
                }
            }
        }

        let mut out = Vec::new();
        let mut seen: HashSet<String> = exclude_keys.clone();
        let mut round = 0usize;
        while out.len() < limit {
            let mut added_any = false;
            for bucket in &per_seed {
                if let Some(track) = bucket.get(round) {
                    let key = track.unique_key();
                    if seen.insert(key) {
                        out.push(track.clone());
                        if out.len() >= limit {
                            break;
                        }
                    }
                    added_any = true;
                }
            }
            if !added_any {
                break;
            }
            round += 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fold_and_scoring() {
        assert_eq!(fold_text("São Paulo - Ao Vivo!"), "sao paulo ao vivo");
        let clean = relevance_score("Bohemian Rhapsody", "Bohemian Rhapsody", "Queen", "A Night at the Opera")
            - negative_penalty("Bohemian Rhapsody", "Bohemian Rhapsody", "Queen", "A Night at the Opera");
        let karaoke = relevance_score("Bohemian Rhapsody", "Bohemian Rhapsody (Karaoke)", "Cover Band", "")
            - negative_penalty("Bohemian Rhapsody", "Bohemian Rhapsody (Karaoke)", "Cover Band", "");
        assert!(clean > karaoke);
    }
}
