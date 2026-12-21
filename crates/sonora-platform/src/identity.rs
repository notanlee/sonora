pub const APP_USER_MODEL_ID: &str = "com.sonora.applemusic";

#[cfg(target_os = "windows")]
pub fn init_app_identity() -> Result<(), String> {
    use windows::core::w;
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    unsafe {
        SetCurrentProcessExplicitAppUserModelID(w!("com.sonora.applemusic"))
            .map_err(|e| format!("SetCurrentProcessExplicitAppUserModelID failed: {e}"))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn init_app_identity() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_app_identity_succeeds() {
        init_app_identity().expect("SetCurrentProcessExplicitAppUserModelID should succeed");
    }
}
