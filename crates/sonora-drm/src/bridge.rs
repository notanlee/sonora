use crate::error::{DrmError, DrmResult};
use sonora_core::models::RepeatMode;
use sonora_core::playback::ipc::{AudioOutputDevice, DrmCommand, DrmEvent, DrmQueueItem};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub fn encode_command(cmd: &DrmCommand) -> DrmResult<String> {
    Ok(serde_json::to_string(cmd)?)
}

pub fn decode_command(raw: &str) -> DrmResult<DrmCommand> {
    Ok(serde_json::from_str(raw)?)
}

pub fn encode_event(evt: &DrmEvent) -> DrmResult<String> {
    Ok(serde_json::to_string(evt)?)
}

pub fn decode_event(raw: &str) -> DrmResult<DrmEvent> {
    Ok(serde_json::from_str(raw)?)
}

#[derive(Debug, Clone)]
pub struct MockBridgeState {
    pub initialized: bool,
    pub storefront: String,
    pub proxy_port: u16,
    pub widevine_supported: bool,
    pub eq_drm_blocked: bool,
    pub queue: Vec<DrmQueueItem>,
    pub current_index: usize,
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f32,
    pub repeat: RepeatMode,
    pub high_bitrate: bool,
    pub output_device_id: String,
    pub eq_gains: [f32; 10],
    pub devices: Vec<AudioOutputDevice>,
    pub shutdown_called: bool,
}

impl Default for MockBridgeState {
    fn default() -> Self {
        Self {
            initialized: false,
            storefront: "us".to_string(),
            proxy_port: 0,
            widevine_supported: true,
            eq_drm_blocked: true,
            queue: Vec::new(),
            current_index: 0,
            is_playing: false,
            position_secs: 0.0,
            duration_secs: 180.0,
            volume: 0.85,
            repeat: RepeatMode::Off,
            high_bitrate: true,
            output_device_id: "default".to_string(),
            eq_gains: [0.0; 10],
            devices: vec![
                AudioOutputDevice {
                    device_id: "default".to_string(),
                    label: "System Default".to_string(),
                    is_default: true,
                },
                AudioOutputDevice {
                    device_id: "dac-1".to_string(),
                    label: "USB Audio DAC".to_string(),
                    is_default: false,
                },
            ],
            shutdown_called: false,
        }
    }
}

/// Deterministic in-memory bridge simulator exercising full JSON round-trip
/// for `DrmCommand` -> `DrmEvent` without requiring a live Edge WebView2 process.
#[derive(Clone)]
pub struct MockDrmBridge {
    state: Arc<Mutex<MockBridgeState>>,
    events_tx: broadcast::Sender<DrmEvent>,
}

impl MockDrmBridge {
    pub fn new(initial: MockBridgeState) -> Self {
        let (events_tx, _) = broadcast::channel(64);
        Self {
            state: Arc::new(Mutex::new(initial)),
            events_tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DrmEvent> {
        self.events_tx.subscribe()
    }

    pub fn state(&self) -> MockBridgeState {
        self.state.lock().expect("mock bridge lock").clone()
    }

    pub fn send(&self, cmd: DrmCommand) -> DrmResult<()> {
        let json = encode_command(&cmd)?;
        let decoded = decode_command(&json)?;
        let events = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| DrmError::ChannelClosed)?;
            Self::process_command(&mut guard, decoded)
        };
        for evt in events {
            let evt_json = encode_event(&evt)?;
            let round_tripped = decode_event(&evt_json)?;
            let _ = self.events_tx.send(round_tripped);
        }
        Ok(())
    }

    fn process_command(state: &mut MockBridgeState, cmd: DrmCommand) -> Vec<DrmEvent> {
        match cmd {
            DrmCommand::Initialize {
                developer_token,
                media_user_token: _,
                storefront,
                proxy_port,
            } => {
                if developer_token.trim().is_empty() {
                    return vec![DrmEvent::Error {
                        code: "INVALID_TOKEN".to_string(),
                        message: "Developer token must not be empty".to_string(),
                    }];
                }
                state.initialized = true;
                state.storefront = storefront;
                state.proxy_port = proxy_port;
                vec![DrmEvent::Ready {
                    widevine_supported: state.widevine_supported,
                    detail: if state.widevine_supported {
                        "Widevine CDM (com.widevine.alpha) active.".to_string()
                    } else {
                        "Widevine CDM unavailable.".to_string()
                    },
                }]
            }
            DrmCommand::SetQueueAndPlay { items, start_index } => {
                if !state.initialized {
                    return vec![DrmEvent::Error {
                        code: "NOT_INITIALIZED".to_string(),
                        message: "Worker not initialized".to_string(),
                    }];
                }
                if items.is_empty() {
                    return Vec::new();
                }
                let idx = start_index.min(items.len() - 1);
                let item = &items[idx];
                let resolved_id = item
                    .catalog_id
                    .clone()
                    .or_else(|| {
                        if item.id.starts_with("i.") || item.id.starts_with("l.") {
                            Some(format!("catalog-eq-{}", item.id))
                        } else {
                            Some(item.id.clone())
                        }
                    });
                state.queue = items;
                state.current_index = idx;
                state.is_playing = true;
                state.position_secs = 0.0;
                vec![
                    DrmEvent::NowPlayingChanged {
                        item_id: resolved_id,
                        duration_secs: state.duration_secs,
                    },
                    DrmEvent::PlaybackStateChanged {
                        is_playing: true,
                        position_secs: 0.0,
                        duration_secs: state.duration_secs,
                    },
                ]
            }
            DrmCommand::Play => {
                state.is_playing = true;
                vec![DrmEvent::PlaybackStateChanged {
                    is_playing: true,
                    position_secs: state.position_secs,
                    duration_secs: state.duration_secs,
                }]
            }
            DrmCommand::Pause => {
                state.is_playing = false;
                vec![DrmEvent::PlaybackStateChanged {
                    is_playing: false,
                    position_secs: state.position_secs,
                    duration_secs: state.duration_secs,
                }]
            }
            DrmCommand::Stop => {
                state.is_playing = false;
                state.position_secs = 0.0;
                vec![DrmEvent::PlaybackStateChanged {
                    is_playing: false,
                    position_secs: 0.0,
                    duration_secs: state.duration_secs,
                }]
            }
            DrmCommand::Seek { secs } => {
                state.position_secs = secs.max(0.0);
                vec![DrmEvent::PositionTick {
                    position_secs: state.position_secs,
                    duration_secs: state.duration_secs,
                }]
            }
            DrmCommand::SkipNext => {
                if state.current_index + 1 < state.queue.len() {
                    state.current_index += 1;
                    state.position_secs = 0.0;
                    let id = state.queue[state.current_index].id.clone();
                    vec![DrmEvent::NowPlayingChanged {
                        item_id: Some(id),
                        duration_secs: state.duration_secs,
                    }]
                } else {
                    Vec::new()
                }
            }
            DrmCommand::SkipPrevious => {
                if state.current_index > 0 {
                    state.current_index -= 1;
                    state.position_secs = 0.0;
                    let id = state.queue[state.current_index].id.clone();
                    vec![DrmEvent::NowPlayingChanged {
                        item_id: Some(id),
                        duration_secs: state.duration_secs,
                    }]
                } else {
                    state.position_secs = 0.0;
                    vec![DrmEvent::PositionTick {
                        position_secs: 0.0,
                        duration_secs: state.duration_secs,
                    }]
                }
            }
            DrmCommand::SetVolume { volume } => {
                state.volume = volume.clamp(0.0, 1.0);
                Vec::new()
            }
            DrmCommand::SetRepeat { mode } => {
                state.repeat = mode;
                Vec::new()
            }
            DrmCommand::SetBitrate { high } => {
                state.high_bitrate = high;
                Vec::new()
            }
            DrmCommand::ListOutputDevices => vec![DrmEvent::OutputDevices {
                devices: state.devices.clone(),
            }],
            DrmCommand::SetOutputDevice { device_id } => {
                if state.devices.iter().any(|d| d.device_id == device_id) {
                    state.output_device_id = device_id;
                    Vec::new()
                } else {
                    vec![DrmEvent::Error {
                        code: "UNKNOWN_DEVICE".to_string(),
                        message: format!("Output device not found: {device_id}"),
                    }]
                }
            }
            DrmCommand::SetEqGains { gains } => {
                state.eq_gains = gains.map(|g| g.clamp(-12.0, 12.0));
                vec![DrmEvent::EqStatus {
                    drm_blocked: state.eq_drm_blocked,
                    detail: if state.eq_drm_blocked {
                        "Widevine EME mediaKeys active; Web Audio createMediaElementSource blocked by DRM."
                            .to_string()
                    } else {
                        "Web Audio 10-band EQ active.".to_string()
                    },
                }]
            }
            DrmCommand::Shutdown => {
                state.shutdown_called = true;
                state.is_playing = false;
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonora_core::models::PlayParams;

    fn sample_commands() -> Vec<DrmCommand> {
        vec![
            DrmCommand::Initialize {
                developer_token: "dev.jwt.token".into(),
                media_user_token: Some("mut-token".into()),
                storefront: "vn".into(),
                proxy_port: 14280,
            },
            DrmCommand::SetQueueAndPlay {
                items: vec![
                    DrmQueueItem {
                        id: "i.12345".into(),
                        catalog_id: None,
                        library_id: Some("i.12345".into()),
                        kind: "library-songs".into(),
                        play_params: Some(PlayParams {
                            id: "i.12345".into(),
                            kind: "song".into(),
                            catalog_id: Some("1698451234".into()),
                            is_library: Some(true),
                            reporting: Some(true),
                            format: None,
                            station_hash: None,
                        }),
                        title: "Đánh Đổi".into(),
                        artist: "Obito & RPT MCK".into(),
                    },
                    DrmQueueItem {
                        id: "1700000001".into(),
                        catalog_id: Some("1700000001".into()),
                        library_id: None,
                        kind: "songs".into(),
                        play_params: None,
                        title: "Next Track".into(),
                        artist: "Artist".into(),
                    },
                ],
                start_index: 0,
            },
            DrmCommand::Play,
            DrmCommand::Pause,
            DrmCommand::Stop,
            DrmCommand::Seek { secs: 42.5 },
            DrmCommand::SkipNext,
            DrmCommand::SkipPrevious,
            DrmCommand::SetVolume { volume: 0.72 },
            DrmCommand::SetRepeat {
                mode: RepeatMode::One,
            },
            DrmCommand::SetBitrate { high: true },
            DrmCommand::ListOutputDevices,
            DrmCommand::SetOutputDevice {
                device_id: "dac-1".into(),
            },
            DrmCommand::SetEqGains {
                gains: [3.0, 2.0, 0.0, -1.5, 0.0, 1.0, 2.5, 3.0, 1.0, 0.0],
            },
            DrmCommand::Shutdown,
        ]
    }

    #[test]
    fn drm_command_and_event_json_round_trip() {
        for cmd in sample_commands() {
            let encoded = encode_command(&cmd).expect("encode command");
            let decoded = decode_command(&encoded).expect("decode command");
            assert_eq!(cmd, decoded);
        }

        let events = vec![
            DrmEvent::Ready {
                widevine_supported: true,
                detail: "ok".into(),
            },
            DrmEvent::NowPlayingChanged {
                item_id: Some("1698451234".into()),
                duration_secs: 215.4,
            },
            DrmEvent::PlaybackStateChanged {
                is_playing: true,
                position_secs: 12.3,
                duration_secs: 215.4,
            },
            DrmEvent::PositionTick {
                position_secs: 12.75,
                duration_secs: 215.4,
            },
            DrmEvent::OutputDevices {
                devices: vec![AudioOutputDevice {
                    device_id: "default".into(),
                    label: "Speakers".into(),
                    is_default: true,
                }],
            },
            DrmEvent::EqStatus {
                drm_blocked: true,
                detail: "Widevine EME blocked".into(),
            },
            DrmEvent::Error {
                code: "DRM_ERR".into(),
                message: "sample".into(),
            },
        ];

        for evt in events {
            let encoded = encode_event(&evt).expect("encode event");
            let decoded = decode_event(&encoded).expect("decode event");
            assert_eq!(evt, decoded);
        }
    }

    #[test]
    fn drm_command_json_wire_format_matches_js_shim_contract() {
        let init_json = encode_command(&DrmCommand::Initialize {
            developer_token: "jwt".into(),
            media_user_token: Some("mut".into()),
            storefront: "us".into(),
            proxy_port: 14280,
        })
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&init_json).unwrap();
        assert_eq!(v["type"], "initialize");
        assert_eq!(v["developer_token"], "jwt");
        assert_eq!(v["media_user_token"], "mut");
        assert_eq!(v["storefront"], "us");
        assert_eq!(v["proxy_port"], 14280);

        let eq_json = encode_event(&DrmEvent::EqStatus {
            drm_blocked: true,
            detail: "blocked".into(),
        })
        .unwrap();
        let ev: serde_json::Value = serde_json::from_str(&eq_json).unwrap();
        assert_eq!(ev["type"], "eqStatus");
        assert_eq!(ev["drm_blocked"], true);
        assert_eq!(ev["detail"], "blocked");
    }

    #[tokio::test]
    async fn mocked_bridge_handles_full_playback_and_device_lifecycle() {
        let bridge = MockDrmBridge::new(MockBridgeState::default());
        let mut rx = bridge.subscribe();

        for cmd in sample_commands() {
            bridge.send(cmd).unwrap();
        }

        let mut received = Vec::new();
        while let Ok(evt) = rx.try_recv() {
            received.push(evt);
        }

        assert!(received
            .iter()
            .any(|e| matches!(e, DrmEvent::Ready { widevine_supported: true, .. })));
        assert!(received
            .iter()
            .any(|e| matches!(e, DrmEvent::NowPlayingChanged { item_id: Some(id), .. } if id == "catalog-eq-i.12345")));
        assert!(received
            .iter()
            .any(|e| matches!(e, DrmEvent::PositionTick { position_secs, .. } if (*position_secs - 42.5).abs() < 1e-6)));
        assert!(received
            .iter()
            .any(|e| matches!(e, DrmEvent::OutputDevices { devices } if devices.len() == 2)));
        assert!(received
            .iter()
            .any(|e| matches!(e, DrmEvent::EqStatus { drm_blocked: true, .. })));

        let st = bridge.state();
        assert!(st.shutdown_called);
        assert_eq!(st.output_device_id, "dac-1");
        assert_eq!(st.repeat, RepeatMode::One);
        assert!((st.volume - 0.72).abs() < 1e-5);
        assert!((st.eq_gains[0] - 3.0).abs() < 1e-5);
    }
}
