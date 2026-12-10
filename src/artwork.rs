use crate::config::cache_dir;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const ARTWORK_WORKERS: usize = 4;
const RETRY_COOLDOWN: Duration = Duration::from_secs(30);

struct LoadedImage {
    url: String,
    image: ColorImage,
}

pub struct ArtworkCache {
    textures: HashMap<String, TextureHandle>,
    pending: HashSet<String>,
    failed: HashMap<String, Instant>,
    req_tx: Sender<String>,
    res_rx: Receiver<Result<LoadedImage, String>>,
}

impl ArtworkCache {
    pub fn new() -> Self {
        let disk_dir = artwork_cache_dir();
        let _ = fs::create_dir_all(&disk_dir);

        let (req_tx, req_rx) = mpsc::channel::<String>();
        let (res_tx, res_rx) = mpsc::channel::<Result<LoadedImage, String>>();
        let req_rx = Arc::new(Mutex::new(req_rx));

        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent("SpotifyAppRs/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());

        for _ in 0..ARTWORK_WORKERS {
            let req_rx = Arc::clone(&req_rx);
            let res_tx = res_tx.clone();
            let client = client.clone();
            let disk_dir = disk_dir.clone();
            thread::spawn(move || loop {
                let next = match req_rx.lock() {
                    Ok(rx) => rx.recv(),
                    Err(_) => break,
                };
                let Ok(url) = next else { break };
                let res = fetch_and_decode(&client, &disk_dir, &url);
                if res_tx.send(res).is_err() {
                    break;
                }
            });
        }

        Self {
            textures: HashMap::new(),
            pending: HashSet::new(),
            failed: HashMap::new(),
            req_tx,
            res_rx,
        }
    }

    pub fn poll(&mut self, ctx: &Context) {
        while let Ok(item) = self.res_rx.try_recv() {
            match item {
                Ok(loaded) => {
                    self.pending.remove(&loaded.url);
                    self.failed.remove(&loaded.url);
                    let tex = ctx.load_texture(
                        loaded.url.clone(),
                        loaded.image,
                        TextureOptions::LINEAR,
                    );
                    self.textures.insert(loaded.url, tex);
                    ctx.request_repaint();
                }
                Err(url) => {
                    self.pending.remove(&url);
                    self.failed.insert(url, Instant::now());
                }
            }
        }
    }

    pub fn get(&mut self, url: &str) -> Option<&TextureHandle> {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(tex) = self.textures.get(trimmed) {
            return Some(tex);
        }
        if let Some(failed_at) = self.failed.get(trimmed) {
            if failed_at.elapsed() < RETRY_COOLDOWN {
                return None;
            }
        }
        if !self.pending.contains(trimmed) {
            self.pending.insert(trimmed.to_string());
            let _ = self.req_tx.send(trimmed.to_string());
        }
        None
    }
}

fn artwork_cache_dir() -> PathBuf {
    cache_dir().join("artwork")
}

fn url_cache_key(url: &str) -> String {
    // 64-bit FNV-1a hash for deterministic, collision-resistant cache filenames.
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in url.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}.img", hash)
}

fn fetch_and_decode(
    client: &reqwest::blocking::Client,
    disk_dir: &PathBuf,
    url: &str,
) -> Result<LoadedImage, String> {
    let cache_path = disk_dir.join(url_cache_key(url));
    if let Ok(cached_bytes) = fs::read(&cache_path) {
        if let Ok(img) = image::load_from_memory(&cached_bytes) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            return Ok(LoadedImage {
                url: url.to_string(),
                image: ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw()),
            });
        }
        let _ = fs::remove_file(&cache_path);
    }

    let resp = client.get(url).send().map_err(|_| url.to_string())?;
    if !resp.status().is_success() {
        return Err(url.to_string());
    }
    let bytes = resp.bytes().map_err(|_| url.to_string())?;
    let img = image::load_from_memory(&bytes).map_err(|_| url.to_string())?;
    let _ = fs::write(&cache_path, &bytes);
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = rgba.into_raw();
    Ok(LoadedImage {
        url: url.to_string(),
        image: ColorImage::from_rgba_unmultiplied(size, &pixels),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_url_cache_key_deterministic() {
        let a = url_cache_key("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg");
        let b = url_cache_key("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg");
        let c = url_cache_key("https://i.ytimg.com/vi/other/hqdefault.jpg");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.ends_with(".img"));
    }
}
