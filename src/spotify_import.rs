use crate::models::Track;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ImportedSpotifyPlaylist {
    pub name: String,
    #[allow(dead_code)]
    pub cover_url: String,
    pub tracks: Vec<Track>,
}

/// Extract a Spotify playlist ID from a URL, URI, or raw 22-char ID.
pub fn extract_playlist_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix("spotify:playlist:") {
        let id = rest.split([':', '?']).next().unwrap_or("").trim();
        if is_spotify_id(id) {
            return Some(id.to_string());
        }
    }

    if let Some(pos) = trimmed.find("/playlist/") {
        let rest = &trimmed[pos + "/playlist/".len()..];
        let id = rest.split(['/', '?', '#']).next().unwrap_or("").trim();
        if is_spotify_id(id) {
            return Some(id.to_string());
        }
    }

    if is_spotify_id(trimmed) {
        return Some(trimmed.to_string());
    }

    None
}

fn is_spotify_id(s: &str) -> bool {
    s.len() >= 16 && s.len() <= 32 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Fetch a public Spotify playlist via the embed endpoint (no login or API key required).
pub fn fetch_public_playlist(url_or_id: &str) -> Result<ImportedSpotifyPlaylist, String> {
    let playlist_id = extract_playlist_id(url_or_id)
        .ok_or_else(|| "Link ou ID de playlist do Spotify inválido.".to_string())?;

    let embed_url = format!("https://open.spotify.com/embed/playlist/{}", playlist_id);
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .build()
        .map_err(|e| format!("Erro HTTP: {}", e))?;

    let resp = client
        .get(&embed_url)
        .send()
        .map_err(|e| format!("Falha ao acessar Spotify: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Não foi possível abrir a playlist (HTTP {}). Verifique se ela é pública.",
            resp.status().as_u16()
        ));
    }

    let html = resp
        .text()
        .map_err(|e| format!("Erro ao ler resposta do Spotify: {}", e))?;

    parse_embed_html(&html, &playlist_id)
}

pub fn parse_embed_html(html: &str, playlist_id: &str) -> Result<ImportedSpotifyPlaylist, String> {
    let marker = "__NEXT_DATA__";
    let idx = html
        .find(marker)
        .ok_or_else(|| "Dados da playlist não encontrados na página do Spotify.".to_string())?;
    let start = html[idx..]
        .find('>')
        .map(|off| idx + off + 1)
        .ok_or_else(|| "Tag __NEXT_DATA__ inválida.".to_string())?;
    let end = html[start..]
        .find("</script>")
        .map(|off| start + off)
        .ok_or_else(|| "Fim de __NEXT_DATA__ não encontrado.".to_string())?;

    let root: Value = serde_json::from_str(&html[start..end])
        .map_err(|e| format!("JSON inválido do Spotify: {}", e))?;

    let entity = root
        .pointer("/props/pageProps/state/data/entity")
        .ok_or_else(|| "Estrutura da playlist não encontrada.".to_string())?;

    let name = entity
        .get("name")
        .and_then(|v| v.as_str())
        .or_else(|| entity.get("title").and_then(|v| v.as_str()))
        .unwrap_or("Playlist do Spotify")
        .trim()
        .to_string();

    let cover_url = entity
        .pointer("/coverArt/sources/0/url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let raw_tracks = entity
        .get("trackList")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Nenhuma faixa encontrada nesta playlist.".to_string())?;

    let mut tracks = Vec::with_capacity(raw_tracks.len());
    for item in raw_tracks {
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let artist = item
            .get("subtitle")
            .and_then(|v| v.as_str())
            .unwrap_or("Artista desconhecido")
            .replace('\u{a0}', " ")
            .trim()
            .to_string();
        let duration = item
            .get("duration")
            .and_then(|v| v.as_f64())
            .map(|ms| ms / 1000.0)
            .unwrap_or(0.0);
        let uri = item
            .get("uri")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let id = if uri.is_empty() {
            format!("spotify:{}:{}", playlist_id, tracks.len())
        } else {
            uri
        };

        tracks.push(Track {
            id,
            video_id: String::new(),
            title,
            artist,
            album: name.clone(),
            duration,
            artwork: cover_url.clone(),
            source: "spotify".to_string(),
            webpage_url: String::new(),
            url: String::new(),
        });
    }

    if tracks.is_empty() {
        return Err("A playlist não possui faixas disponíveis.".to_string());
    }

    Ok(ImportedSpotifyPlaylist {
        name,
        cover_url,
        tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_playlist_id() {
        assert_eq!(
            extract_playlist_id("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc123"),
            Some("37i9dQZF1DXcBWIGoYBM5M".to_string())
        );
        assert_eq!(
            extract_playlist_id("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
            Some("37i9dQZF1DXcBWIGoYBM5M".to_string())
        );
        assert_eq!(
            extract_playlist_id("37i9dQZF1DXcBWIGoYBM5M"),
            Some("37i9dQZF1DXcBWIGoYBM5M".to_string())
        );
        assert_eq!(extract_playlist_id("https://example.com/nope"), None);
    }

    #[test]
    fn test_parse_embed_html() {
        let html = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"name":"Minha Mix","coverArt":{"sources":[{"url":"https://i.scdn.co/image/abc"}]},"trackList":[{"title":"DtMF","subtitle":"Bad\u00a0Bunny","duration":237117,"uri":"spotify:track:123"}]}}}}}}</script></html>"#;
        let parsed = parse_embed_html(html, "pl1").unwrap();
        assert_eq!(parsed.name, "Minha Mix");
        assert_eq!(parsed.tracks.len(), 1);
        assert_eq!(parsed.tracks[0].title, "DtMF");
        assert_eq!(parsed.tracks[0].artist, "Bad Bunny");
        assert!((parsed.tracks[0].duration - 237.117).abs() < 0.01);
        assert_eq!(parsed.tracks[0].artwork, "https://i.scdn.co/image/abc");
    }
}
