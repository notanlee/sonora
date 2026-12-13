use tauri::WebviewWindow;
use tracing::warn;

#[cfg(target_os = "windows")]
use window_vibrancy::{apply_acrylic, apply_mica, clear_acrylic, clear_mica};

#[derive(Debug, Clone, Copy, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VibrancyKind {
    Mica,
    Acrylic,
    None,
}

#[cfg(target_os = "windows")]
pub fn apply_window_vibrancy(window: &WebviewWindow, kind: VibrancyKind, is_dark: bool) {
    let _ = clear_mica(window);
    let _ = clear_acrylic(window);

    match kind {
        VibrancyKind::Mica => {
            if let Err(err) = apply_mica(window, Some(is_dark)) {
                warn!("Mica unavailable ({err}), falling back to Acrylic");
                let tint = if is_dark {
                    Some((16, 16, 22, 180))
                } else {
                    Some((245, 245, 250, 190))
                };
                if let Err(acr_err) = apply_acrylic(window, tint) {
                    warn!("Acrylic fallback also unavailable: {acr_err}");
                }
            }
        }
        VibrancyKind::Acrylic => {
            let tint = if is_dark {
                Some((16, 16, 22, 185))
            } else {
                Some((245, 245, 250, 195))
            };
            if let Err(err) = apply_acrylic(window, tint) {
                warn!("Acrylic unavailable: {err}");
            }
        }
        VibrancyKind::None => {}
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_window_vibrancy(_window: &WebviewWindow, _kind: VibrancyKind, _is_dark: bool) {}
