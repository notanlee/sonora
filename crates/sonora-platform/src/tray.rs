use std::path::Path;
use std::rc::Rc;
use tracing::warn;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const EMBEDDED_TRAY_PNG: &[u8] = include_bytes!("../../../src-tauri/icons/32x32.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    PlayPause,
    Next,
    Previous,
    ToggleMiniPlayer,
    ToggleShowHide,
    ShowWindow,
    Quit,
}

/// System tray controller designed to be created and pumped strictly on the main UI thread.
///
/// Uses `Rc` internally so it remains `!Send`, matching Win32 / `tray-icon` message-loop affinity.
pub struct TrayController {
    tray_icon: TrayIcon,
    now_playing_item: MenuItem,
    _marker: std::marker::PhantomData<Rc<()>>,
}

impl TrayController {
    /// Creates the system tray icon and menu on the current (main UI) thread.
    ///
    /// If `icon_path` is provided and loads successfully (e.g. `src-tauri/icons/icon.ico`),
    /// it is used; otherwise the embedded RGBA PNG icon bytes are decoded and used.
    pub fn new(icon_path: Option<&Path>) -> Result<Self, String> {
        let now_playing_item = MenuItem::with_id(
            "tray_now_playing",
            "Sonora — Ready",
            false,
            None,
        );
        let sep1 = PredefinedMenuItem::separator();
        let play_pause = MenuItem::with_id("tray_play_pause", "Play / Pause", true, None);
        let next = MenuItem::with_id("tray_next", "Next Track", true, None);
        let prev = MenuItem::with_id("tray_prev", "Previous Track", true, None);
        let sep2 = PredefinedMenuItem::separator();
        let toggle_mini = MenuItem::with_id("tray_mini", "Toggle Mini-Player", true, None);
        let show_hide = MenuItem::with_id("tray_show", "Show / Hide Sonora", true, None);
        let sep3 = PredefinedMenuItem::separator();
        let quit = MenuItem::with_id("tray_quit", "Quit Sonora", true, None);

        let menu = Menu::with_items(&[
            &now_playing_item,
            &sep1,
            &play_pause,
            &next,
            &prev,
            &sep2,
            &toggle_mini,
            &show_hide,
            &sep3,
            &quit,
        ])
        .map_err(|e| format!("Failed to construct tray menu: {e}"))?;

        let icon = load_tray_icon(icon_path)?;

        let tray_icon = TrayIconBuilder::new()
            .with_id("sonora-tray")
            .with_menu(Box::new(menu))
            .with_tooltip("Sonora")
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| format!("Failed to create tray icon: {e}"))?;

        Ok(Self {
            tray_icon,
            now_playing_item,
            _marker: std::marker::PhantomData,
        })
    }

    /// Updates the disabled "Now Playing" menu item label and tray tooltip.
    pub fn set_now_playing(&self, summary: &str) {
        let label = if summary.trim().is_empty() {
            "Sonora — Ready".to_string()
        } else {
            summary.trim().to_string()
        };
        self.now_playing_item.set_text(&label);
        if let Err(err) = self.tray_icon.set_tooltip(Some(&label)) {
            warn!("Failed to update tray tooltip: {err}");
        }
    }

    /// Non-blocking check for a single pending tray or menu action (for `eframe` update loop).
    pub fn try_recv(&self) -> Option<TrayAction> {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if let Some(action) = map_menu_event_id(event.id().as_ref()) {
                return Some(action);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let Some(action) = map_tray_icon_event(&event) {
                return Some(action);
            }
        }
        None
    }

    /// Drains all currently queued tray and menu actions without blocking.
    pub fn pump_events(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if let Some(action) = map_menu_event_id(event.id().as_ref()) {
                actions.push(action);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let Some(action) = map_tray_icon_event(&event) {
                actions.push(action);
            }
        }
        actions
    }
}

fn load_tray_icon(icon_path: Option<&Path>) -> Result<Icon, String> {
    if let Some(path) = icon_path {
        if path.exists() {
            match Icon::from_path(path, Some((32, 32))) {
                Ok(icon) => return Ok(icon),
                Err(err) => warn!("Could not load tray icon from {}: {err}; falling back to embedded RGBA", path.display()),
            }
        }
    }

    let img = image::load_from_memory_with_format(EMBEDDED_TRAY_PNG, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to decode embedded tray PNG: {e}"))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Icon::from_rgba(rgba.into_raw(), w, h)
        .map_err(|e| format!("Failed to build tray icon from embedded RGBA: {e}"))
}

pub fn map_menu_event_id(id: &str) -> Option<TrayAction> {
    match id {
        "tray_play_pause" => Some(TrayAction::PlayPause),
        "tray_next" => Some(TrayAction::Next),
        "tray_prev" => Some(TrayAction::Previous),
        "tray_mini" => Some(TrayAction::ToggleMiniPlayer),
        "tray_show" => Some(TrayAction::ToggleShowHide),
        "tray_quit" => Some(TrayAction::Quit),
        _ => None,
    }
}

fn map_tray_icon_event(event: &TrayIconEvent) -> Option<TrayAction> {
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
        | TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => Some(TrayAction::ShowWindow),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_tray_icon_decodes_to_valid_rgba() {
        let img = image::load_from_memory_with_format(EMBEDDED_TRAY_PNG, image::ImageFormat::Png)
            .expect("embedded 32x32 PNG decodes");
        let rgba = img.to_rgba8();
        assert_eq!(rgba.dimensions(), (32, 32));
        assert_eq!(rgba.as_raw().len(), 32 * 32 * 4);
    }

    #[test]
    fn maps_menu_ids_to_tray_actions() {
        assert_eq!(map_menu_event_id("tray_play_pause"), Some(TrayAction::PlayPause));
        assert_eq!(map_menu_event_id("tray_next"), Some(TrayAction::Next));
        assert_eq!(map_menu_event_id("tray_prev"), Some(TrayAction::Previous));
        assert_eq!(map_menu_event_id("tray_mini"), Some(TrayAction::ToggleMiniPlayer));
        assert_eq!(map_menu_event_id("tray_show"), Some(TrayAction::ToggleShowHide));
        assert_eq!(map_menu_event_id("tray_quit"), Some(TrayAction::Quit));
        assert_eq!(map_menu_event_id("unknown"), None);
    }
}
