use crate::error::{AppError, AppResult};
use crate::media::format_artwork_url;
use crate::models::ArtworkCacheStats;
use base64::Engine;
use image::imageops::FilterType;
use image::GenericImageView;
use std::path::{Path, PathBuf};

pub const MAX_DECODED_ARTWORK_DIM: u32 = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn artwork_cache_dir() -> AppResult<PathBuf> {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Sonora").join("artwork_cache");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn get_artwork_cache_stats() -> AppResult<ArtworkCacheStats> {
    let dir = artwork_cache_dir()?;
    get_artwork_cache_stats_in(&dir)
}

pub fn get_artwork_cache_stats_in(dir: &Path) -> AppResult<ArtworkCacheStats> {
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    if dir.exists() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    file_count += 1;
                    total_bytes += meta.len();
                }
            }
        }
    }
    Ok(ArtworkCacheStats {
        file_count,
        total_bytes,
        dir_path: dir.to_string_lossy().to_string(),
    })
}

pub fn clear_artwork_cache() -> AppResult<()> {
    let dir = artwork_cache_dir()?;
    clear_artwork_cache_in(&dir)
}

pub fn clear_artwork_cache_in(dir: &Path) -> AppResult<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.metadata().map(|m| m.is_file()).unwrap_or(false) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(())
}

pub fn expand_artwork_template_url(url: &str, max_dim: u32) -> String {
    let dim = max_dim.clamp(64, MAX_DECODED_ARTWORK_DIM);
    if url.starts_with("data:") {
        url.to_string()
    } else {
        format_artwork_url(Some(url), dim, dim)
    }
}

pub fn decode_data_url_bytes(data_url: &str) -> AppResult<Vec<u8>> {
    let trimmed = data_url.trim();
    let (header, b64) = trimmed.split_once(',').ok_or_else(|| {
        AppError::Image("Invalid artwork data URL: missing comma separator".into())
    })?;
    let header_lower = header.to_ascii_lowercase();
    let valid_header = matches!(
        header_lower.as_str(),
        "data:image/png;base64"
            | "data:image/jpeg;base64"
            | "data:image/jpg;base64"
            | "data:image/webp;base64"
            | "data:image/gif;base64"
    );
    if !valid_header {
        return Err(AppError::Image(format!(
            "Unsupported artwork data URL header: {header}"
        )));
    }
    base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| AppError::Image(format!("Invalid base64 artwork payload: {e}")))
}

pub fn decode_image_downsampled(bytes: &[u8], max_dim: u32) -> AppResult<DecodedImage> {
    let clamped_max = max_dim.clamp(1, MAX_DECODED_ARTWORK_DIM);
    let img = image::load_from_memory(bytes)
        .map_err(|e| AppError::Image(format!("Failed to decode artwork image: {e}")))?;
    let (w, h) = img.dimensions();
    let resized = if w > clamped_max || h > clamped_max {
        img.resize(clamped_max, clamped_max, FilterType::Triangle)
    } else {
        img
    };
    let rgba_img = resized.to_rgba8();
    let (out_w, out_h) = rgba_img.dimensions();
    Ok(DecodedImage {
        width: out_w,
        height: out_h,
        rgba: rgba_img.into_raw(),
    })
}

pub fn decode_data_url_image(data_url: &str, max_dim: u32) -> AppResult<DecodedImage> {
    let raw = decode_data_url_bytes(data_url)?;
    decode_image_downsampled(&raw, max_dim)
}

pub fn enforce_lru_cap_in(dir: &Path, max_mb: u64) -> AppResult<()> {
    let max_bytes = max_mb.max(32) * 1024 * 1024;
    enforce_lru_cap_bytes_in(dir, max_bytes)
}

pub fn enforce_lru_cap_bytes_in(dir: &Path, max_bytes: u64) -> AppResult<()> {
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total = 0u64;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let len = meta.len();
                let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                total += len;
                files.push((entry.path(), len, mtime));
            }
        }
    }

    if total > max_bytes {
        files.sort_by_key(|(_, _, m)| *m);
        for (p, len, _) in files {
            if total <= max_bytes {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                total = total.saturating_sub(len);
            }
        }
    }

    Ok(())
}

pub async fn get_or_cache_artwork(
    http: &reqwest::Client,
    url: &str,
    max_mb: u64,
) -> AppResult<PathBuf> {
    let dir = artwork_cache_dir()?;
    get_or_cache_artwork_in(http, &dir, url, max_mb).await
}

pub async fn get_or_cache_artwork_in(
    http: &reqwest::Client,
    dir: &Path,
    url: &str,
    max_mb: u64,
) -> AppResult<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let expanded = expand_artwork_template_url(url, MAX_DECODED_ARTWORK_DIM);
    let hash = format!("{:x}", md5::compute(expanded.as_bytes()));
    let path = dir.join(format!("{hash}.jpg"));
    if path.exists() {
        return Ok(path);
    }

    let bytes = if expanded.starts_with("data:") {
        decode_data_url_bytes(&expanded)?
    } else {
        let resp = http.get(&expanded).send().await?.error_for_status()?;
        resp.bytes().await?.to_vec()
    };
    std::fs::write(&path, &bytes)?;

    enforce_lru_cap_in(dir, max_mb)?;
    Ok(path)
}

pub async fn load_and_decode_artwork(
    http: &reqwest::Client,
    url: &str,
    max_mb: u64,
    max_dim: u32,
) -> AppResult<DecodedImage> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(AppError::Image("Artwork URL is empty".into()));
    }
    if trimmed.starts_with("data:") {
        return decode_data_url_image(trimmed, max_dim);
    }
    let path = get_or_cache_artwork(http, trimmed, max_mb).await?;
    let bytes = std::fs::read(&path)?;
    decode_image_downsampled(&bytes, max_dim)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbaImage};
    use std::io::Cursor;

    fn make_png_bytes(width: u32, height: u32) -> Vec<u8> {
        let mut img = RgbaImage::new(width, height);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = image::Rgba([(x % 255) as u8, (y % 255) as u8, 180, 255]);
        }
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .expect("encode png");
        out
    }

    #[test]
    fn expands_template_urls_and_preserves_data_urls() {
        let tpl = "https://is1-ssl.mzstatic.com/image/thumb/Music/{w}x{h}bb.{f}";
        assert_eq!(
            expand_artwork_template_url(tpl, 1024),
            "https://is1-ssl.mzstatic.com/image/thumb/Music/512x512bb.jpg"
        );
        let data = "data:image/png;base64,AAAA";
        assert_eq!(expand_artwork_template_url(data, 512), data);
    }

    #[test]
    fn decodes_data_url_and_downsamples_over_512() {
        let big_png = make_png_bytes(800, 600);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&big_png);
        let data_url = format!("data:image/png;base64,{b64}");

        let decoded = decode_data_url_image(&data_url, 512).expect("decode data url");
        assert!(decoded.width <= 512);
        assert!(decoded.height <= 512);
        assert_eq!(decoded.width, 512);
        assert_eq!(decoded.height, 384);
        assert_eq!(decoded.rgba.len(), (512 * 384 * 4) as usize);
    }

    #[test]
    fn enforces_disk_lru_cap_by_mtime() {
        let temp_dir =
            std::env::temp_dir().join(format!("sonora_art_lru_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let p1 = temp_dir.join("oldest.jpg");
        std::fs::write(&p1, vec![1u8; 60]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let p2 = temp_dir.join("newest.jpg");
        std::fs::write(&p2, vec![2u8; 60]).unwrap();

        enforce_lru_cap_bytes_in(&temp_dir, 80).unwrap();
        assert!(!p1.exists(), "oldest file should be evicted");
        assert!(p2.exists(), "newest file should remain");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
