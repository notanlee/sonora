use crate::error::{AppError, AppResult};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const MINI_PLAYER_LABEL: &str = "mini-player";

#[tauri::command]
pub async fn toggle_mini_player(app: AppHandle) -> AppResult<bool> {
    if let Some(existing) = app.get_webview_window(MINI_PLAYER_LABEL) {
        let _ = existing.close();
        return Ok(false);
    }

    let url = WebviewUrl::App("index.html#/mini-player".into());
    WebviewWindowBuilder::new(&app, MINI_PLAYER_LABEL, url)
        .title("Sonora Mini-Player")
        .inner_size(360.0, 152.0)
        .min_inner_size(320.0, 144.0)
        .decorations(false)
        .transparent(false)
        .shadow(true)
        .always_on_top(true)
        .resizable(true)
        .skip_taskbar(false)
        .build()
        .map_err(|e| AppError::Internal(format!("Failed to create mini-player window: {e}")))?;

    Ok(true)
}

#[tauri::command]
pub async fn set_mini_player_expanded(app: AppHandle, expanded: bool) -> AppResult<()> {
    if let Some(mini) = app.get_webview_window(MINI_PLAYER_LABEL) {
        let height = if expanded { 472.0 } else { 152.0 };
        let _ = mini.set_size(tauri::LogicalSize::new(360.0, height));
    }
    Ok(())
}

#[tauri::command]
pub async fn show_main_window(app: AppHandle) -> AppResult<()> {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    Ok(())
}
