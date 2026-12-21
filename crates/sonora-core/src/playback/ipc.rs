use crate::models::{PlayParams, QueueTrack, RepeatMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDevice {
    pub device_id: String,
    pub label: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DrmQueueItem {
    pub id: String,
    pub catalog_id: Option<String>,
    pub library_id: Option<String>,
    pub kind: String,
    pub play_params: Option<PlayParams>,
    pub title: String,
    pub artist: String,
}

impl DrmQueueItem {
    pub fn from_queue_track(track: &QueueTrack) -> Self {
        let library_id = if track.id.starts_with("i.") || track.id.starts_with("l.") {
            Some(track.id.clone())
        } else {
            None
        };
        let kind = track
            .kind
            .clone()
            .or_else(|| track.play_params.as_ref().map(|p| p.kind.clone()))
            .unwrap_or_else(|| {
                if library_id.is_some() {
                    "library-songs".into()
                } else {
                    "songs".into()
                }
            });
        Self {
            id: track.id.clone(),
            catalog_id: track.catalog_id.clone(),
            library_id,
            kind,
            play_params: track.play_params.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DrmCommand {
    Initialize {
        developer_token: String,
        media_user_token: Option<String>,
        storefront: String,
        proxy_port: u16,
    },
    SetQueueAndPlay {
        items: Vec<DrmQueueItem>,
        start_index: usize,
    },
    Play,
    Pause,
    Stop,
    Seek {
        secs: f64,
    },
    SkipNext,
    SkipPrevious,
    SetVolume {
        volume: f32,
    },
    SetRepeat {
        mode: RepeatMode,
    },
    SetBitrate {
        high: bool,
    },
    ListOutputDevices,
    SetOutputDevice {
        device_id: String,
    },
    SetEqGains {
        gains: [f32; 10],
    },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DrmEvent {
    Ready {
        widevine_supported: bool,
        detail: String,
    },
    NowPlayingChanged {
        item_id: Option<String>,
        duration_secs: f64,
    },
    PlaybackStateChanged {
        is_playing: bool,
        position_secs: f64,
        duration_secs: f64,
    },
    PositionTick {
        position_secs: f64,
        duration_secs: f64,
    },
    OutputDevices {
        devices: Vec<AudioOutputDevice>,
    },
    EqStatus {
        drm_blocked: bool,
        detail: String,
    },
    Error {
        code: String,
        message: String,
    },
}
