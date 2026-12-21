use serde::{Deserialize, Serialize};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tracing::warn;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SmtcAction {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    Seek(f64),
    SetPosition(f64),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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

enum SmtcWorkerCmd {
    Update(SmtcUpdate),
    Shutdown,
}

#[derive(Clone)]
pub struct SmtcController {
    tx: Option<Sender<SmtcWorkerCmd>>,
}

impl SmtcController {
    /// Initializes Windows SMTC (`souvlaki::MediaControls`) attached to the native `HWND`
    /// and returns `(controller, action_receiver)`.
    pub fn init(hwnd: Option<isize>) -> Result<(Self, UnboundedReceiver<SmtcAction>), String> {
        let (action_tx, action_rx) = unbounded_channel::<SmtcAction>();
        let controller = Self::init_with_sender(hwnd, action_tx)?;
        Ok((controller, action_rx))
    }

    #[cfg(target_os = "windows")]
    pub fn init_with_sender(
        hwnd: Option<isize>,
        action_tx: UnboundedSender<SmtcAction>,
    ) -> Result<Self, String> {
        let hwnd_addr = hwnd.filter(|h| *h != 0);
        let (cmd_tx, cmd_rx) = mpsc::channel::<SmtcWorkerCmd>();
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), String>>(1);

        std::thread::Builder::new()
            .name("sonora-smtc".into())
            .spawn(move || {
                let hwnd_ptr = hwnd_addr.map(|addr| addr as *mut std::ffi::c_void);
                let config = PlatformConfig {
                    dbus_name: "sonora",
                    display_name: "Sonora",
                    hwnd: hwnd_ptr,
                };

                let mut controls = match MediaControls::new(config) {
                    Ok(c) => c,
                    Err(err) => {
                        let msg = format!("Failed to initialize Windows SMTC MediaControls: {err:?}");
                        warn!("{msg}");
                        let _ = init_tx.send(Err(msg));
                        return;
                    }
                };

                if let Err(err) = controls.attach(move |event: MediaControlEvent| {
                    if let Some(action) = map_media_event(event) {
                        let _ = action_tx.send(action);
                    }
                }) {
                    let msg = format!("Failed to attach SMTC event listener: {err:?}");
                    warn!("{msg}");
                    let _ = init_tx.send(Err(msg));
                    return;
                }

                let _ = init_tx.send(Ok(()));

                while let Ok(cmd) = cmd_rx.recv() {
                    match cmd {
                        SmtcWorkerCmd::Shutdown => break,
                        SmtcWorkerCmd::Update(update) => {
                            apply_smtc_update(&mut controls, &update);
                        }
                    }
                }
            })
            .map_err(|e| format!("Failed to spawn SMTC worker thread: {e}"))?;

        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self { tx: Some(cmd_tx) }),
            Ok(Err(err)) => Err(err),
            Err(err) => Err(format!("SMTC worker exited during initialization: {err}")),
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn init_with_sender(
        _hwnd: Option<isize>,
        _action_tx: UnboundedSender<SmtcAction>,
    ) -> Result<Self, String> {
        Ok(Self { tx: None })
    }

    pub fn noop() -> Self {
        Self { tx: None }
    }

    pub fn update(&self, payload: SmtcUpdate) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(SmtcWorkerCmd::Update(payload));
        }
    }

    pub fn shutdown(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(SmtcWorkerCmd::Shutdown);
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_smtc_update(controls: &mut MediaControls, update: &SmtcUpdate) {
    let dur = update
        .duration_secs
        .filter(|d| d.is_finite() && *d > 0.0)
        .map(Duration::from_secs_f64);
    let pos = update
        .position_secs
        .filter(|p| p.is_finite() && *p >= 0.0)
        .map(|p| MediaPosition(Duration::from_secs_f64(p)));

    let playback = if update.is_playing {
        MediaPlayback::Playing { progress: pos }
    } else {
        MediaPlayback::Paused { progress: pos }
    };

    if let Err(err) = controls.set_playback(playback) {
        warn!("SMTC set_playback failed: {err:?}");
    }
    if let Err(err) = controls.set_metadata(MediaMetadata {
        title: Some(&update.title),
        artist: Some(&update.artist),
        album: Some(&update.album),
        cover_url: update.cover_url.as_deref(),
        duration: dur,
    }) {
        warn!("SMTC set_metadata failed: {err:?}");
    }
}

pub fn map_media_event(event: MediaControlEvent) -> Option<SmtcAction> {
    match event {
        MediaControlEvent::Play => Some(SmtcAction::Play),
        MediaControlEvent::Pause => Some(SmtcAction::Pause),
        MediaControlEvent::Toggle => Some(SmtcAction::Toggle),
        MediaControlEvent::Next => Some(SmtcAction::Next),
        MediaControlEvent::Previous => Some(SmtcAction::Previous),
        MediaControlEvent::Stop => Some(SmtcAction::Stop),
        MediaControlEvent::Seek(dir) => match dir {
            SeekDirection::Forward => Some(SmtcAction::Seek(10.0)),
            SeekDirection::Backward => Some(SmtcAction::Seek(-10.0)),
        },
        MediaControlEvent::SeekBy(dir, dur) => {
            let secs = dur.as_secs_f64();
            let delta = match dir {
                SeekDirection::Forward => secs,
                SeekDirection::Backward => -secs,
            };
            Some(SmtcAction::Seek(delta))
        }
        MediaControlEvent::SetPosition(pos) => Some(SmtcAction::SetPosition(pos.0.as_secs_f64())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_all_smtc_events_cleanly() {
        assert_eq!(map_media_event(MediaControlEvent::Play), Some(SmtcAction::Play));
        assert_eq!(map_media_event(MediaControlEvent::Pause), Some(SmtcAction::Pause));
        assert_eq!(map_media_event(MediaControlEvent::Toggle), Some(SmtcAction::Toggle));
        assert_eq!(map_media_event(MediaControlEvent::Next), Some(SmtcAction::Next));
        assert_eq!(
            map_media_event(MediaControlEvent::Previous),
            Some(SmtcAction::Previous)
        );
        assert_eq!(map_media_event(MediaControlEvent::Stop), Some(SmtcAction::Stop));
        assert_eq!(
            map_media_event(MediaControlEvent::SeekBy(
                SeekDirection::Backward,
                Duration::from_secs(5)
            )),
            Some(SmtcAction::Seek(-5.0))
        );
        assert_eq!(
            map_media_event(MediaControlEvent::SetPosition(MediaPosition(
                Duration::from_secs_f64(42.5)
            ))),
            Some(SmtcAction::SetPosition(42.5))
        );
    }
}
