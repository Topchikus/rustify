use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use iced::widget::image::Handle;
use iced::Color;
use image::GenericImageView;

fn cache_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("spotify-rust").join("cache").join("covers")
}

fn cache_path_for(url: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    cache_dir().join(format!("v2_{:016x}.img", hasher.finish()))
}

#[derive(Debug, Clone)]
pub struct LoadedCover {
    pub url: String,
    pub full: Handle,
    pub thumb: Option<Handle>,
    pub circle: Option<Handle>,
    pub banner: Option<Handle>,
    pub accent: Option<Color>,
}

/// Computes accent color, a crisp 128x128 Lanczos3 thumbnail, a 256x256 circular avatar,
/// and a blurred atmospheric 640x216 wide banner backdrop.
fn extract_variants(bytes: &[u8]) -> (Option<Color>, Option<Handle>, Option<Handle>, Option<Handle>) {
    let Ok(img) = image::load_from_memory(bytes) else {
        return (None, None, None, None);
    };
    let tiny = img.thumbnail(16, 16);
    let mut r_sum: u64 = 0;
    let mut g_sum: u64 = 0;
    let mut b_sum: u64 = 0;
    let mut count: u64 = 0;

    for (_, _, px) in tiny.pixels() {
        let [r, g, b, a] = px.0;
        if a < 128 {
            continue;
        }
        r_sum += r as u64;
        g_sum += g as u64;
        b_sum += b as u64;
        count += 1;
    }

    let accent = if count > 0 {
        let r = (r_sum as f32 / count as f32) / 255.0;
        let g = (g_sum as f32 / count as f32) / 255.0;
        let b = (b_sum as f32 / count as f32) / 255.0;

        let max_c = r.max(g).max(b);
        let scale = if max_c > 0.58 {
            0.58 / max_c
        } else if max_c < 0.22 {
            1.3
        } else {
            1.0
        };

        Some(Color::from_rgb(
            (r * scale).clamp(0.08, 0.58),
            (g * scale).clamp(0.08, 0.58),
            (b * scale).clamp(0.08, 0.58),
        ))
    } else {
        None
    };

    const THUMB_SZ: u32 = 128;
    let thumb_rgba = img
        .resize_to_fill(THUMB_SZ, THUMB_SZ, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let thumb_handle = Handle::from_rgba(THUMB_SZ, THUMB_SZ, thumb_rgba.into_raw());

    const CIRCLE_SZ: u32 = 256;
    let mut rgba = img
        .resize_to_fill(CIRCLE_SZ, CIRCLE_SZ, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let center = (CIRCLE_SZ as f32 - 1.0) * 0.5;
    let radius = CIRCLE_SZ as f32 * 0.5 - 1.0;
    for (x, y, px) in rgba.enumerate_pixels_mut() {
        let dx = x as f32 - center;
        let dy = y as f32 - center;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist >= radius + 1.0 {
            px[3] = 0;
        } else if dist > radius - 1.0 {
            let cov = ((radius + 1.0 - dist) * 0.5).clamp(0.0, 1.0);
            px[3] = ((px[3] as f32) * cov).round() as u8;
        }
    }
    let circle_handle = Handle::from_rgba(CIRCLE_SZ, CIRCLE_SZ, rgba.into_raw());

    const BAN_W: u32 = 540;
    const BAN_H: u32 = 180;
    let banner_rgba = img
        .resize_to_fill(BAN_W, BAN_H, image::imageops::FilterType::Triangle)
        .blur(7.5)
        .to_rgba8();
    let banner_handle = Handle::from_rgba(BAN_W, BAN_H, banner_rgba.into_raw());

    (accent, Some(thumb_handle), Some(circle_handle), Some(banner_handle))
}

pub async fn load_cover(url: String, proxy_url: String) -> Result<LoadedCover, String> {
    let path = cache_path_for(&url);

    let bytes = if let Ok(cached) = tokio::fs::read(&path).await {
        cached
    } else {
        let http = crate::api::build_http_client(&proxy_url)?;
        let res = http
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Cover download failed: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("HTTP {}", res.status()));
        }
        let downloaded = res
            .bytes()
            .await
            .map_err(|e| format!("Cover read failed: {e}"))?
            .to_vec();

        if let Some(parent) = path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        let _ = tokio::fs::write(&path, &downloaded).await;
        downloaded
    };

    let (accent, thumb, circle, banner) = extract_variants(&bytes);
    let full = Handle::from_bytes(bytes);
    Ok(LoadedCover {
        url,
        full,
        thumb,
        circle,
        banner,
        accent,
    })
}
