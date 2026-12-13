use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};
use tracing::warn;

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let now_playing = MenuItem::with_id(app, "tray_now_playing", "Sonora — Ready", false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let play_pause = MenuItem::with_id(app, "tray_play_pause", "Play / Pause", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "tray_next", "Next Track", true, None::<&str>)?;
    let prev = MenuItem::with_id(app, "tray_prev", "Previous Track", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let toggle_mini = MenuItem::with_id(app, "tray_mini", "Toggle Mini-Player", true, None::<&str>)?;
    let show_hide = MenuItem::with_id(app, "tray_show", "Show / Hide Sonora", true, None::<&str>)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "tray_quit", "Quit Sonora", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &now_playing,
            &sep1,
            &play_pause,
            &next,
            &prev,
            &sep2,
            &toggle_mini,
            &show_hide,
            &sep3,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("sonora-tray")
        .menu(&menu)
        .tooltip("Sonora")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray_play_pause" => {
                let _ = app.emit("playback://command", "toggle");
            }
            "tray_next" => {
                let _ = app.emit("playback://command", "next");
            }
            "tray_prev" => {
                let _ = app.emit("playback://command", "previous");
            }
            "tray_mini" => {
                let _ = app.emit("ui://toggle-mini-player", ());
            }
            "tray_show" => {
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(true) {
                        let _ = win.hide();
                    } else {
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    }
                }
            }
            "tray_quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    } else {
        warn!("No default window icon available for system tray");
    }

    builder.build(app)?;
    Ok(())
}
