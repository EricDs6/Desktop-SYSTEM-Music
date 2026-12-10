pub mod dialogs;
pub mod home;
pub mod mini_player;
pub mod player_bar;
pub mod sidebar;
pub mod top_bar;
pub mod track_list;
pub mod video_window;

use crate::artwork::ArtworkCache;
use crate::config::Palette;
use egui::{Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};

/// Draw album artwork or a styled musical-note placeholder.
pub fn draw_artwork(ui: &mut Ui, artwork: &mut ArtworkCache, url: &str, size: Vec2, rounding: f32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if let Some(tex) = artwork.get(url) {
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter().rect_filled(
            rect,
            Rounding::same(rounding),
            Palette::PANEL_SOFT,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "♪",
            egui::FontId::proportional((size.y * 0.42).max(14.0)),
            Palette::TEXT_MUTED,
        );
    }
}

/// Draw a Spotify-style playlist/queue cover tile (artwork if available, else themed gradient/icon).
pub fn draw_playlist_tile(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    art_url: Option<&str>,
    is_favorites: bool,
    is_queue: bool,
    size: Vec2,
    rounding: f32,
) {
    if let Some(url) = art_url.filter(|u| !u.trim().is_empty()) {
        if artwork.get(url).is_some() {
            draw_artwork(ui, artwork, url, size, rounding);
            return;
        }
    }

    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let (bg, icon, icon_color) = if is_favorites {
        (Color32::from_rgb(0x5B, 0x46, 0xB8), "♥", Color32::WHITE)
    } else if is_queue {
        (Color32::from_rgb(0x00, 0x78, 0xD4), "☰", Color32::WHITE)
    } else {
        (Palette::PANEL_ALT, "♫", Palette::TEXT_MUTED)
    };
    ui.painter().rect_filled(rect, Rounding::same(rounding), bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional((size.y * 0.44).max(14.0)),
        icon_color,
    );
}

/// Paint a smooth vertical gradient inside `rect` (e.g. Spotify playlist hero header).
pub fn paint_vertical_gradient(ui: &Ui, rect: Rect, top: Color32, bottom: Color32, rounding: f32) {
    let steps = 24usize;
    let step_h = rect.height() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let c = Color32::from_rgb(
            lerp_u8(top.r(), bottom.r(), t),
            lerp_u8(top.g(), bottom.g(), t),
            lerp_u8(top.b(), bottom.b(), t),
        );
        let y0 = rect.top() + i as f32 * step_h;
        let y1 = if i + 1 == steps {
            rect.bottom()
        } else {
            y0 + step_h + 0.5
        };
        let slice = Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1));
        let r = if i == 0 {
            Rounding {
                nw: rounding,
                ne: rounding,
                sw: 0.0,
                se: 0.0,
            }
        } else {
            Rounding::ZERO
        };
        ui.painter().rect_filled(slice, r, c);
    }
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

/// Spotify-style slim progress/volume slider (4px track, white fill -> Spotify green on hover, thumb on hover).
pub fn spotify_slider(ui: &mut Ui, value: &mut f64, max: f64, width: f32) -> egui::Response {
    let height = 16.0;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width.max(40.0), height), Sense::click_and_drag());

    let safe_max = max.max(0.0001);
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let ratio = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
            *value = ratio * safe_max;
            response.mark_changed();
        }
    }

    let ratio = (*value / safe_max).clamp(0.0, 1.0) as f32;
    let hovered = response.hovered() || response.dragged();
    paint_slider(ui, rect, ratio, hovered);
    response
}

/// Value currently being dragged on a [`seek_slider`] (for live time labels), if any.
pub fn seek_preview(ui: &Ui, id: egui::Id) -> Option<f64> {
    ui.data(|d| d.get_temp::<f64>(id))
}

/// Seek bar that previews while dragging and only returns a value on release or click,
/// so the audio backend isn't asked to seek on every frame.
pub fn seek_slider(ui: &mut Ui, id: egui::Id, position: f64, max: f64, width: f32) -> Option<f64> {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width.max(40.0), 16.0), Sense::click_and_drag());
    let safe_max = max.max(0.0001);
    let pointer_value = response
        .interact_pointer_pos()
        .map(|pos| ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * safe_max);

    let mut shown = position;
    let mut commit = None;
    if response.drag_stopped() {
        let v = pointer_value.or_else(|| seek_preview(ui, id));
        ui.data_mut(|d| d.remove::<f64>(id));
        if let Some(v) = v {
            shown = v;
            commit = Some(v);
        }
    } else if response.dragged() {
        if let Some(v) = pointer_value {
            ui.data_mut(|d| d.insert_temp(id, v));
        }
        if let Some(v) = seek_preview(ui, id) {
            shown = v;
        }
    } else if response.clicked() {
        if let Some(v) = pointer_value {
            shown = v;
            commit = Some(v);
        }
    }

    let ratio = (shown / safe_max).clamp(0.0, 1.0) as f32;
    paint_slider(ui, rect, ratio, response.hovered() || response.dragged());
    commit
}

fn paint_slider(ui: &Ui, rect: Rect, ratio: f32, hovered: bool) {
    let track_h = 4.0;
    let track_rect = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), track_h));
    ui.painter().rect_filled(track_rect, Rounding::same(2.0), Palette::SLIDER_BG);

    let fill_w = track_rect.width() * ratio;
    if fill_w > 0.5 {
        let fill_rect = Rect::from_min_size(track_rect.min, Vec2::new(fill_w, track_h));
        let fill_color = if hovered { Palette::ACCENT } else { Palette::TEXT };
        ui.painter().rect_filled(fill_rect, Rounding::same(2.0), fill_color);
    }

    if hovered {
        let thumb_x = track_rect.left() + fill_w;
        ui.painter().circle_filled(
            Pos2::new(thumb_x, track_rect.center().y),
            6.0,
            Palette::TEXT,
        );
    }
}

pub fn pill_button(ui: &mut Ui, label: &str, bg: Color32, fg: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(fg).strong().size(12.5))
            .fill(bg)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(18.0))
            .min_size(Vec2::new(0.0, 32.0)),
    )
}
