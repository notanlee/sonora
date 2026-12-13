use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use serde::Deserialize;
use std::sync::Mutex;
use tracing::{debug, warn};

#[derive(Debug, Clone, Deserialize)]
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

pub struct DiscordRpcManager {
    client: Mutex<Option<(String, DiscordIpcClient)>>,
    last_sent: Mutex<Option<SentPresenceKey>>,
}

impl Default for DiscordRpcManager {
    fn default() -> Self {
        Self {
            client: Mutex::new(None),
            last_sent: Mutex::new(None),
        }
    }
}

fn sanitize_discord_field(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let base = if trimmed.chars().count() < 2 {
        fallback
    } else {
        trimmed
    };
    base.chars().take(128).collect()
}

impl DiscordRpcManager {
    pub fn update(&self, client_id: &str, update: Option<DiscordPresenceUpdate>) {
        if client_id.trim().is_empty() {
            return;
        }
        let mut guard = self.client.lock().expect("discord rpc mutex poisoned");

        let need_new = match guard.as_ref() {
            Some((id, _)) => id != client_id,
            None => true,
        };

        if need_new {
            if let Some((_, mut old)) = guard.take() {
                let _ = old.close();
            }
            *self.last_sent.lock().expect("last_sent mutex poisoned") = None;
            let mut client = match DiscordIpcClient::new(client_id.trim()) {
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
            *guard = Some((client_id.trim().to_string(), client));
        }

        let Some((_, ref mut client)) = *guard else {
            return;
        };

        let Some(info) = update else {
            let mut last = self.last_sent.lock().expect("last_sent mutex poisoned");
            if last.take().is_some() {
                let _ = client.clear_activity();
            }
            return;
        };

        if !info.is_playing {
            let mut last = self.last_sent.lock().expect("last_sent mutex poisoned");
            if last.take().is_some() {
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

        {
            let last = self.last_sent.lock().expect("last_sent mutex poisoned");
            if let Some(prev) = last.as_ref() {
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
            *guard = None;
            *self.last_sent.lock().expect("last_sent mutex poisoned") = None;
        } else {
            *self.last_sent.lock().expect("last_sent mutex poisoned") = Some(next_key);
        }
    }

    pub fn clear(&self) {
        let mut guard = self.client.lock().expect("discord rpc mutex poisoned");
        *self.last_sent.lock().expect("last_sent mutex poisoned") = None;
        if let Some((_, mut client)) = guard.take() {
            let _ = client.clear_activity();
            let _ = client.close();
        }
    }
}
