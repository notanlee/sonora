use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::rc::Rc;
use tracing::warn;

/// Global hotkey controller designed to be initialized and pumped on the main UI thread
/// (`GlobalHotKeyManager` requires an active Win32 message loop on its owning thread).
pub struct HotkeyController {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    id_to_action: HashMap<u32, String>,
    _marker: std::marker::PhantomData<Rc<()>>,
}

impl HotkeyController {
    pub fn new() -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new()
            .map_err(|e| format!("Failed to initialize GlobalHotKeyManager: {e}"))?;
        Ok(Self {
            manager,
            registered: Vec::new(),
            id_to_action: HashMap::new(),
            _marker: std::marker::PhantomData,
        })
    }

    /// Replaces currently registered shortcuts with `hotkeys` (`action_name -> shortcut_str`).
    ///
    /// Invalid or already-claimed shortcuts are logged and returned as non-fatal warning messages
    /// so other bindings still register cleanly.
    pub fn register(&mut self, hotkeys: &HashMap<String, String>) -> Vec<String> {
        let mut warnings = Vec::new();
        if !self.registered.is_empty() {
            if let Err(err) = self.manager.unregister_all(&self.registered) {
                warnings.push(format!("Failed to unregister prior hotkeys: {err}"));
            }
            self.registered.clear();
            self.id_to_action.clear();
        }

        for (action, shortcut_raw) in hotkeys {
            let trimmed = shortcut_raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            match trimmed.parse::<HotKey>() {
                Ok(hotkey) => {
                    if let Err(err) = self.manager.register(hotkey) {
                        let msg = format!(
                            "Could not register global hotkey '{trimmed}' for '{action}': {err}"
                        );
                        warn!("{msg}");
                        warnings.push(msg);
                    } else {
                        self.id_to_action.insert(hotkey.id(), action.clone());
                        self.registered.push(hotkey);
                    }
                }
                Err(err) => {
                    let msg = format!(
                        "Could not parse global hotkey '{trimmed}' for '{action}': {err}"
                    );
                    warn!("{msg}");
                    warnings.push(msg);
                }
            }
        }

        warnings
    }

    /// Non-blocking check for the next pressed global hotkey action name.
    pub fn try_recv(&self) -> Option<String> {
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == HotKeyState::Pressed {
                if let Some(action) = self.id_to_action.get(&event.id) {
                    return Some(action.clone());
                }
            }
        }
        None
    }

    /// Drains all currently queued pressed hotkey action names without blocking.
    pub fn pump_events(&self) -> Vec<String> {
        let mut triggered = Vec::new();
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == HotKeyState::Pressed {
                if let Some(action) = self.id_to_action.get(&event.id) {
                    triggered.push(action.clone());
                }
            }
        }
        triggered
    }
}

impl Drop for HotkeyController {
    fn drop(&mut self) {
        if !self.registered.is_empty() {
            let _ = self.manager.unregister_all(&self.registered);
            self.registered.clear();
            self.id_to_action.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonora_core::AppSettings;

    #[test]
    fn default_app_settings_hotkeys_parse_cleanly() {
        let defaults = AppSettings::default();
        for (action, shortcut) in &defaults.hotkeys {
            let parsed = shortcut.trim().parse::<HotKey>();
            assert!(
                parsed.is_ok(),
                "default hotkey '{action}' -> '{shortcut}' failed to parse: {:?}",
                parsed.err()
            );
        }
    }
}
