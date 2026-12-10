use egui::Color32;
use std::path::PathBuf;

pub const APP_NAME: &str = "SYSTEM Music";
pub const WINDOW_WIDTH: f32 = 1360.0;
pub const WINDOW_HEIGHT: f32 = 860.0;
pub const MIN_WINDOW_WIDTH: f32 = 1120.0;
pub const MIN_WINDOW_HEIGHT: f32 = 720.0;

pub const DEFAULT_VOLUME: u8 = 70;
pub const SEARCH_LIMIT: usize = 15;
pub const SAVE_DEBOUNCE_MS: u64 = 1200;

pub const MINI_PLAYER_WIDTH: f32 = 360.0;
pub const MINI_PLAYER_HEIGHT: f32 = 175.0;
pub const VIDEO_WINDOW_WIDTH: f32 = 860.0;
pub const VIDEO_WINDOW_HEIGHT: f32 = 620.0;

pub fn state_path() -> PathBuf {
    let legacy = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join("player_state.json");

    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("SYSTEM Music");
        let target = dir.join("player_state.json");
        if !target.exists() && legacy.is_file() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::copy(&legacy, &target);
        }
        return target;
    }

    legacy
}

pub fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("spotify_player_cache")
}

pub struct Palette;

impl Palette {
    // SYSTEM (Windows 11 Fluent / Mica dark monochrome + Fluent Blue)
    pub const BG: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
    pub const SIDEBAR: Color32 = Color32::from_rgb(0x0E, 0x0F, 0x13);
    pub const SIDEBAR_ACTIVE: Color32 = Color32::from_rgb(0x1E, 0x22, 0x2D);
    pub const MAIN: Color32 = Color32::from_rgb(0x0E, 0x0F, 0x13);
    pub const MAIN_ALT: Color32 = Color32::from_rgb(0x14, 0x16, 0x1C);
    pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x16, 0x1C);
    pub const PANEL_ALT: Color32 = Color32::from_rgb(0x1C, 0x1F, 0x28);
    pub const PANEL_SOFT: Color32 = Color32::from_rgb(0x18, 0x1A, 0x22);
    pub const PANEL_HOVER: Color32 = Color32::from_rgb(0x26, 0x2A, 0x36);
    pub const PANEL_ACTIVE: Color32 = Color32::from_rgb(0x30, 0x35, 0x44);
    pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x29, 0x33);
    pub const TEXT: Color32 = Color32::from_rgb(0xF5, 0xF7, 0xFA);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xB4, 0xBC, 0xC8);
    pub const TEXT_DIM: Color32 = Color32::from_rgb(0x7F, 0x88, 0x96);
    pub const ACCENT: Color32 = Color32::from_rgb(0x60, 0xCD, 0xFF);
    pub const ROW_HOVER: Color32 = Color32::from_rgb(0x1D, 0x20, 0x2A);
    pub const ROW_CURRENT: Color32 = Color32::from_rgb(0x14, 0x24, 0x38);
    pub const DANGER: Color32 = Color32::from_rgb(0xE9, 0x14, 0x29);
    pub const SLIDER_BG: Color32 = Color32::from_rgb(0x3A, 0x3F, 0x4D);
    pub const PLAYER_BG: Color32 = Color32::from_rgb(0x08, 0x09, 0x0C);
    pub const HERO_GREEN_TOP: Color32 = Color32::from_rgb(0x12, 0x24, 0x3D);
    pub const HERO_BLUE_TOP: Color32 = Color32::from_rgb(0x14, 0x28, 0x48);
    pub const HERO_PURPLE_TOP: Color32 = Color32::from_rgb(0x26, 0x1C, 0x42);
}
