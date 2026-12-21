use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use sonora_core::cache::artwork::{
    decode_data_url_image, decode_image_downsampled, expand_artwork_template_url,
    load_and_decode_artwork, DecodedImage, MAX_DECODED_ARTWORK_DIM,
};
use sonora_core::theme::adaptive::{extract_palette_from_rgba, Rgb};
use sonora_platform::video_decoder::{
    VideoDecoderConfig, VideoDecoderHandle, VideoPaletteSample, VideoTargetAspect,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use tokio::runtime::Handle as TokioHandle;
use tracing::debug;

pub const MAX_TEXTURE_CACHE_BYTES: usize = 10 * 1024 * 1024; // 10 MiB hard cap
pub const MAX_ACTIVE_TEXTURES: usize = 64;

#[derive(Debug, Clone, Copy)]
pub struct ExtractedHue {
    pub primary: Rgb,
    pub secondary: Rgb,
    pub lower_third: Rgb,
    pub temperature: f32,
}

struct CachedTextureEntry {
    handle: TextureHandle,
    byte_size: usize,
    hue: ExtractedHue,
}

struct DecodedTexturePayload {
    key: String,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    hue: ExtractedHue,
}

/// Bounded LRU artwork texture cache strictly capped at <= 10 MB and <= MAX_ACTIVE_TEXTURES (64) active GPU textures.
/// Supports `https://` (`{w}x{h}`), local file paths, and `data:image/*;base64,...` data URLs.
pub struct TextureCache {
    entries: HashMap<String, CachedTextureEntry>,
    lru_order: VecDeque<String>,
    total_bytes: usize,
    max_bytes: usize,
    max_count: usize,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<Result<DecodedTexturePayload, String>>,
    rx: Receiver<Result<DecodedTexturePayload, String>>,
    http: reqwest::Client,
    tokio: TokioHandle,
    cache_limit_mb: u64,
}

impl TextureCache {
    pub fn new(http: reqwest::Client, tokio: TokioHandle, cache_limit_mb: u64) -> Self {
        Self::with_limits(
            http,
            tokio,
            cache_limit_mb,
            MAX_TEXTURE_CACHE_BYTES,
            MAX_ACTIVE_TEXTURES,
        )
    }

    pub fn with_limits(
        http: reqwest::Client,
        tokio: TokioHandle,
        cache_limit_mb: u64,
        max_bytes: usize,
        max_count: usize,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            entries: HashMap::new(),
            lru_order: VecDeque::new(),
            total_bytes: 0,
            max_bytes: max_bytes.clamp(256 * 1024, MAX_TEXTURE_CACHE_BYTES),
            max_count: max_count.clamp(1, MAX_ACTIVE_TEXTURES),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
            http,
            tokio,
            cache_limit_mb: cache_limit_mb.max(32),
        }
    }

    pub fn active_count(&self) -> usize {
        self.entries.len()
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn set_cache_limit_mb(&mut self, mb: u64) {
        self.cache_limit_mb = mb.max(32);
    }

    /// Drains any background-decoded images and uploads them as `egui::TextureHandle`s.
    pub fn poll_uploads(&mut self, ctx: &Context) -> bool {
        let mut uploaded = false;
        while let Ok(res) = self.rx.try_recv() {
            match res {
                Ok(payload) => {
                    self.in_flight.remove(&payload.key);
                    self.insert_rgba_texture(
                        ctx,
                        payload.key,
                        payload.width,
                        payload.height,
                        &payload.rgba,
                        payload.hue,
                    );
                    uploaded = true;
                }
                Err(failed_key) => {
                    self.in_flight.remove(&failed_key);
                    self.failed.insert(failed_key);
                }
            }
        }
        uploaded
    }

    /// Synchronously inserts an RGBA image (used both after async decode and in `--probe-memory` / tests).
    pub fn insert_rgba_texture(
        &mut self,
        ctx: &Context,
        key: String,
        width: u32,
        height: u32,
        rgba: &[u8],
        hue: ExtractedHue,
    ) {
        let byte_size = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if byte_size == 0 || rgba.len() != byte_size || byte_size > self.max_bytes {
            return;
        }

        if let Some(prev) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.byte_size);
            self.lru_order.retain(|k| k != &key);
        }

        while self.entries.len() >= self.max_count
            || self.total_bytes.saturating_add(byte_size) > self.max_bytes
        {
            let Some(oldest_key) = self.lru_order.pop_front() else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&oldest_key) {
                self.total_bytes = self.total_bytes.saturating_sub(evicted.byte_size);
            }
        }

        let color_img = ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba);
        let handle = ctx.load_texture(
            format!("art:{key}"),
            color_img,
            TextureOptions::LINEAR,
        );

        self.entries.insert(
            key.clone(),
            CachedTextureEntry {
                handle,
                byte_size,
                hue,
            },
        );
        self.lru_order.push_back(key);
        self.total_bytes = self.total_bytes.saturating_add(byte_size);
    }

    /// Requests or returns a cached texture handle plus extracted palette hue.
    /// Returns `None` while the image is being fetched/decoded asynchronously.
    pub fn get_or_request(
        &mut self,
        ctx: &Context,
        raw_url: &str,
        desired_dim: u32,
    ) -> Option<(TextureHandle, ExtractedHue)> {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            return None;
        }

        let dim = desired_dim.clamp(64, MAX_DECODED_ARTWORK_DIM);
        let key = normalize_texture_key(trimmed, dim);

        if self.entries.contains_key(&key) {
            self.touch_lru(&key);
            let entry = self.entries.get(&key)?;
            return Some((entry.handle.clone(), entry.hue));
        }

        if self.failed.contains(&key) || self.in_flight.contains(&key) {
            return None;
        }

        // Inline data URLs decode fast, but still offload to blocking/worker if large.
        self.in_flight.insert(key.clone());
        let tx = self.tx.clone();
        let http = self.http.clone();
        let cache_mb = self.cache_limit_mb;
        let ctx_clone = ctx.clone();
        let url_owned = key.clone();

        self.tokio.spawn(async move {
            let decoded = decode_any_artwork_source(&http, &url_owned, cache_mb, dim).await;
            match decoded {
                Ok(img) => {
                    let (primary, secondary, temperature) =
                        extract_palette_from_rgba(&img.rgba, img.width, img.height);
                    let lower_third = sample_lower_third_rgb(&img.rgba, img.width, img.height);
                    let _ = tx.send(Ok(DecodedTexturePayload {
                        key: url_owned,
                        width: img.width,
                        height: img.height,
                        rgba: img.rgba,
                        hue: ExtractedHue {
                            primary,
                            secondary,
                            lower_third,
                            temperature,
                        },
                    }));
                }
                Err(err) => {
                    debug!(url = %url_owned, error = %err, "Artwork load skipped");
                    let _ = tx.send(Err(url_owned));
                }
            }
            ctx_clone.request_repaint();
        });

        None
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru_order.clear();
        self.total_bytes = 0;
        self.failed.clear();
    }

    fn touch_lru(&mut self, key: &str) {
        if self.lru_order.back().map(String::as_str) == Some(key) {
            return;
        }
        self.lru_order.retain(|k| k != key);
        self.lru_order.push_back(key.to_string());
    }
}

pub fn sample_lower_third_rgb(rgba: &[u8], width: u32, height: u32) -> Rgb {
    if width == 0 || height == 0 || rgba.len() < (width as usize * height as usize * 4) {
        return Rgb::new(28, 28, 30);
    }
    let y_start = (height * 2) / 3;
    let step_x = (width / 32).max(1);
    let step_y = ((height - y_start) / 16).max(1);
    let mut r_sum: u64 = 0;
    let mut g_sum: u64 = 0;
    let mut b_sum: u64 = 0;
    let mut count: u64 = 0;
    let mut y = y_start;
    while y < height {
        let mut x = 0;
        while x < width {
            let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
            if idx + 3 < rgba.len() {
                r_sum += rgba[idx] as u64;
                g_sum += rgba[idx + 1] as u64;
                b_sum += rgba[idx + 2] as u64;
                count += 1;
            }
            x += step_x;
        }
        y += step_y;
    }
    if count == 0 {
        return Rgb::new(28, 28, 30);
    }
    Rgb::new(
        (r_sum / count) as u8,
        (g_sum / count) as u8,
        (b_sum / count) as u8,
    )
}

pub fn normalize_texture_key(raw_url: &str, dim: u32) -> String {
    let trimmed = raw_url.trim();
    if trimmed.starts_with("data:") {
        trimmed.to_string()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        expand_artwork_template_url(trimmed, dim)
    } else {
        trimmed.to_string()
    }
}

async fn decode_any_artwork_source(
    http: &reqwest::Client,
    source: &str,
    cache_limit_mb: u64,
    max_dim: u32,
) -> Result<DecodedImage, String> {
    if source.starts_with("data:") {
        return decode_data_url_image(source, max_dim).map_err(|e| e.to_string());
    }

    if source.starts_with("http://") || source.starts_with("https://") {
        return load_and_decode_artwork(http, source, cache_limit_mb, max_dim)
            .await
            .map_err(|e| e.to_string());
    }

    let local_path = source.strip_prefix("file:///").unwrap_or(source);
    let bytes = tokio::fs::read(Path::new(local_path))
        .await
        .map_err(|e| e.to_string())?;
    decode_image_downsampled(&bytes, max_dim).map_err(|e| e.to_string())
}

/// Single reusable GPU texture slot for `VideoDecoderHandle` (`ArtistView` motion banner / `CinemaMode`).
/// Releases the decoder child process and GPU texture immediately on route leave or disable.
pub struct VideoTextureSlot {
    active_url: Option<String>,
    decoder: Option<VideoDecoderHandle>,
    texture: Option<TextureHandle>,
    last_seq: u64,
    staging: Vec<u8>,
    slot_id: String,
    failed_urls: HashSet<String>,
}

impl VideoTextureSlot {
    pub fn new(slot_id: impl Into<String>) -> Self {
        Self {
            active_url: None,
            decoder: None,
            texture: None,
            last_seq: 0,
            staging: Vec::new(),
            slot_id: slot_id.into(),
            failed_urls: HashSet::new(),
        }
    }

    pub fn update(
        &mut self,
        ctx: &Context,
        target_url: Option<&str>,
        aspect: VideoTargetAspect,
        is_dark_mode: bool,
        prefer_light_text: bool,
        enabled: bool,
    ) -> Option<(TextureHandle, Option<VideoPaletteSample>)> {
        let desired = if enabled {
            target_url.map(str::trim).filter(|s| !s.is_empty())
        } else {
            None
        };

        if self.active_url.as_deref() != desired {
            self.release();
            if let Some(url) = desired {
                if !self.failed_urls.contains(url) {
                    self.active_url = Some(url.to_string());
                    match VideoDecoderHandle::start(
                        url,
                        VideoDecoderConfig {
                            aspect,
                            max_fps: 24,
                            is_dark_mode,
                            prefer_light_text,
                            ffmpeg_bin: None,
                        },
                    ) {
                        Ok(handle) => {
                            self.decoder = Some(handle);
                        }
                        Err(err) => {
                            debug!(url = %url, error = %err, "Video decoder unavailable; using static artwork fallback");
                            self.failed_urls.insert(url.to_string());
                            self.active_url = None;
                        }
                    }
                }
            }
        }

        let decoder = self.decoder.as_ref()?;
        decoder.set_theme_context(is_dark_mode, prefer_light_text);

        let cur_seq = decoder.frame_seq();
        if cur_seq > self.last_seq {
            if let Some((seq, w, h)) = decoder.copy_latest_frame(&mut self.staging) {
                self.last_seq = seq;
                let img = ColorImage::from_rgba_unmultiplied(
                    [w as usize, h as usize],
                    &self.staging,
                );
                match self.texture.as_mut() {
                    Some(tex) => tex.set(img, TextureOptions::LINEAR),
                    None => {
                        self.texture = Some(ctx.load_texture(
                            format!("video:{}", self.slot_id),
                            img,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
            }
        }

        if self.decoder.is_some() {
            // Request repaint at <= 24fps while video slot is actively playing
            ctx.request_repaint_after(std::time::Duration::from_millis(42));
        }

        let tex = self.texture.as_ref()?.clone();
        let palette = decoder.latest_palette();
        Some((tex, palette))
    }

    pub fn release(&mut self) {
        if let Some(mut dec) = self.decoder.take() {
            dec.stop();
        }
        self.active_url = None;
        self.texture = None;
        self.last_seq = 0;
        self.staging.clear();
        self.staging.shrink_to_fit();
    }
}

impl Drop for VideoTextureSlot {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use image::{ImageFormat, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn texture_cache_enforces_active_texture_and_10mb_caps() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ctx = Context::default();
        let mut cache = TextureCache::new(reqwest::Client::new(), rt.handle().clone(), 512);

        // Insert 25 textures of 512x512 (~1 MiB each).
        // Both <= 10 MB (10 textures max at 1 MiB each) AND <= MAX_ACTIVE_TEXTURES must hold.
        let rgba = vec![128u8; 512 * 512 * 4];
        let hue = ExtractedHue {
            primary: Rgb::new(128, 128, 128),
            secondary: Rgb::new(100, 100, 100),
            lower_third: Rgb::new(128, 128, 128),
            temperature: 0.0,
        };

        for i in 0..25 {
            cache.insert_rgba_texture(&ctx, format!("k-{i}"), 512, 512, &rgba, hue);
            assert!(cache.active_count() <= MAX_ACTIVE_TEXTURES);
            assert!(cache.total_bytes() <= MAX_TEXTURE_CACHE_BYTES);
        }

        assert_eq!(cache.active_count(), 10);
        assert_eq!(cache.total_bytes(), 10 * 512 * 512 * 4);

        // Also test (MAX_ACTIVE_TEXTURES + 10) small textures -> capped at MAX_ACTIVE_TEXTURES (64)
        cache.clear();
        let small = vec![64u8; 64 * 64 * 4];
        for i in 0..(MAX_ACTIVE_TEXTURES + 10) {
            cache.insert_rgba_texture(&ctx, format!("s-{i}"), 64, 64, &small, hue);
            assert!(cache.active_count() <= MAX_ACTIVE_TEXTURES);
        }
        assert_eq!(cache.active_count(), MAX_ACTIVE_TEXTURES);
    }

    #[test]
    fn texture_cache_decodes_data_url_and_downsamples_under_512() {
        let mut img = RgbaImage::new(768, 512);
        for px in img.pixels_mut() {
            *px = image::Rgba([250, 36, 60, 255]);
        }
        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();
        let data_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png_bytes)
        );

        let rt = tokio::runtime::Runtime::new().unwrap();
        let decoded = rt
            .block_on(decode_any_artwork_source(
                &reqwest::Client::new(),
                &data_url,
                512,
                512,
            ))
            .expect("data URL should decode");
        assert!(decoded.width <= 512 && decoded.height <= 512);
        assert_eq!(decoded.width, 512);
    }
}
