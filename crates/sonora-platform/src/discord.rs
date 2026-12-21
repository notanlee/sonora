use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use serde::{Deserialize, Serialize};
use sonora_core::auth::vault::{Vault, KEY_DISCORD_CLIENT_ID};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use tracing::{debug, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordPresenceUpdate {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artwork_url: Option<String>,
    pub duration_secs: Option<i64>,
    pub position_secs: Option<i64>,
    pub is_playing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SentPresenceKey {
    title: String,
    artwork_url: Option<String>,
    is_playing: bool,
    start_ts: Option<i64>,
}

enum DiscordWorkerCmd {
    Update {
        client_id: String,
        update: Option<DiscordPresenceUpdate>,
    },
    Clear,
    Shutdown,
}

/// Non-blocking Discord Rich Presence client running IPC strictly on a dedicated background worker thread.
pub struct DiscordRpcClient {
    tx: Sender<DiscordWorkerCmd>,
    worker: Option<JoinHandle<()>>,
}

impl DiscordRpcClient {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<DiscordWorkerCmd>();
        let worker = std::thread::Builder::new()
            .name("sonora-discord-rpc".into())
            .spawn(move || {
                let mut state = DiscordWorkerState::default();
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        DiscordWorkerCmd::Update { client_id, update } => {
                            state.apply_update(&client_id, update);
                        }
                        DiscordWorkerCmd::Clear => {
                            state.clear();
                        }
                        DiscordWorkerCmd::Shutdown => {
                            state.clear();
                            break;
                        }
                    }
                }
            })
            .ok();

        Self { tx, worker }
    }

    /// Reads `discord_client_id` from Windows Credential Manager (`Vault`) if configured.
    pub fn load_client_id_from_vault() -> Option<String> {
        Vault::get_secret(KEY_DISCORD_CLIENT_ID)
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// Queues a Rich Presence update for the background worker (returns immediately).
    pub fn update(&self, client_id: &str, update: Option<DiscordPresenceUpdate>) {
        if client_id.trim().is_empty() {
            return;
        }
        let _ = self.tx.send(DiscordWorkerCmd::Update {
            client_id: client_id.trim().to_string(),
            update,
        });
    }

    /// Convenience helper that reads `discord_client_id` from `Vault` when no explicit ID is cached.
    pub fn update_from_vault(&self, update: Option<DiscordPresenceUpdate>) {
        if let Some(client_id) = Self::load_client_id_from_vault() {
            self.update(&client_id, update);
        }
    }

    pub fn clear(&self) {
        let _ = self.tx.send(DiscordWorkerCmd::Clear);
    }
}

impl Drop for DiscordRpcClient {
    fn drop(&mut self) {
        let _ = self.tx.send(DiscordWorkerCmd::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Default)]
struct DiscordWorkerState {
    client: Option<(String, DiscordIpcClient)>,
    last_sent: Option<SentPresenceKey>,
}

impl DiscordWorkerState {
    fn apply_update(&mut self, client_id: &str, update: Option<DiscordPresenceUpdate>) {
        let trimmed_id = client_id.trim();
        if trimmed_id.is_empty() {
            return;
        }

        let need_new = match self.client.as_ref() {
            Some((id, _)) => id != trimmed_id,
            None => true,
        };

        if need_new {
            if let Some((_, mut old)) = self.client.take() {
                let _ = old.close();
            }
            self.last_sent = None;
            let mut client = match DiscordIpcClient::new(trimmed_id) {
                Ok(c) => c,
                Err(err) => {
                    warn!("Invalid Discord client ID: {err}");
                    return;
                }
            };
            if let Err(err) = client.connect() {
                debug!("Discord IPC not running / connect failed: {err}");
                return;
            }
            self.client = Some((trimmed_id.to_string(), client));
        }

        let Some((_, ref mut client)) = self.client else {
            return;
        };

        let Some(info) = update else {
            if self.last_sent.take().is_some() {
                let _ = client.clear_activity();
            }
            return;
        };

        if !info.is_playing {
            if self.last_sent.take().is_some() {
                let _ = client.clear_activity();
            }
            return;
        }

        let start_ts = match (info.duration_secs, info.position_secs) {
            (Some(dur), Some(pos)) if dur > 0 => {
                let now = chrono::Utc::now().timestamp();
                Some(now - pos.max(0))
            }
            _ => None,
        };

        let sanitized_img = info
            .artwork_url
            .as_deref()
            .map(str::trim)
            .filter(|u| u.starts_with("https://") && u.len() <= 256)
            .map(ToString::to_string);

        let next_key = SentPresenceKey {
            title: info.title.clone(),
            artwork_url: sanitized_img.clone(),
            is_playing: info.is_playing,
            start_ts,
        };

        if let Some(prev) = self.last_sent.as_ref() {
            let same_track = prev.title == next_key.title
                && prev.artwork_url == next_key.artwork_url
                && prev.is_playing == next_key.is_playing;
            let same_timeline = match (prev.start_ts, next_key.start_ts) {
                (Some(a), Some(b)) => (a - b).abs() <= 3,
                (None, None) => true,
                _ => false,
            };
            if same_track && same_timeline {
                return;
            }
        }

        let details = sanitize_discord_field(&info.title, "Apple Music");
        let state_raw = if info.album.trim().is_empty() {
            format!("by {}", info.artist)
        } else {
            format!("by {} — {}", info.artist, info.album)
        };
        let state = sanitize_discord_field(&state_raw, "Sonora");
        let large_text = sanitize_discord_field(&info.album, "Sonora");

        let mut act = activity::Activity::new().details(&details).state(&state);

        if let Some(ref img) = sanitized_img {
            act = act.assets(
                activity::Assets::new()
                    .large_image(img)
                    .large_text(&large_text),
            );
        }

        if let (Some(start), Some(dur)) = (start_ts, info.duration_secs.filter(|d| *d > 0)) {
            let end = start + dur;
            act = act.timestamps(activity::Timestamps::new().start(start).end(end));
        }

        if let Err(err) = client.set_activity(act) {
            debug!("Discord set_activity failed (reconnecting next tick): {err}");
            self.client = None;
            self.last_sent = None;
        } else {
            self.last_sent = Some(next_key);
        }
    }

    fn clear(&mut self) {
        self.last_sent = None;
        if let Some((_, mut client)) = self.client.take() {
            let _ = client.clear_activity();
            let _ = client.close();
        }
    }
}

pub fn sanitize_discord_field(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let base = if trimmed.chars().count() < 2 {
        fallback
    } else {
        trimmed
    };
    base.chars().take(128).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_discord_field_respects_bounds_and_fallback() {
        assert_eq!(sanitize_discord_field(" ", "Fallback"), "Fallback");
        assert_eq!(sanitize_discord_field("A", "Fallback"), "Fallback");
        assert_eq!(sanitize_discord_field("OK", "Fallback"), "OK");
        let long = "x".repeat(200);
        assert_eq!(sanitize_discord_field(&long, "Fallback").chars().count(), 128);
    }

    #[test]
    fn discord_rpc_client_spawns_and_drops_cleanly() {
        let client = DiscordRpcClient::spawn();
        client.clear();
        drop(client);
    }
}
