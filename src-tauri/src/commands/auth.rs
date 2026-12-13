use crate::api::models::AuthStatus;
use crate::auth::login_window::open_apple_login_window;
use crate::auth::vault::{Vault, KEY_DEVELOPER_JWT, KEY_MEDIA_USER_TOKEN};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicKitCredentials {
    pub developer_token: String,
    pub media_user_token: Option<String>,
    pub storefront: String,
    pub proxy_port: Option<u16>,
}

#[tauri::command]
pub async fn get_auth_status(state: State<'_, AppState>) -> AppResult<AuthStatus> {
    let tok_info = match state.tokens.current_cached_info().await {
        Some(t) => Some(t),
        None => state.tokens.get_developer_token(false).await.ok(),
    };

    let signed_in = state.api.has_user_token();
    if signed_in {
        let _ = state.api.refresh_storefront().await;
    }
    let storefront = state.api.get_storefront().await;

    Ok(AuthStatus {
        has_developer_token: tok_info.is_some(),
        developer_token_exp: tok_info.as_ref().map(|t| t.exp),
        developer_token_iss: tok_info.and_then(|t| t.iss),
        is_signed_in: signed_in,
        storefront,
    })
}

#[tauri::command]
pub async fn get_musickit_credentials(state: State<'_, AppState>) -> AppResult<MusicKitCredentials> {
    let dev = state.tokens.get_developer_token(false).await?;
    let mut_tok = Vault::get_secret(KEY_MEDIA_USER_TOKEN)?;
    if mut_tok.is_some() {
        let _ = state.api.refresh_storefront().await;
    }
    let storefront = state.api.get_storefront().await;
    let mut proxy_port = *state.proxy_port.read().expect("proxy_port rwlock poisoned");
    if proxy_port.is_none() {
        for _ in 0..20 {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            proxy_port = *state.proxy_port.read().expect("proxy_port rwlock poisoned");
            if proxy_port.is_some() {
                break;
            }
        }
    }

    Ok(MusicKitCredentials {
        developer_token: dev.token,
        media_user_token: mut_tok,
        storefront,
        proxy_port,
    })
}

#[tauri::command]
pub async fn refresh_developer_token(state: State<'_, AppState>) -> AppResult<AuthStatus> {
    let tok = state.tokens.get_developer_token(true).await?;
    let storefront = state.api.get_storefront().await;
    Ok(AuthStatus {
        has_developer_token: true,
        developer_token_exp: Some(tok.exp),
        developer_token_iss: tok.iss,
        is_signed_in: state.api.has_user_token(),
        storefront,
    })
}

#[tauri::command]
pub async fn open_login_window(app: AppHandle) -> AppResult<()> {
    open_apple_login_window(&app)
}

#[tauri::command]
pub async fn set_manual_media_user_token(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> AppResult<AuthStatus> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(AppError::Unauthorized("Token cannot be empty".into()));
    }
    Vault::set_secret(KEY_MEDIA_USER_TOKEN, trimmed)?;
    let _ = state.api.refresh_storefront().await;
    let _ = app.emit("auth://signed-in", true);
    get_auth_status(state).await
}

#[tauri::command]
pub async fn sign_out(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    Vault::delete_secret(KEY_MEDIA_USER_TOKEN)?;
    let _ = state.db.clear_library_cache();
    let _ = app.emit("auth://signed-out", true);
    Ok(())
}

#[tauri::command]
pub async fn clear_developer_token_cache() -> AppResult<()> {
    Vault::delete_secret(KEY_DEVELOPER_JWT)
}
