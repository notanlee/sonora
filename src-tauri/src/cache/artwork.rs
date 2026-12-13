use crate::error::AppResult;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkCacheStats {
    pub file_count: usize,
    pub total_bytes: u64,
    pub dir_path: String,
}

pub fn artwork_cache_dir() -> AppResult<PathBuf> {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Sonora").join("artwork_cache");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn get_artwork_cache_stats() -> AppResult<ArtworkCacheStats> {
    let dir = artwork_cache_dir()?;
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                file_count += 1;
                total_bytes += meta.len();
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
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        if entry.metadata().map(|m| m.is_file()).unwrap_or(false) {
            let _ = std::fs::remove_file(entry.path());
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
    let hash = format!("{:x}", md5::compute(url.as_bytes()));
    let path = dir.join(format!("{hash}.jpg"));
    if path.exists() {
        return Ok(path);
    }

    let bytes = http.get(url).send().await?.bytes().await?;
    std::fs::write(&path, &bytes)?;

    // Enforce LRU cap by mtime
    let max_bytes = max_mb.max(32) * 1024 * 1024;
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total = 0u64;
    for entry in std::fs::read_dir(&dir)? {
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

    Ok(path)
}
