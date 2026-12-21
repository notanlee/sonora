use crate::models::{ParsedLyrics, QueueTrack, RepeatMode};
use crate::playback::ipc::{DrmCommand, DrmEvent, DrmQueueItem};
use std::time::{Duration, Instant};

pub const SOUND_CHECK_CEILING: f32 = 0.88;
pub const VOLUME_DISPATCH_INTERVAL_MS: u64 = 40; // 25 Hz (within 20-30 Hz)
pub const MAX_LOADING_TIMEOUT_MS: u64 = 5000;
const SEEK_GUARD_WINDOW: Duration = Duration::from_millis(1200);
const SEEK_GUARD_TOLERANCE_SECS: f64 = 1.5;
const MAX_HISTORY_LEN: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionPhase {
    Idle,
    FadingOut,
    Loading,
    FadingIn,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LyricsViewState {
    pub lyrics: Option<ParsedLyrics>,
    pub loading: bool,
    pub offset_ms: i64, // clamped -5000..=5000
    pub smooth_mode: bool,
    pub active_line_index: Option<usize>,
    pub scroll_offset_y: f32,
    pub user_scrolling: bool,
    pub reset_scroll_seq: u64, // incremented on ANY track switch, Previous restart, or seek < 500ms
}

impl Default for LyricsViewState {
    fn default() -> Self {
        Self {
            lyrics: None,
            loading: false,
            offset_ms: 0,
            smooth_mode: true,
            active_line_index: None,
            scroll_offset_y: 0.0,
            user_scrolling: false,
            reset_scroll_seq: 0,
        }
    }
}

impl LyricsViewState {
    pub fn set_offset_ms(&mut self, offset_ms: i64) {
        self.offset_ms = offset_ms.clamp(-5000, 5000);
    }

    pub fn adjust_offset_ms(&mut self, delta_ms: i64) {
        self.offset_ms = (self.offset_ms + delta_ms).clamp(-5000, 5000);
    }

    pub fn set_lyrics(&mut self, lyrics: Option<ParsedLyrics>, pos_ms: u64) {
        self.lyrics = lyrics;
        self.loading = false;
        self.active_line_index = None;
        self.tick(pos_ms);
    }

    pub fn reset_for_restart(&mut self) {
        self.active_line_index = None;
        self.user_scrolling = false;
        self.scroll_offset_y = 0.0;
        self.reset_scroll_seq = self.reset_scroll_seq.saturating_add(1);
    }

    pub fn tick(&mut self, pos_ms: u64) {
        let effective_ms = (pos_ms as i64 + self.offset_ms).max(0) as u64;
        let next_active = match self.lyrics {
            Some(ref lyr) if lyr.is_synced && !lyr.lines.is_empty() => {
                let mut found = None;
                for (i, line) in lyr.lines.iter().enumerate() {
                    if effective_ms >= line.start_ms {
                        found = Some(i);
                    } else {
                        break;
                    }
                }
                found
            }
            _ => None,
        };

        if self.active_line_index.is_some() && next_active.is_none() && !self.user_scrolling {
            self.scroll_offset_y = 0.0;
        }
        self.active_line_index = next_active;
    }
}

#[derive(Debug, Clone)]
pub struct PlaybackEngine {
    pub active_req_id: u64,
    pub current_track: Option<QueueTrack>,
    pub queue: Vec<QueueTrack>,
    pub unshuffled_queue: Vec<QueueTrack>,
    pub history: Vec<QueueTrack>,
    pub is_playing: bool,
    pub transition_phase: TransitionPhase,
    pub position_secs: f64,
    pub live_pos_ms: u64,
    pub duration_secs: f64,
    pub volume: f32,
    pub effective_volume: f32,
    pub is_muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub autoplay: bool,
    pub sound_check: bool,
    pub crossfade_secs: f32,
    pub lyrics: LyricsViewState,

    transition_elapsed_ms: u64,
    loading_elapsed_ms: u64,
    fade_out_duration_ms: u64,
    fade_in_duration_ms: u64,
    fade_start_vol: f32,
    fade_target_vol: f32,
    pending_queue_items: Option<Vec<DrmQueueItem>>,
    last_volume_dispatch_ms: Option<u64>,
    pending_seek_guard: Option<(f64, Instant)>,
}

impl Default for PlaybackEngine {
    fn default() -> Self {
        let volume: f32 = 0.85;
        let sound_check = true;
        let eff = volume.min(SOUND_CHECK_CEILING);
        Self {
            active_req_id: 0,
            current_track: None,
            queue: Vec::new(),
            unshuffled_queue: Vec::new(),
            history: Vec::new(),
            is_playing: false,
            transition_phase: TransitionPhase::Idle,
            position_secs: 0.0,
            live_pos_ms: 0,
            duration_secs: 0.0,
            volume,
            effective_volume: eff,
            is_muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            autoplay: true,
            sound_check,
            crossfade_secs: 0.0,
            lyrics: LyricsViewState::default(),
            transition_elapsed_ms: 0,
            loading_elapsed_ms: 0,
            fade_out_duration_ms: 0,
            fade_in_duration_ms: 0,
            fade_start_vol: eff,
            fade_target_vol: eff,
            pending_queue_items: None,
            last_volume_dispatch_ms: None,
            pending_seek_guard: None,
        }
    }
}

impl PlaybackEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn target_effective_volume(&self) -> f32 {
        if self.is_muted {
            return 0.0;
        }
        let clamped = self.volume.clamp(0.0, 1.0);
        if self.sound_check {
            clamped.min(SOUND_CHECK_CEILING)
        } else {
            clamped
        }
    }

    pub fn cosine_fade(t: f32) -> f32 {
        0.5 * (1.0 - (std::f32::consts::PI * t.clamp(0.0, 1.0)).cos())
    }

    pub fn play_tracks(
        &mut self,
        tracks: Vec<QueueTrack>,
        start_index: usize,
    ) -> Vec<DrmCommand> {
        if tracks.is_empty() {
            return Vec::new();
        }
        let idx = start_index.min(tracks.len() - 1);
        let selected = tracks[idx].clone();
        let remaining: Vec<QueueTrack> = tracks.into_iter().skip(idx + 1).collect();

        let mut next_history = self.history.clone();
        if self.transition_phase == TransitionPhase::Idle {
            if let Some(prev) = self.current_track.clone() {
                next_history.insert(0, prev);
                next_history.truncate(MAX_HISTORY_LEN);
            }
        }
        self.start_track_internal(selected, remaining, next_history, false)
    }

    pub fn play_queue_index(&mut self, index: usize) -> Vec<DrmCommand> {
        if index >= self.queue.len() {
            return Vec::new();
        }
        let tracks = self.queue[index..].to_vec();
        self.play_tracks(tracks, 0)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Vec<DrmCommand> {
        if self.repeat == RepeatMode::One && self.current_track.is_some() {
            return self.restart_current_track();
        }

        if !self.queue.is_empty() {
            let mut rest = self.queue.clone();
            let next_track = rest.remove(0);
            let mut next_history = self.history.clone();
            if let Some(prev) = self.current_track.clone() {
                next_history.insert(0, prev);
                next_history.truncate(MAX_HISTORY_LEN);
            }
            return self.start_track_internal(next_track, rest, next_history, true);
        }

        if self.repeat == RepeatMode::All && !self.history.is_empty() {
            let mut full: Vec<QueueTrack> = self.history.iter().rev().cloned().collect();
            if let Some(curr) = self.current_track.clone() {
                full.push(curr);
            }
            if !full.is_empty() {
                let first = full.remove(0);
                return self.start_track_internal(first, full, Vec::new(), true);
            }
        }

        self.stop()
    }

    pub fn previous(&mut self) -> Vec<DrmCommand> {
        let Some(curr) = self.current_track.clone() else {
            return Vec::new();
        };

        if self.position_secs > 3.0 || self.history.is_empty() {
            return self.restart_current_track();
        }

        let mut next_history = self.history.clone();
        let prev_track = next_history.remove(0);
        let mut next_queue = Vec::with_capacity(1 + self.queue.len());
        next_queue.push(curr);
        next_queue.extend(self.queue.iter().cloned());

        self.start_track_internal(prev_track, next_queue, next_history, true)
    }

    fn restart_current_track(&mut self) -> Vec<DrmCommand> {
        self.active_req_id = self.active_req_id.saturating_add(1);
        let was_transitioning = self.transition_phase != TransitionPhase::Idle;
        self.pending_queue_items = None;
        self.transition_phase = TransitionPhase::Idle;
        self.transition_elapsed_ms = 0;
        self.loading_elapsed_ms = 0;
        self.fade_out_duration_ms = 0;
        self.fade_in_duration_ms = 0;
        self.last_volume_dispatch_ms = None;

        let target_vol = self.target_effective_volume();
        self.effective_volume = target_vol;
        self.fade_target_vol = target_vol;

        self.position_secs = 0.0;
        self.live_pos_ms = 0;
        self.pending_seek_guard = Some((0.0, Instant::now()));
        self.lyrics.reset_for_restart();

        let mut cmds = Vec::with_capacity(3);
        if was_transitioning {
            cmds.push(DrmCommand::SetVolume { volume: target_vol });
        }
        cmds.push(DrmCommand::Seek { secs: 0.0 });
        if self.is_playing {
            cmds.push(DrmCommand::Play);
        }
        cmds
    }

    fn start_track_internal(
        &mut self,
        selected: QueueTrack,
        mut remaining: Vec<QueueTrack>,
        next_history: Vec<QueueTrack>,
        preserve_unshuffled: bool,
    ) -> Vec<DrmCommand> {
        let prev_track = self.current_track.clone();
        let was_playing = self.is_playing;

        self.active_req_id = self.active_req_id.saturating_add(1);
        let req_id = self.active_req_id;

        if !preserve_unshuffled {
            self.unshuffled_queue = remaining.clone();
            if self.shuffle && remaining.len() > 1 {
                remaining.reverse();
            }
        }

        let track_changed = prev_track
            .as_ref()
            .is_none_or(|p| p.id != selected.id);

        self.current_track = Some(selected.clone());
        self.queue = remaining.clone();
        self.history = next_history;
        self.position_secs = 0.0;
        self.live_pos_ms = 0;
        self.pending_seek_guard = None;
        self.duration_secs = if selected.duration_ms > 0 {
            selected.duration_ms as f64 / 1000.0
        } else {
            0.0
        };
        self.is_playing = true;

        if track_changed {
            self.lyrics.lyrics = None;
            self.lyrics.loading = true;
        }
        self.lyrics.reset_for_restart();

        let queue_for_drm: Vec<DrmQueueItem> = if self.repeat == RepeatMode::One {
            vec![DrmQueueItem::from_queue_track(&selected)]
        } else {
            std::iter::once(&selected)
                .chain(remaining.iter())
                .map(DrmQueueItem::from_queue_track)
                .collect()
        };

        let target_vol = self.target_effective_volume();
        self.fade_target_vol = target_vol;
        self.loading_elapsed_ms = 0;
        self.transition_elapsed_ms = 0;
        self.last_volume_dispatch_ms = None;

        if prev_track.is_some()
            && was_playing
            && self.crossfade_secs > 0.0
            && !self.is_muted
            && self.effective_volume > 0.01
        {
            let total_ms = (self.crossfade_secs.clamp(0.2, 12.0) * 1000.0).round() as u64;
            let fade_out_ms = (total_ms / 3).clamp(120, 600);
            let fade_in_ms = (total_ms * 2 / 3).clamp(240, 2600);

            self.transition_phase = TransitionPhase::FadingOut;
            self.fade_out_duration_ms = fade_out_ms;
            self.fade_in_duration_ms = fade_in_ms;
            self.fade_start_vol = self.effective_volume;
            self.pending_queue_items = Some(queue_for_drm);
            // Wait for tick_transition to ramp out before issuing SetQueueAndPlay
            let _ = req_id;
            Vec::new()
        } else {
            self.fade_out_duration_ms = 0;
            self.fade_in_duration_ms = 0;
            self.pending_queue_items = None;
            self.effective_volume = target_vol;
            self.transition_phase = TransitionPhase::Loading;
            vec![
                DrmCommand::SetVolume { volume: target_vol },
                DrmCommand::SetQueueAndPlay {
                    items: queue_for_drm,
                    start_index: 0,
                },
            ]
        }
    }

    pub fn tick_transition(&mut self, dt_ms: u64) -> Vec<DrmCommand> {
        let mut cmds = Vec::new();
        match self.transition_phase {
            TransitionPhase::Idle => {}
            TransitionPhase::FadingOut => {
                self.transition_elapsed_ms = self.transition_elapsed_ms.saturating_add(dt_ms);
                let dur = self.fade_out_duration_ms.max(1);
                let t = (self.transition_elapsed_ms as f32 / dur as f32).clamp(0.0, 1.0);
                let fade = Self::cosine_fade(t);
                self.effective_volume = (self.fade_start_vol * (1.0 - fade)).max(0.0);

                let should_dispatch_vol = t >= 1.0
                    || self.last_volume_dispatch_ms.is_none_or(|prev| {
                        self.transition_elapsed_ms.saturating_sub(prev) >= VOLUME_DISPATCH_INTERVAL_MS
                    });
                if should_dispatch_vol {
                    self.last_volume_dispatch_ms = Some(self.transition_elapsed_ms);
                    cmds.push(DrmCommand::SetVolume {
                        volume: self.effective_volume,
                    });
                }

                if t >= 1.0 {
                    self.effective_volume = 0.0;
                    if let Some(items) = self.pending_queue_items.take() {
                        cmds.push(DrmCommand::SetQueueAndPlay {
                            items,
                            start_index: 0,
                        });
                    }
                    self.transition_phase = TransitionPhase::Loading;
                    self.transition_elapsed_ms = 0;
                    self.loading_elapsed_ms = 0;
                    self.last_volume_dispatch_ms = None;
                }
            }
            TransitionPhase::Loading => {
                self.loading_elapsed_ms = self.loading_elapsed_ms.saturating_add(dt_ms);
                if self.loading_elapsed_ms >= MAX_LOADING_TIMEOUT_MS {
                    self.enter_fade_in_or_idle(&mut cmds);
                }
            }
            TransitionPhase::FadingIn => {
                self.transition_elapsed_ms = self.transition_elapsed_ms.saturating_add(dt_ms);
                let dur = self.fade_in_duration_ms.max(1);
                let t = (self.transition_elapsed_ms as f32 / dur as f32).clamp(0.0, 1.0);
                let fade = Self::cosine_fade(t);
                let ceiling = if self.sound_check {
                    SOUND_CHECK_CEILING
                } else {
                    1.0
                };
                self.effective_volume = (self.fade_target_vol * fade).min(ceiling);

                let should_dispatch_vol = t >= 1.0
                    || self.last_volume_dispatch_ms.is_none_or(|prev| {
                        self.transition_elapsed_ms.saturating_sub(prev) >= VOLUME_DISPATCH_INTERVAL_MS
                    });
                if should_dispatch_vol {
                    self.last_volume_dispatch_ms = Some(self.transition_elapsed_ms);
                    cmds.push(DrmCommand::SetVolume {
                        volume: self.effective_volume,
                    });
                }

                if t >= 1.0 {
                    self.effective_volume = self.fade_target_vol.min(ceiling);
                    self.transition_phase = TransitionPhase::Idle;
                    self.transition_elapsed_ms = 0;
                    self.last_volume_dispatch_ms = None;
                }
            }
        }
        cmds
    }

    fn enter_fade_in_or_idle(&mut self, cmds: &mut Vec<DrmCommand>) {
        if self.fade_in_duration_ms > 0 && !self.is_muted && self.fade_target_vol > 0.01 {
            self.transition_phase = TransitionPhase::FadingIn;
            self.transition_elapsed_ms = 0;
            self.last_volume_dispatch_ms = Some(0);
            self.effective_volume = 0.0;
            cmds.push(DrmCommand::SetVolume { volume: 0.0 });
        } else {
            let target = self.target_effective_volume();
            self.effective_volume = target;
            self.transition_phase = TransitionPhase::Idle;
            self.transition_elapsed_ms = 0;
            self.last_volume_dispatch_ms = None;
            cmds.push(DrmCommand::SetVolume { volume: target });
        }
    }

    fn does_item_id_match_current(&self, item_id: &str) -> bool {
        let Some(ref track) = self.current_track else {
            return false;
        };
        if track.id == item_id || track.catalog_id.as_deref() == Some(item_id) {
            return true;
        }
        if let Some(ref pp) = track.play_params {
            if pp.id == item_id || pp.catalog_id.as_deref() == Some(item_id) {
                return true;
            }
        }
        false
    }

    /// Returns `true` if `incoming_pos_secs` is stale and should be ignored while a
    /// recent restart/seek guard is active; clears the guard once expired or matched.
    fn should_ignore_stale_position(&mut self, incoming_pos_secs: f64) -> bool {
        let Some((target_secs, started_at)) = self.pending_seek_guard else {
            return false;
        };
        if started_at.elapsed() >= SEEK_GUARD_WINDOW {
            self.pending_seek_guard = None;
            return false;
        }
        if (incoming_pos_secs - target_secs).abs() <= SEEK_GUARD_TOLERANCE_SECS {
            self.pending_seek_guard = None;
            return false;
        }
        true
    }

    pub fn apply_drm_event(&mut self, event: DrmEvent) -> Vec<DrmCommand> {
        let mut cmds = Vec::new();
        match event {
            DrmEvent::NowPlayingChanged {
                item_id,
                duration_secs,
            } => {
                if let Some(ref id) = item_id {
                    if !self.does_item_id_match_current(id) {
                        return cmds;
                    }
                }
                if duration_secs > 0.0 {
                    self.duration_secs = duration_secs;
                }
                if self.transition_phase == TransitionPhase::Loading {
                    self.enter_fade_in_or_idle(&mut cmds);
                }
            }
            DrmEvent::PlaybackStateChanged {
                is_playing,
                position_secs,
                duration_secs,
            } => {
                if duration_secs > 0.0 {
                    self.duration_secs = duration_secs;
                }
                if self.transition_phase == TransitionPhase::Loading && is_playing {
                    self.enter_fade_in_or_idle(&mut cmds);
                }
                if self.transition_phase != TransitionPhase::FadingOut
                    && self.transition_phase != TransitionPhase::Loading
                {
                    self.is_playing = is_playing;
                    if !self.should_ignore_stale_position(position_secs) {
                        self.update_position_secs(position_secs);
                    }
                }
            }
            DrmEvent::PositionTick {
                position_secs,
                duration_secs,
            } => {
                if self.should_ignore_stale_position(position_secs) {
                    return cmds;
                }
                if duration_secs > 0.0 {
                    self.duration_secs = duration_secs;
                }
                if self.transition_phase != TransitionPhase::FadingOut
                    && self.transition_phase != TransitionPhase::Loading
                {
                    self.update_position_secs(position_secs);
                }
            }
            DrmEvent::Error { .. } => {
                if self.transition_phase != TransitionPhase::Idle {
                    self.transition_phase = TransitionPhase::Idle;
                    self.pending_queue_items = None;
                    self.is_playing = false;
                }
            }
            DrmEvent::Ready { .. } | DrmEvent::OutputDevices { .. } | DrmEvent::EqStatus { .. } => {}
        }
        cmds
    }

    pub fn update_position_secs(&mut self, secs: f64) {
        let clamped = secs.max(0.0);
        self.position_secs = clamped;
        self.live_pos_ms = (clamped * 1000.0).round() as u64;
        self.lyrics.tick(self.live_pos_ms);
    }

    pub fn update_position_ms(&mut self, pos_ms: u64) {
        self.live_pos_ms = pos_ms;
        self.position_secs = pos_ms as f64 / 1000.0;
        self.lyrics.tick(pos_ms);
    }

    pub fn seek(&mut self, secs: f64) -> Vec<DrmCommand> {
        self.active_req_id = self.active_req_id.saturating_add(1);
        let clamped = secs.max(0.0);
        self.position_secs = clamped;
        self.live_pos_ms = (clamped * 1000.0).round() as u64;
        self.pending_seek_guard = Some((clamped, Instant::now()));
        if self.live_pos_ms < 500 {
            self.lyrics.reset_for_restart();
        }
        self.lyrics.tick(self.live_pos_ms);
        vec![DrmCommand::Seek { secs: clamped }]
    }

    pub fn toggle_play_pause(&mut self) -> Vec<DrmCommand> {
        if self.current_track.is_none() {
            return Vec::new();
        }
        if self.is_playing {
            self.is_playing = false;
            vec![DrmCommand::Pause]
        } else {
            self.is_playing = true;
            vec![DrmCommand::Play]
        }
    }

    pub fn stop(&mut self) -> Vec<DrmCommand> {
        self.active_req_id = self.active_req_id.saturating_add(1);
        self.transition_phase = TransitionPhase::Idle;
        self.pending_queue_items = None;
        self.pending_seek_guard = None;
        self.is_playing = false;
        self.position_secs = 0.0;
        self.live_pos_ms = 0;
        self.lyrics.reset_for_restart();
        vec![DrmCommand::Stop]
    }

    pub fn set_volume(&mut self, volume: f32) -> Vec<DrmCommand> {
        let clamped = volume.clamp(0.0, 1.0);
        self.volume = clamped;
        self.is_muted = clamped <= 0.0001;
        let eff = self.target_effective_volume();
        self.effective_volume = eff;
        self.fade_target_vol = eff;
        vec![DrmCommand::SetVolume { volume: eff }]
    }

    pub fn toggle_mute(&mut self) -> Vec<DrmCommand> {
        self.is_muted = !self.is_muted;
        let eff = self.target_effective_volume();
        self.effective_volume = eff;
        self.fade_target_vol = eff;
        vec![DrmCommand::SetVolume { volume: eff }]
    }

    pub fn set_sound_check(&mut self, enabled: bool) -> Vec<DrmCommand> {
        self.sound_check = enabled;
        let eff = self.target_effective_volume();
        self.effective_volume = eff;
        self.fade_target_vol = eff;
        vec![DrmCommand::SetVolume { volume: eff }]
    }

    pub fn cycle_repeat(&mut self) -> Vec<DrmCommand> {
        self.repeat = self.repeat.cycle();
        vec![DrmCommand::SetRepeat { mode: self.repeat }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LyricLine, ParsedLyrics};

    fn make_track(id: &str, title: &str) -> QueueTrack {
        QueueTrack {
            id: id.into(),
            catalog_id: Some(format!("cat-{id}")),
            title: title.into(),
            artist: "Test Artist".into(),
            album: "Test Album".into(),
            album_id: None,
            artist_id: None,
            artwork_url: "https://example.com/{w}x{h}.jpg".into(),
            animated_video_url: None,
            duration_ms: 210_000,
            is_explicit: false,
            audio_traits: vec![],
            play_params: None,
            kind: Some("songs".into()),
        }
    }

    fn make_20_line_lyrics_with_intro() -> ParsedLyrics {
        let lines = (0..20)
            .map(|i| {
                let start_ms = 4500 + (i as u64) * 4000;
                LyricLine {
                    start_ms,
                    end_ms: start_ms + 3800,
                    text: format!("Lyric line {i}"),
                    words: Vec::new(),
                    is_background: false,
                    translation: None,
                }
            })
            .collect();
        ParsedLyrics {
            source: "apple_line".into(),
            is_synced: true,
            is_syllable_synced: false,
            lines,
            plain_text: None,
        }
    }

    #[test]
    fn lyrics_scroll_back_on_previous_restart_same_track() {
        let mut engine = PlaybackEngine::new();
        let track = make_track("t1", "Đánh Đổi");
        let _ = engine.play_tracks(vec![track.clone()], 0);
        let initial_seq = engine.lyrics.reset_scroll_seq;

        engine.lyrics.set_lyrics(Some(make_20_line_lyrics_with_intro()), 0);
        engine.transition_phase = TransitionPhase::Idle;

        // Advance playback to 22000ms (line 4: 4500 + 4*4000 = 20500ms <= 22000ms < 24500ms)
        engine.update_position_ms(22_000);
        assert_eq!(engine.lyrics.active_line_index, Some(4));
        engine.lyrics.scroll_offset_y = 340.0;
        engine.lyrics.user_scrolling = true;

        // Invoke engine.previous() (>3s elapsed -> restarts current track synchronously)
        let cmds = engine.previous();
        assert_eq!(engine.position_secs, 0.0);
        assert_eq!(engine.live_pos_ms, 0);
        assert_eq!(engine.lyrics.active_line_index, None);
        assert!(!engine.lyrics.user_scrolling);
        assert_eq!(engine.lyrics.scroll_offset_y, 0.0);
        assert!(engine.lyrics.reset_scroll_seq > initial_seq);
        assert_eq!(
            engine.current_track.as_ref().map(|t| t.id.as_str()),
            Some("t1"),
            "current_track.id must be preserved on restart"
        );
        assert!(cmds.contains(&DrmCommand::Seek { secs: 0.0 }));
        assert!(cmds.contains(&DrmCommand::Play));
    }

    #[test]
    fn lyrics_tick_resets_scroll_when_seeking_back_into_intro() {
        let mut engine = PlaybackEngine::new();
        let track = make_track("t1", "Intro Track");
        let _ = engine.play_tracks(vec![track], 0);
        engine.lyrics.set_lyrics(Some(make_20_line_lyrics_with_intro()), 0);
        engine.transition_phase = TransitionPhase::Idle;

        engine.update_position_ms(22_000);
        assert_eq!(engine.lyrics.active_line_index, Some(4));
        engine.lyrics.scroll_offset_y = 260.0;

        // Seek back to 1.0s (still in intro before line 0 at 4500ms; >=500ms so tests tick() path)
        let seq_before = engine.lyrics.reset_scroll_seq;
        let cmds = engine.seek(1.0);
        assert_eq!(cmds, vec![DrmCommand::Seek { secs: 1.0 }]);
        assert_eq!(engine.lyrics.active_line_index, None);
        assert_eq!(engine.lyrics.scroll_offset_y, 0.0);
        assert_eq!(engine.lyrics.reset_scroll_seq, seq_before);

        // Seek < 500ms also increments reset_scroll_seq
        let _ = engine.seek(0.2);
        assert_eq!(engine.lyrics.reset_scroll_seq, seq_before + 1);
    }

    #[test]
    fn previous_within_3s_with_history_switches_track_and_resets_scroll() {
        let mut engine = PlaybackEngine::new();
        let t1 = make_track("t1", "First");
        let t2 = make_track("t2", "Second");
        let _ = engine.play_tracks(vec![t1, t2], 0);
        let _ = engine.next();
        assert_eq!(engine.current_track.as_ref().unwrap().id, "t2");

        engine.position_secs = 1.5;
        engine.lyrics.scroll_offset_y = 120.0;
        engine.lyrics.user_scrolling = true;
        let seq_before = engine.lyrics.reset_scroll_seq;

        let cmds = engine.previous();
        assert_eq!(engine.current_track.as_ref().unwrap().id, "t1");
        assert_eq!(engine.lyrics.scroll_offset_y, 0.0);
        assert!(!engine.lyrics.user_scrolling);
        assert_eq!(engine.lyrics.reset_scroll_seq, seq_before + 1);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, DrmCommand::SetQueueAndPlay { .. })));
    }

    #[test]
    fn sequential_cosine_crossfade_enforces_sound_check_and_throttling() {
        let mut engine = PlaybackEngine::new();
        engine.crossfade_secs = 1.5;
        engine.sound_check = true;
        let _ = engine.set_volume(1.0);
        assert!((engine.effective_volume - SOUND_CHECK_CEILING).abs() < 1e-6);

        let t1 = make_track("t1", "Track 1");
        let t2 = make_track("t2", "Track 2");
        let _ = engine.play_tracks(vec![t1, t2], 0);
        // Simulate DRM confirming playback started
        let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
            item_id: Some("t1".into()),
            duration_secs: 210.0,
        });
        assert_eq!(engine.transition_phase, TransitionPhase::Idle);

        // Next track triggers sequential FadingOut -> SetQueueAndPlay -> FadingIn
        let cmds_on_next = engine.next();
        assert!(
            cmds_on_next.is_empty(),
            "crossfade must fade out before emitting SetQueueAndPlay"
        );
        assert_eq!(engine.transition_phase, TransitionPhase::FadingOut);

        let mut all_cmds = Vec::new();
        let mut saw_set_queue = false;
        let mut volume_dispatches_during_fade = 0usize;

        for step in 0..40 {
            let step_cmds = engine.tick_transition(20);
            for c in &step_cmds {
                match c {
                    DrmCommand::SetVolume { volume } => {
                        assert!(*volume <= SOUND_CHECK_CEILING + 1e-5);
                        volume_dispatches_during_fade += 1;
                    }
                    DrmCommand::SetQueueAndPlay { items, .. } => {
                        assert_eq!(items[0].id, "t2");
                        saw_set_queue = true;
                    }
                    _ => {}
                }
            }
            all_cmds.extend(step_cmds);
            if engine.transition_phase == TransitionPhase::Loading {
                let ev_cmds = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
                    item_id: Some("t2".into()),
                    duration_secs: 200.0,
                });
                all_cmds.extend(ev_cmds);
                assert_eq!(engine.transition_phase, TransitionPhase::FadingIn);
            }
            if engine.transition_phase == TransitionPhase::Idle && step > 5 {
                break;
            }
        }
        // Finish fade-in if still in progress
        for _ in 0..80 {
            if engine.transition_phase == TransitionPhase::Idle {
                break;
            }
            let step_cmds = engine.tick_transition(20);
            for c in &step_cmds {
                if let DrmCommand::SetVolume { volume } = c {
                    assert!(*volume <= SOUND_CHECK_CEILING + 1e-5);
                    volume_dispatches_during_fade += 1;
                }
            }
        }

        assert!(saw_set_queue, "SetQueueAndPlay must fire after FadingOut");
        assert_eq!(engine.transition_phase, TransitionPhase::Idle);
        assert!((engine.effective_volume - SOUND_CHECK_CEILING).abs() < 1e-4);
        // Throttled: 20ms ticks should NOT emit SetVolume on every single tick
        assert!(volume_dispatches_during_fade >= 4);
        assert!(volume_dispatches_during_fade < 80);
    }

    #[test]
    fn monotonic_req_id_increments_on_track_controls() {
        let mut engine = PlaybackEngine::new();
        let req0 = engine.active_req_id;
        let _ = engine.play_tracks(vec![make_track("1", "A"), make_track("2", "B")], 0);
        assert_eq!(engine.active_req_id, req0 + 1);
        let _ = engine.next();
        assert_eq!(engine.active_req_id, req0 + 2);
        let _ = engine.previous();
        assert_eq!(engine.active_req_id, req0 + 3);
        let _ = engine.seek(12.0);
        assert_eq!(engine.active_req_id, req0 + 4);
        let _ = engine.stop();
        assert_eq!(engine.active_req_id, req0 + 5);
    }

    #[test]
    fn stale_position_tick_ignored_after_previous_restart_and_seek() {
        let mut engine = PlaybackEngine::new();
        let track = make_track("t1", "Restart Race");
        let _ = engine.play_tracks(vec![track], 0);
        engine.lyrics.set_lyrics(Some(make_20_line_lyrics_with_intro()), 0);
        let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
            item_id: Some("t1".into()),
            duration_secs: 210.0,
        });
        assert_eq!(engine.transition_phase, TransitionPhase::Idle);

        // Advance to 22s (line 4 active)
        let _ = engine.apply_drm_event(DrmEvent::PositionTick {
            position_secs: 22.0,
            duration_secs: 210.0,
        });
        assert_eq!(engine.lyrics.active_line_index, Some(4));

        // Restart via previous() (> 3s)
        let _ = engine.previous();
        assert_eq!(engine.position_secs, 0.0);
        assert_eq!(engine.lyrics.active_line_index, None);

        // In-flight stale PositionTick at 20.0s arriving right after restart must be ignored
        let _ = engine.apply_drm_event(DrmEvent::PositionTick {
            position_secs: 20.0,
            duration_secs: 210.0,
        });
        assert_eq!(engine.position_secs, 0.0);
        assert_eq!(engine.live_pos_ms, 0);
        assert_eq!(engine.lyrics.active_line_index, None);

        // Stale PlaybackStateChanged at 20.0s must also keep position at 0.0
        let _ = engine.apply_drm_event(DrmEvent::PlaybackStateChanged {
            is_playing: true,
            position_secs: 20.0,
            duration_secs: 210.0,
        });
        assert_eq!(engine.position_secs, 0.0);
        assert_eq!(engine.lyrics.active_line_index, None);

        // Tick within <= 1.5s of target (0.4s) clears guard and updates position
        let _ = engine.apply_drm_event(DrmEvent::PositionTick {
            position_secs: 0.4,
            duration_secs: 210.0,
        });
        assert!((engine.position_secs - 0.4).abs() < 1e-6);

        // Seek to 50.0s -> stale tick at 1.0s is ignored, near-target tick at 50.5s clears guard
        let req_before = engine.active_req_id;
        let _ = engine.seek(50.0);
        assert_eq!(engine.active_req_id, req_before + 1);
        let _ = engine.apply_drm_event(DrmEvent::PositionTick {
            position_secs: 1.0,
            duration_secs: 210.0,
        });
        assert!((engine.position_secs - 50.0).abs() < 1e-6);

        let _ = engine.apply_drm_event(DrmEvent::PositionTick {
            position_secs: 50.5,
            duration_secs: 210.0,
        });
        assert!((engine.position_secs - 50.5).abs() < 1e-6);

        // Expired guard (> 1.2s) allows subsequent ticks even if far from target
        let _ = engine.seek(10.0);
        engine.pending_seek_guard = Some((10.0, Instant::now() - Duration::from_millis(1300)));
        let _ = engine.apply_drm_event(DrmEvent::PositionTick {
            position_secs: 30.0,
            duration_secs: 210.0,
        });
        assert!((engine.position_secs - 30.0).abs() < 1e-6);
    }

    #[test]
    fn stale_now_playing_changed_ignored_during_rapid_track_switches() {
        let mut engine = PlaybackEngine::new();
        let t1 = make_track("t1", "One");
        let t2 = make_track("t2", "Two");
        let t3 = make_track("t3", "Three");

        let _ = engine.play_tracks(vec![t1, t2, t3], 0);
        let _ = engine.next(); // now t2
        let _ = engine.next(); // now t3
        assert_eq!(engine.current_track.as_ref().unwrap().id, "t3");
        assert_eq!(engine.transition_phase, TransitionPhase::Loading);

        // Stale NowPlayingChanged for t1 and t2 must be ignored
        let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
            item_id: Some("t1".into()),
            duration_secs: 99.0,
        });
        assert_eq!(engine.transition_phase, TransitionPhase::Loading);
        assert!((engine.duration_secs - 210.0).abs() < 1e-6);

        let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
            item_id: Some("cat-t2".into()),
            duration_secs: 111.0,
        });
        assert_eq!(engine.transition_phase, TransitionPhase::Loading);
        assert!((engine.duration_secs - 210.0).abs() < 1e-6);

        // Matching catalog_id for t3 completes Loading and updates duration
        let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
            item_id: Some("cat-t3".into()),
            duration_secs: 245.0,
        });
        assert_eq!(engine.transition_phase, TransitionPhase::Idle);
        assert!((engine.duration_secs - 245.0).abs() < 1e-6);
    }

    #[test]
    fn restart_during_fade_out_cancels_pending_queue_and_restores_volume() {
        let mut engine = PlaybackEngine::new();
        engine.crossfade_secs = 2.0;
        engine.sound_check = true;
        let _ = engine.set_volume(1.0);
        let expected_vol = engine.target_effective_volume();

        let t1 = make_track("t1", "First");
        let t2 = make_track("t2", "Second");
        let _ = engine.play_tracks(vec![t1, t2], 0);
        let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
            item_id: Some("t1".into()),
            duration_secs: 210.0,
        });

        // Begin crossfade to t2 (enters FadingOut, holds pending_queue_items)
        let _ = engine.next();
        assert_eq!(engine.transition_phase, TransitionPhase::FadingOut);
        assert!(engine.pending_queue_items.is_some());

        // Advance fade-out partway so volume decreases
        let _ = engine.tick_transition(200);
        assert!(engine.effective_volume < expected_vol);

        // Trigger restart via previous() (> 3s elapsed) while still in FadingOut
        engine.position_secs = 15.0;
        let cmds = engine.previous();
        assert_eq!(engine.transition_phase, TransitionPhase::Idle);
        assert!(engine.pending_queue_items.is_none());
        assert!((engine.effective_volume - expected_vol).abs() < 1e-6);
        assert!(cmds.contains(&DrmCommand::SetVolume { volume: expected_vol }));
        assert!(cmds.contains(&DrmCommand::Seek { secs: 0.0 }));

        // Subsequent transition ticks must NOT emit a stale SetQueueAndPlay
        for _ in 0..20 {
            let tick_cmds = engine.tick_transition(50);
            assert!(
                tick_cmds.is_empty(),
                "no transition commands should fire after restart cancelled fade-out: {tick_cmds:?}"
            );
        }
    }
}
