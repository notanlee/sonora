use crate::api::models::AppSettings;
use crate::error::AppResult;
use crate::native::hotkeys::register_hotkeys;
use crate::native::vibrancy::{apply_window_vibrancy, VibrancyKind};
use crate::state::AppState;
use tauri::{AppHandle, Manager, State};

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
