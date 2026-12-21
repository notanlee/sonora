use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use std::num::NonZeroIsize;
use tracing::warn;

#[cfg(target_os = "windows")]
use window_vibrancy::{apply_acrylic, apply_mica, clear_acrylic, clear_mica};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VibrancyMode {
    #[default]
    Mica,
    Acrylic,
    None,
}

impl VibrancyMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "mica" => Self::Mica,
            "acrylic" => Self::Acrylic,
            "none" | "off" | "opaque" => Self::None,
            _ => Self::None,
        }
    }
}

struct RawHwndWrapper {
    hwnd: NonZeroIsize,
}

impl RawHwndWrapper {
    fn from_isize(hwnd: isize) -> Result<Self, String> {
        let nz = NonZeroIsize::new(hwnd)
            .ok_or_else(|| "Cannot apply vibrancy to null HWND (0)".to_string())?;
        Ok(Self { hwnd: nz })
    }
}

impl HasWindowHandle for RawHwndWrapper {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = Win32WindowHandle::new(self.hwnd);
        // SAFETY: `self.hwnd` is a valid non-zero Win32 HWND supplied by the caller
        // for the duration of the synchronous vibrancy call.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}

#[cfg(target_os = "windows")]
fn set_immersive_dark_mode(hwnd_raw: isize, dark: bool) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    let dark_val: u32 = if dark { 1 } else { 0 };
    // SAFETY: `hwnd` is non-zero and `dark_val` is a valid 4-byte BOOL/u32 buffer for DWMWA_USE_IMMERSIVE_DARK_MODE.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
        .map_err(|e| format!("DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE) failed: {e}"))
    }
}

#[cfg(target_os = "windows")]
pub fn apply_window_vibrancy(hwnd: isize, mode: &str, dark: bool) -> Result<(), String> {
    let wrapper = RawHwndWrapper::from_isize(hwnd)?;
    let parsed = VibrancyMode::parse(mode);

    let mut errors: Vec<String> = Vec::new();

    if let Err(err) = set_immersive_dark_mode(hwnd, dark) {
        warn!("{err}");
        errors.push(err);
    }

    let _ = clear_mica(&wrapper);
    let _ = clear_acrylic(&wrapper);

    match parsed {
        VibrancyMode::Mica => {
            if let Err(mica_err) = apply_mica(&wrapper, Some(dark)) {
                warn!("Mica unavailable ({mica_err}), attempting Acrylic fallback");
                let tint = if dark {
                    Some((16, 16, 22, 180))
                } else {
                    Some((245, 245, 250, 190))
                };
                if let Err(acr_err) = apply_acrylic(&wrapper, tint) {
                    let msg = format!(
                        "Mica failed ({mica_err}); Acrylic fallback also failed ({acr_err})"
                    );
                    warn!("{msg}");
                    errors.push(msg);
                }
            }
        }
        VibrancyMode::Acrylic => {
            let tint = if dark {
                Some((16, 16, 22, 185))
            } else {
                Some((245, 245, 250, 195))
            };
            if let Err(acr_err) = apply_acrylic(&wrapper, tint) {
                let msg = format!("Acrylic unavailable: {acr_err}");
                warn!("{msg}");
                errors.push(msg);
            }
        }
        VibrancyMode::None => {}
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_window_vibrancy(hwnd: isize, _mode: &str, _dark: bool) -> Result<(), String> {
    let _ = RawHwndWrapper::from_isize(hwnd)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vibrancy_mode_parsing_handles_all_variants() {
        assert_eq!(VibrancyMode::parse("mica"), VibrancyMode::Mica);
        assert_eq!(VibrancyMode::parse("MICA"), VibrancyMode::Mica);
        assert_eq!(VibrancyMode::parse("acrylic"), VibrancyMode::Acrylic);
        assert_eq!(VibrancyMode::parse("none"), VibrancyMode::None);
        assert_eq!(VibrancyMode::parse("unknown"), VibrancyMode::None);
    }

    #[test]
    fn apply_vibrancy_rejects_null_hwnd_without_panicking() {
        let res = apply_window_vibrancy(0, "mica", true);
        assert!(res.is_err());
    }
}
