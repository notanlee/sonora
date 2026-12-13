use std::collections::HashMap;
use tauri::{AppHandle, Emitter};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracing::warn;

pub fn register_hotkeys(app: &AppHandle, hotkeys: &HashMap<String, String>) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    for (action, shortcut_str) in hotkeys {
        let trimmed = shortcut_str.trim();
        if trimmed.is_empty() {
            continue;
        }
        let action_name = action.clone();
        if let Err(err) = gs.on_shortcut(trimmed, move |app_handle, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let _ = app_handle.emit("hotkey://triggered", action_name.clone());
            }
        }) {
            warn!("Could not register global shortcut '{trimmed}' for '{action}': {err}");
        }
    }
    Ok(())
}
