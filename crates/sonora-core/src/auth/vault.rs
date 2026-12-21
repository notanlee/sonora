use crate::error::{AppError, AppResult};
use keyring::Entry;

pub const SERVICE_NAME: &str = "sonora-apple-music";

pub const KEY_MEDIA_USER_TOKEN: &str = "media_user_token";
pub const KEY_DEVELOPER_JWT: &str = "developer_jwt";
pub const KEY_LASTFM_API_KEY: &str = "lastfm_api_key";
pub const KEY_LASTFM_API_SECRET: &str = "lastfm_api_secret";
pub const KEY_LASTFM_SESSION_KEY: &str = "lastfm_session_key";
pub const KEY_DISCORD_CLIENT_ID: &str = "discord_client_id";

pub struct Vault;

impl Vault {
    pub fn set_secret(key: &str, value: &str) -> AppResult<()> {
        let entry = Entry::new(SERVICE_NAME, key)
            .map_err(|e| AppError::Vault(format!("Failed to open keyring entry '{key}': {e}")))?;
        entry
            .set_password(value)
            .map_err(|e| AppError::Vault(format!("Failed to store secret '{key}': {e}")))
    }

    pub fn get_secret(key: &str) -> AppResult<Option<String>> {
        let entry = Entry::new(SERVICE_NAME, key)
            .map_err(|e| AppError::Vault(format!("Failed to open keyring entry '{key}': {e}")))?;
        match entry.get_password() {
            Ok(val) if !val.trim().is_empty() => Ok(Some(val)),
            Ok(_) => Ok(None),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Vault(format!(
                "Failed to read secret '{key}': {e}"
            ))),
        }
    }

    pub fn delete_secret(key: &str) -> AppResult<()> {
        let entry = Entry::new(SERVICE_NAME, key)
            .map_err(|e| AppError::Vault(format!("Failed to open keyring entry '{key}': {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Vault(format!(
                "Failed to delete secret '{key}': {e}"
            ))),
        }
    }
}
