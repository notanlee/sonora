use crate::auth::vault::{Vault, KEY_MEDIA_USER_TOKEN};
use crate::error::{AppError, AppResult};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tracing::{info, warn};

const LOGIN_WINDOW_LABEL: &str = "apple-login";

pub fn open_apple_login_window(app: &AppHandle) -> AppResult<()> {
    if let Some(existing) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let url = WebviewUrl::External(
        "https://music.apple.com/us/login"
            .parse()
            .map_err(|e| AppError::Internal(format!("Invalid login URL: {e}")))?,
    );

    let login_win = WebviewWindowBuilder::new(app, LOGIN_WINDOW_LABEL, url)
        .title("Sign in with Apple ID — Sonora")
        .inner_size(520.0, 720.0)
        .resizable(true)
        .center()
        .build()
        .map_err(|e| AppError::Internal(format!("Failed to open Apple ID login window: {e}")))?;

    let app_handle = app.clone();
    let win_clone = login_win.clone();

    // Poll WebView2 cookie jar cleanly until `media-user-token` appears or window closes.
    tauri::async_runtime::spawn(async move {
        let apple_url: tauri::Url = match "https://music.apple.com".parse() {
            Ok(u) => u,
            Err(_) => return,
        };

        loop {
            if app_handle.get_webview_window(LOGIN_WINDOW_LABEL).is_none() {
                break;
            }

            if let Ok(cookies) = win_clone.cookies_for_url(apple_url.clone()) {
                if let Some(mut_cookie) = cookies
                    .into_iter()
                    .find(|c| c.name() == "media-user-token" && !c.value().trim().is_empty())
                {
                    let token_value = mut_cookie.value().to_string();
                    match Vault::set_secret(KEY_MEDIA_USER_TOKEN, &token_value) {
                        Ok(()) => {
                            info!("Captured media-user-token into Windows Credential Manager");
                            let _ = app_handle.emit("auth://signed-in", true);
                            let _ = win_clone.close();
                            break;
                        }
                        Err(err) => {
                            warn!("Failed saving captured media-user-token: {err}");
                            let _ = app_handle.emit("auth://error", err.to_string());
                        }
                    }
                }
            }

            tokio::time::sleep(Duration::from_millis(750)).await;
        }
    });

    Ok(())
}
