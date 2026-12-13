use serde::{Deserialize, Serialize};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;
use tauri::{AppHandle, Emitter, WebviewWindow};
use tracing::warn;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmtcUpdate {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    pub duration_secs: Option<f64>,
    pub position_secs: Option<f64>,
    pub is_playing: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SmtcEventPayload {
    action: String,
    position_secs: Option<f64>,
}

#[derive(Clone)]
pub struct SmtcController {
    tx: Option<Sender<SmtcUpdate>>,
}

impl SmtcController {
    #[cfg(target_os = "windows")]
    pub fn init(app: &AppHandle, window: &WebviewWindow) -> Self {
        let hwnd_addr: Option<usize> = match window.hwnd() {
            Ok(h) => Some(h.0 as usize),
            Err(err) => {
                warn!("Could not obtain main window HWND for SMTC: {err}");
                None
            }
        };

        let (tx, rx) = mpsc::channel::<SmtcUpdate>();
        let app_handle = app.clone();

        std::thread::spawn(move || {
            let hwnd = hwnd_addr.map(|addr| addr as *mut std::ffi::c_void);
            let config = PlatformConfig {
                dbus_name: "sonora",
                display_name: "Sonora",
                hwnd,
            };

            let mut controls = match MediaControls::new(config) {
                Ok(c) => c,
                Err(err) => {
                    warn!("Failed to initialize Windows SMTC MediaControls: {err:?}");
                    return;
                }
            };

            let emit_handle = app_handle.clone();
            if let Err(err) = controls.attach(move |event: MediaControlEvent| {
                let payload = match event {
                    MediaControlEvent::Play => Some(SmtcEventPayload {
                        action: "play".into(),
                        position_secs: None,
                    }),
                    MediaControlEvent::Pause => Some(SmtcEventPayload {
                        action: "pause".into(),
                        position_secs: None,
                    }),
                    MediaControlEvent::Toggle => Some(SmtcEventPayload {
                        action: "toggle".into(),
                        position_secs: None,
                    }),
                    MediaControlEvent::Next => Some(SmtcEventPayload {
                        action: "next".into(),
                        position_secs: None,
                    }),
                    MediaControlEvent::Previous => Some(SmtcEventPayload {
                        action: "previous".into(),
                        position_secs: None,
                    }),
                    MediaControlEvent::Stop => Some(SmtcEventPayload {
                        action: "stop".into(),
                        position_secs: None,
                    }),
                    MediaControlEvent::SetPosition(pos) => Some(SmtcEventPayload {
                        action: "seek".into(),
                        position_secs: Some(pos.0.as_secs_f64()),
                    }),
                    _ => None,
                };
                if let Some(p) = payload {
                    let _ = emit_handle.emit("smtc://command", p);
                }
            }) {
                warn!("Failed to attach SMTC event listener: {err:?}");
                return;
            }

            while let Ok(update) = rx.recv() {
                let dur = update
                    .duration_secs
                    .filter(|d| *d > 0.0)
                    .map(Duration::from_secs_f64);
                let pos = update
                    .position_secs
                    .filter(|p| *p >= 0.0)
                    .map(|p| MediaPosition(Duration::from_secs_f64(p)));

                let playback = if update.is_playing {
                    MediaPlayback::Playing { progress: pos }
                } else {
                    MediaPlayback::Paused { progress: pos }
                };

                let _ = controls.set_playback(playback);
                let _ = controls.set_metadata(MediaMetadata {
                    title: Some(&update.title),
                    artist: Some(&update.artist),
                    album: Some(&update.album),
                    cover_url: update.cover_url.as_deref(),
                    duration: dur,
                });
            }
        });

        Self { tx: Some(tx) }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn init(_app: &AppHandle, _window: &WebviewWindow) -> Self {
        Self { tx: None }
    }

    pub fn update(&self, payload: SmtcUpdate) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(payload);
        }
    }
}
