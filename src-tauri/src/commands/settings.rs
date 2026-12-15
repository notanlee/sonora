use crate::api::models::AppSettings;
use crate::error::{AppError, AppResult};
use crate::native::hotkeys::register_hotkeys;
use crate::native::vibrancy::{apply_window_vibrancy, VibrancyKind};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/notanlee/sonora/releases/latest";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

pub fn is_allowed_update_url(url: &str) -> bool {
    url.starts_with("https://github.com/notanlee/sonora/")
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub async fn check_for_updates(state: State<'_, AppState>) -> AppResult<UpdateCheckResult> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let ua = format!("Sonora/{current}");

    let resp = state
        .http
        .get(GITHUB_LATEST_RELEASE_API)
        .header("User-Agent", ua)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::Api {
            status: status.as_u16(),
            message: format!("GitHub release check failed: {body}"),
        });
    }

    let release: GitHubRelease = resp.json().await?;
    let latest_clean = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let update_available = is_newer_version(&current, &latest_clean);

    let chosen_asset = release
        .assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with("-setup.exe") || lower.ends_with("_x64-setup.exe")
        })
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        });

    Ok(UpdateCheckResult {
        current_version: current,
        latest_version: latest_clean,
        update_available,
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        download_url: chosen_asset.map(|a| a.browser_download_url.clone()),
        asset_name: chosen_asset.map(|a| a.name.clone()),
        published_at: release.published_at,
    })
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    download_url: String,
    asset_name: Option<String>,
) -> AppResult<()> {
    if !is_allowed_update_url(&download_url) {
        return Err(AppError::Internal(
            "Blocked update download from untrusted URL".into(),
        ));
    }

    let safe_name = asset_name
        .as_deref()
        .and_then(|n| std::path::Path::new(n).file_name())
        .and_then(|n| n.to_str())
        .filter(|n| n.to_ascii_lowercase().ends_with(".exe"))
        .unwrap_or("Sonora-update-setup.exe");

    let target_path = std::env::temp_dir().join(safe_name);
    let ua = format!("Sonora/{}", env!("CARGO_PKG_VERSION"));

    let resp = state
        .http
        .get(&download_url)
        .header("User-Agent", ua)
        .send()
        .await?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::Api {
            status: status.as_u16(),
            message: format!("Update download failed: {body}"),
        });
    }

    let bytes = resp.bytes().await?;
    if bytes.is_empty() {
        return Err(AppError::Internal("Downloaded update installer was empty".into()));
    }

    tokio::fs::write(&target_path, &bytes).await?;

    std::process::Command::new(&target_path)
        .spawn()
        .map_err(|e| AppError::Internal(format!("Failed to launch update installer: {e}")))?;

    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    state.db.get_settings()
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> AppResult<()> {
    state.db.save_settings(&settings)?;

    if let Some(win) = app.get_webview_window("main") {
        let vib = match settings.vibrancy.as_str() {
            "acrylic" => VibrancyKind::Acrylic,
            "none" => VibrancyKind::None,
            _ => VibrancyKind::Mica,
        };
        let is_dark = settings.theme != "light";
        apply_window_vibrancy(&win, vib, is_dark);
    }

    if !settings.discord_rpc_enabled {
        state.discord.clear();
    }

    let _ = register_hotkeys(&app, &settings.hotkeys);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_identifies_newer_releases() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.1.0", "not-a-version"));
    }

    #[test]
    fn allowed_update_url_restricts_to_github_sonora_hosts() {
        assert!(is_allowed_update_url(
            "https://github.com/notanlee/sonora/releases/download/v0.2.0/Sonora_0.2.0_x64-setup.exe"
        ));
        assert!(is_allowed_update_url(
            "https://objects.githubusercontent.com/github-production-release-asset/abc.exe"
        ));
        assert!(is_allowed_update_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/abc.exe"
        ));
        assert!(!is_allowed_update_url("https://evil.example.com/Sonora.exe"));
        assert!(!is_allowed_update_url("http://github.com/notanlee/sonora/foo.exe"));
    }
}
