use crate::api::lastfm;
use crate::auth::vault::{
    Vault, KEY_DISCORD_CLIENT_ID, KEY_LASTFM_API_KEY, KEY_LASTFM_API_SECRET,
    KEY_LASTFM_SESSION_KEY,
};
use crate::error::AppResult;
use crate::native::discord::DiscordPresenceUpdate;
use crate::native::smtc::SmtcUpdate;
use crate::state::AppState;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationStatus {
    pub has_discord_client_id: bool,
    pub has_lastfm_keys: bool,
    pub is_lastfm_connected: bool,
}

#[tauri::command]
pub async fn update_smtc(state: State<'_, AppState>, payload: SmtcUpdate) -> AppResult<()> {
    if let Some(ref smtc) = *state.smtc.read().expect("smtc rwlock poisoned") {
        smtc.update(payload);
    }
    Ok(())
}

#[tauri::command]
pub async fn broadcast_playback_state(
    app: AppHandle,
    payload: serde_json::Value,
) -> AppResult<()> {
    let _ = app.emit("playback://state-sync", payload);
    Ok(())
}

#[tauri::command]
pub async fn send_playback_command(app: AppHandle, command: serde_json::Value) -> AppResult<()> {
    let _ = app.emit("playback://command", command);
    Ok(())
}

#[tauri::command]
pub async fn update_discord_presence(
    state: State<'_, AppState>,
    payload: Option<DiscordPresenceUpdate>,
) -> AppResult<()> {
    let settings = state.db.get_settings()?;
    if !settings.discord_rpc_enabled {
        state.discord.clear();
        return Ok(());
    }
    let Some(client_id) = Vault::get_secret(KEY_DISCORD_CLIENT_ID)? else {
        return Ok(());
    };
    state.discord.update(&client_id, payload);
    Ok(())
}

#[tauri::command]
pub async fn save_integration_credentials(
    discord_client_id: Option<String>,
    lastfm_api_key: Option<String>,
    lastfm_api_secret: Option<String>,
) -> AppResult<()> {
    if let Some(id) = discord_client_id {
        if id.trim().is_empty() {
            Vault::delete_secret(KEY_DISCORD_CLIENT_ID)?;
        } else {
            Vault::set_secret(KEY_DISCORD_CLIENT_ID, id.trim())?;
        }
    }
    if let Some(k) = lastfm_api_key {
        if k.trim().is_empty() {
            Vault::delete_secret(KEY_LASTFM_API_KEY)?;
        } else {
            Vault::set_secret(KEY_LASTFM_API_KEY, k.trim())?;
        }
    }
    if let Some(s) = lastfm_api_secret {
        if s.trim().is_empty() {
            Vault::delete_secret(KEY_LASTFM_API_SECRET)?;
        } else {
            Vault::set_secret(KEY_LASTFM_API_SECRET, s.trim())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn get_integration_status() -> AppResult<IntegrationStatus> {
    Ok(IntegrationStatus {
        has_discord_client_id: Vault::get_secret(KEY_DISCORD_CLIENT_ID)?.is_some(),
        has_lastfm_keys: Vault::get_secret(KEY_LASTFM_API_KEY)?.is_some()
            && Vault::get_secret(KEY_LASTFM_API_SECRET)?.is_some(),
        is_lastfm_connected: Vault::get_secret(KEY_LASTFM_SESSION_KEY)?.is_some(),
    })
}

#[tauri::command]
pub async fn lastfm_start_auth(state: State<'_, AppState>) -> AppResult<(String, String)> {
    lastfm::get_auth_token(&state.http).await
}

#[tauri::command]
pub async fn lastfm_complete_auth(
    state: State<'_, AppState>,
    token: String,
) -> AppResult<String> {
    lastfm::complete_auth_session(&state.http, &token).await
}

#[tauri::command]
pub async fn lastfm_disconnect() -> AppResult<()> {
    Vault::delete_secret(KEY_LASTFM_SESSION_KEY)
}

#[tauri::command]
pub async fn lastfm_update_now_playing(
    state: State<'_, AppState>,
    track: String,
    artist: String,
    album: Option<String>,
    duration_secs: Option<u64>,
) -> AppResult<()> {
    let settings = state.db.get_settings()?;
    if !settings.lastfm_enabled {
        return Ok(());
    }
    lastfm::update_now_playing(&state.http, &track, &artist, album.as_deref(), duration_secs)
        .await
}

#[tauri::command]
pub async fn lastfm_scrobble(
    state: State<'_, AppState>,
    track: String,
    artist: String,
    album: Option<String>,
    timestamp_unix: i64,
) -> AppResult<()> {
    let settings = state.db.get_settings()?;
    if !settings.lastfm_enabled {
        return Ok(());
    }
    lastfm::scrobble_track(&state.http, &track, &artist, album.as_deref(), timestamp_unix).await
}
