use sonora_core::cache::artwork::decode_data_url_image;
use sonora_core::cache::db::CacheDb;
use sonora_core::models::{LyricLine, ParsedLyrics, QueueTrack, RepeatMode};
use sonora_core::playback::engine::{
    PlaybackEngine, TransitionPhase, MAX_LOADING_TIMEOUT_MS, SOUND_CHECK_CEILING,
};
use sonora_core::playback::ipc::{DrmCommand, DrmEvent};
use sonora_core::theme::adaptive::{
    compute_adaptive_palette, contrast_ratio, extract_palette_from_rgba, lerp_palette,
    relative_luminance, resolve_scrimmed_foreground, Rgb,
};

fn make_solid_rgba(c: Rgb, w: u32, h: u32, alpha: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        out.extend_from_slice(&[c.r, c.g, c.b, alpha]);
    }
    out
}

fn make_checkerboard_rgba(a: Rgb, b: Rgb, w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = if (x + y) % 2 == 0 { a } else { b };
            out.extend_from_slice(&[c.r, c.g, c.b, 255]);
        }
    }
    out
}

fn composite_over(fg_overlay: Rgb, alpha: u8, backdrop: Rgb) -> Rgb {
    let a = alpha as f32 / 255.0;
    let inv = 1.0 - a;
    Rgb::new(
        (backdrop.r as f32 * inv + fg_overlay.r as f32 * a)
            .round()
            .clamp(0.0, 255.0) as u8,
        (backdrop.g as f32 * inv + fg_overlay.g as f32 * a)
            .round()
            .clamp(0.0, 255.0) as u8,
        (backdrop.b as f32 * inv + fg_overlay.b as f32 * a)
            .round()
            .clamp(0.0, 255.0) as u8,
    )
}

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

fn make_long_intro_lyrics(intro_ms: u64, count: usize) -> ParsedLyrics {
    let lines = (0..count)
        .map(|i| {
            let start_ms = intro_ms + (i as u64) * 4000;
            LyricLine {
                start_ms,
                end_ms: start_ms + 3600,
                text: format!("Line {i}"),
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
fn wcag_stress_extreme_artworks_and_checkerboards_light_and_dark() {
    let user_accent = Rgb::new(250, 45, 72);
    let solids = [
        ("pure_white", Rgb::new(255, 255, 255)),
        ("bright_yellow", Rgb::new(255, 245, 0)),
        ("neon_cyan", Rgb::new(0, 255, 255)),
        ("hot_pink", Rgb::new(255, 102, 204)),
        ("mid_gray", Rgb::new(128, 128, 128)),
        ("near_black", Rgb::new(5, 5, 5)),
        ("pure_black", Rgb::new(0, 0, 0)),
    ];

    let mut samples: Vec<(String, Vec<u8>, u32, u32)> = solids
        .iter()
        .map(|(n, c)| ((*n).to_string(), make_solid_rgba(*c, 64, 64, 255), 64, 64))
        .collect();

    samples.push((
        "checker_bw".into(),
        make_checkerboard_rgba(Rgb::WHITE, Rgb::BLACK, 64, 64),
        64,
        64,
    ));
    samples.push((
        "checker_yellow_cyan".into(),
        make_checkerboard_rgba(Rgb::new(255, 245, 0), Rgb::new(0, 255, 255), 64, 64),
        64,
        64,
    ));
    samples.push((
        "checker_pink_dark".into(),
        make_checkerboard_rgba(Rgb::new(255, 102, 204), Rgb::new(5, 5, 5), 64, 64),
        64,
        64,
    ));
    samples.push((
        "fully_transparent".into(),
        make_solid_rgba(Rgb::WHITE, 32, 32, 0),
        32,
        32,
    ));

    for (name, rgba, w, h) in &samples {
        let (primary, secondary, temp) = extract_palette_from_rgba(rgba, *w, *h);
        assert!(
            (-1.0..=1.0).contains(&temp),
            "{name} temperature out of [-1, 1]: {temp}"
        );

        for is_dark in [false, true] {
            for high_contrast in [false, true] {
                let pal = compute_adaptive_palette(
                    primary,
                    secondary,
                    temp,
                    is_dark,
                    high_contrast,
                    user_accent,
                );
                let body_min = if high_contrast { 7.0 } else { 4.5 };
                let muted_min = if high_contrast { 4.5 } else { 3.0 };

                for bg in [pal.header_bg_top, pal.header_bg_bottom] {
                    let cr_p = contrast_ratio(pal.fg_primary, bg);
                    let cr_s = contrast_ratio(pal.fg_secondary, bg);
                    let cr_m = contrast_ratio(pal.fg_muted, bg);
                    let cr_a = contrast_ratio(pal.accent, bg);
                    assert!(
                        cr_p >= body_min,
                        "{name} (dark={is_dark}, hc={high_contrast}) fg_primary CR {cr_p:.2} < {body_min}"
                    );
                    assert!(
                        cr_s >= body_min,
                        "{name} (dark={is_dark}, hc={high_contrast}) fg_secondary CR {cr_s:.2} < {body_min}"
                    );
                    assert!(
                        cr_m >= muted_min,
                        "{name} (dark={is_dark}, hc={high_contrast}) fg_muted CR {cr_m:.2} < {muted_min}"
                    );
                    assert!(
                        cr_a >= 4.5,
                        "{name} (dark={is_dark}, hc={high_contrast}) accent CR {cr_a:.2} < 4.5"
                    );
                }

                if !is_dark {
                    assert!(relative_luminance(pal.header_bg_top) >= 0.65);
                    assert!(relative_luminance(pal.header_bg_bottom) >= 0.65);
                    assert_eq!(pal.fg_primary, Rgb::APPLE_DARK_INK);
                } else {
                    assert!(relative_luminance(pal.header_bg_top) <= 0.18);
                    assert!(relative_luminance(pal.header_bg_bottom) <= 0.18);
                }
            }
        }
    }

    // Color temperature direction checks
    let (_, _, warm_temp) = extract_palette_from_rgba(&make_solid_rgba(Rgb::new(255, 245, 0), 16, 16, 255), 16, 16);
    let (_, _, cool_temp) = extract_palette_from_rgba(&make_solid_rgba(Rgb::new(0, 255, 255), 16, 16, 255), 16, 16);
    let (_, _, neutral_temp) = extract_palette_from_rgba(&make_solid_rgba(Rgb::new(128, 128, 128), 16, 16, 255), 16, 16);
    assert!(warm_temp > 0.3, "bright yellow should be warm, got {warm_temp}");
    assert!(cool_temp < -0.3, "neon cyan should be cool, got {cool_temp}");
    assert!(neutral_temp.abs() < 0.05, "mid gray should be neutral, got {neutral_temp}");
}

#[test]
fn resolve_scrimmed_foreground_and_lerp_palette_endpoints() {
    let extremes = [
        Rgb::new(255, 255, 255),
        Rgb::new(255, 245, 0),
        Rgb::new(0, 255, 255),
        Rgb::new(255, 102, 204),
        Rgb::new(128, 128, 128),
        Rgb::new(5, 5, 5),
    ];

    for backdrop in extremes {
        for is_dark in [false, true] {
            for prefer_light in [false, true] {
                for min_ratio in [3.0, 4.5, 7.0] {
                    let (fg, scrim) =
                        resolve_scrimmed_foreground(backdrop, is_dark, prefer_light, min_ratio);
                    let composited =
                        composite_over(Rgb::new(scrim[0], scrim[1], scrim[2]), scrim[3], backdrop);
                    let cr = contrast_ratio(fg, composited);
                    assert!(
                        cr >= min_ratio,
                        "scrim failed {min_ratio}:1 on {backdrop:?} (dark={is_dark}, prefer_light={prefer_light}): got {cr:.2}"
                    );
                }
            }
        }
    }

    // lerp_palette endpoints & clamping + same-mode mid-transition WCAG preservation
    for is_dark in [false, true] {
        let a = compute_adaptive_palette(
            Rgb::new(255, 245, 0),
            Rgb::new(255, 102, 204),
            0.8,
            is_dark,
            false,
            Rgb::new(250, 45, 72),
        );
        let b = compute_adaptive_palette(
            Rgb::new(0, 255, 255),
            Rgb::new(5, 5, 5),
            -0.8,
            is_dark,
            false,
            Rgb::new(250, 45, 72),
        );

        assert_eq!(lerp_palette(a, b, -1.0), a);
        assert_eq!(lerp_palette(a, b, 0.0), a);
        assert_eq!(lerp_palette(a, b, 1.0), b);
        assert_eq!(lerp_palette(a, b, 2.5), b);

        for step in 1..=9 {
            let t = step as f32 / 10.0;
            let mid = lerp_palette(a, b, t);
            assert!(contrast_ratio(mid.fg_primary, mid.header_bg_top) >= 4.5);
            assert!(contrast_ratio(mid.fg_primary, mid.header_bg_bottom) >= 4.5);
        }
    }
}

#[test]
fn previous_threshold_301_vs_299_and_long_intro_scroll_back() {
    // 1. previous() at 3.01s -> restarts current track, preserves ID, resets lyrics & user_scrolling
    let mut engine = PlaybackEngine::new();
    let t1 = make_track("t1", "Track 1");
    let t2 = make_track("t2", "Track 2");
    let _ = engine.play_tracks(vec![t1.clone(), t2.clone()], 0);
    let _ = engine.next();
    assert_eq!(engine.current_track.as_ref().unwrap().id, "t2");
    assert_eq!(engine.history.len(), 1);

    engine.lyrics.set_lyrics(Some(make_long_intro_lyrics(12_000, 12)), 0);
    engine.transition_phase = TransitionPhase::Idle;
    engine.update_position_secs(20.0);
    assert_eq!(engine.lyrics.active_line_index, Some(2));
    engine.lyrics.user_scrolling = true;
    engine.lyrics.scroll_offset_y = 480.0;

    // 3.01s boundary -> restarts t2 instead of popping t1 from history
    engine.update_position_secs(3.01);
    let seq_before = engine.lyrics.reset_scroll_seq;
    let req_before = engine.active_req_id;
    let cmds = engine.previous();
    assert_eq!(engine.current_track.as_ref().unwrap().id, "t2");
    assert_eq!(engine.position_secs, 0.0);
    assert_eq!(engine.live_pos_ms, 0);
    assert_eq!(engine.lyrics.active_line_index, None);
    assert!(!engine.lyrics.user_scrolling);
    assert_eq!(engine.lyrics.scroll_offset_y, 0.0);
    assert_eq!(engine.lyrics.reset_scroll_seq, seq_before + 1);
    assert_eq!(engine.active_req_id, req_before + 1);
    assert!(cmds.contains(&DrmCommand::Seek { secs: 0.0 }));

    // Long intro ticks (0ms -> 11999ms) stay at intro None + scroll_offset_y == 0.0, then activate line 0 at 12000ms
    engine.update_position_ms(5_000);
    assert_eq!(engine.lyrics.active_line_index, None);
    assert_eq!(engine.lyrics.scroll_offset_y, 0.0);
    engine.update_position_ms(11_999);
    assert_eq!(engine.lyrics.active_line_index, None);
    engine.update_position_ms(12_000);
    assert_eq!(engine.lyrics.active_line_index, Some(0));

    // 2. previous() at 2.99s with history -> switches back to t1 and resets scroll
    engine.update_position_secs(2.99);
    engine.lyrics.user_scrolling = true;
    engine.lyrics.scroll_offset_y = 220.0;
    let seq_before_299 = engine.lyrics.reset_scroll_seq;
    let req_before_299 = engine.active_req_id;
    let cmds_299 = engine.previous();
    assert_eq!(engine.current_track.as_ref().unwrap().id, "t1");
    assert!(engine.history.is_empty());
    assert_eq!(engine.queue.first().map(|t| t.id.as_str()), Some("t2"));
    assert_eq!(engine.lyrics.active_line_index, None);
    assert!(!engine.lyrics.user_scrolling);
    assert_eq!(engine.lyrics.scroll_offset_y, 0.0);
    assert_eq!(engine.lyrics.reset_scroll_seq, seq_before_299 + 1);
    assert_eq!(engine.active_req_id, req_before_299 + 1);
    assert!(cmds_299
        .iter()
        .any(|c| matches!(c, DrmCommand::SetQueueAndPlay { .. })));
}

#[test]
fn lyrics_offset_ms_boundaries_and_rapid_transition_races() {
    let mut engine = PlaybackEngine::new();
    let tracks: Vec<QueueTrack> = (0..5)
        .map(|i| make_track(&format!("t{i}"), &format!("Track {i}")))
        .collect();
    let _ = engine.play_tracks(tracks, 0);
    engine.lyrics.set_lyrics(Some(make_long_intro_lyrics(12_000, 10)), 0);
    engine.transition_phase = TransitionPhase::Idle;

    // Negative/positive offset_ms boundaries (-5000..=5000)
    engine.lyrics.set_offset_ms(-99_999);
    assert_eq!(engine.lyrics.offset_ms, -5000);
    engine.lyrics.set_offset_ms(99_999);
    assert_eq!(engine.lyrics.offset_ms, 5000);

    // At pos_ms = 7000 + offset_ms = +5000 -> effective 12000 -> line 0 active
    engine.update_position_ms(7_000);
    assert_eq!(engine.lyrics.active_line_index, Some(0));

    // At pos_ms = 0 with offset_ms = -5000 -> clamps to effective 0 (no underflow)
    engine.lyrics.set_offset_ms(-5000);
    engine.lyrics.scroll_offset_y = 140.0;
    engine.lyrics.user_scrolling = false;
    engine.update_position_ms(0);
    assert_eq!(engine.lyrics.active_line_index, None);
    assert_eq!(engine.lyrics.scroll_offset_y, 0.0);

    // Adjust step clamping
    engine.lyrics.set_offset_ms(4950);
    engine.lyrics.adjust_offset_ms(100);
    assert_eq!(engine.lyrics.offset_ms, 5000);
    engine.lyrics.set_offset_ms(-4950);
    engine.lyrics.adjust_offset_ms(-100);
    assert_eq!(engine.lyrics.offset_ms, -5000);

    // Rapid next / previous / seek / tick stress with crossfade enabled
    engine.crossfade_secs = 2.0;
    engine.sound_check = true;
    let _ = engine.set_volume(1.0);
    let mut prev_req = engine.active_req_id;
    for step in 0..30 {
        if step % 3 == 0 {
            let _ = engine.next();
        } else if step % 3 == 1 {
            let _ = engine.seek(1.2);
        } else {
            let _ = engine.previous();
        }
        assert!(engine.active_req_id >= prev_req);
        prev_req = engine.active_req_id;

        for cmd in engine.tick_transition(45) {
            if let DrmCommand::SetVolume { volume } = cmd {
                assert!(volume <= SOUND_CHECK_CEILING + 1e-5);
                assert!(volume >= 0.0);
            }
        }
    }

    // Loading timeout fallback recovers to Idle/FadingIn
    engine.crossfade_secs = 0.0;
    engine.repeat = RepeatMode::Off;
    let _ = engine.next();
    assert_eq!(engine.transition_phase, TransitionPhase::Loading);
    let _ = engine.tick_transition(MAX_LOADING_TIMEOUT_MS);
    assert_eq!(engine.transition_phase, TransitionPhase::Idle);

    // Error event resets transition safely
    let _ = engine.next();
    let _ = engine.apply_drm_event(DrmEvent::Error {
        code: "TEST".into(),
        message: "err".into(),
    });
    assert_eq!(engine.transition_phase, TransitionPhase::Idle);
    assert!(!engine.is_playing);
}

#[test]
fn real_sonora_db_copy_deserializes_cleanly_if_present() {
    let Some(local_app) = dirs::data_local_dir() else {
        return;
    };
    let live_db = local_app.join("Sonora").join("sonora.db");
    if !live_db.exists() {
        return;
    }

    // Copy to temp directory so we NEVER mutate or lock the live user DB.
    let temp_dir = std::env::temp_dir().join(format!("sonora_db_probe_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");
    let copy_db = temp_dir.join("sonora_copy.db");
    std::fs::copy(&live_db, &copy_db).expect("copy sonora.db");
    for suffix in ["-wal", "-shm"] {
        let src_aux = local_app.join("Sonora").join(format!("sonora.db{suffix}"));
        if src_aux.exists() {
            let _ = std::fs::copy(&src_aux, temp_dir.join(format!("sonora_copy.db{suffix}")));
        }
    }

    let db = CacheDb::open_path(&copy_db).expect("open copied sonora.db");
    let settings = db.get_settings().expect("deserialize AppSettings");
    assert!(settings.text_size_px >= 10);
    assert_eq!(settings.eq_gains.len(), 10);

    let tracks = db.get_all_library_tracks().expect("load library_tracks");
    let albums = db.load_library_resources("albums").expect("load albums");
    let artists = db.load_library_resources("artists").expect("load artists");
    let playlists = db.get_merged_library_playlists().expect("load merged playlists");

    assert!(!tracks.is_empty(), "expected cached library_tracks in live DB");

    // Verify any custom data:image/* artwork URLs on playlists decode cleanly <= 512x512
    let mut decoded_data_urls = 0usize;
    for pl in &playlists {
        if let Some(url) = pl
            .attributes
            .get("artwork")
            .and_then(|a| a.get("url"))
            .and_then(|u| u.as_str())
        {
            if url.starts_with("data:image/") {
                let img = decode_data_url_image(url, 512).expect("decode custom playlist artwork");
                assert!(img.width <= 512 && img.height <= 512);
                decoded_data_urls += 1;
            }
        }
    }

    eprintln!(
        "PROBED_REAL_DB: tracks={}, albums={}, artists={}, playlists={}, decoded_data_urls={}, theme={}, eq_len={}",
        tracks.len(),
        albums.len(),
        artists.len(),
        playlists.len(),
        decoded_data_urls,
        settings.theme,
        settings.eq_gains.len()
    );

    drop(db);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn stale_position_tick_after_previous_restart_is_rejected_and_seek_increments_req_id() {
    let mut engine = PlaybackEngine::new();
    let t1 = make_track("t1", "Track 1");
    let _ = engine.play_tracks(vec![t1], 0);
    engine.transition_phase = TransitionPhase::Idle;
    engine.lyrics.set_lyrics(Some(make_long_intro_lyrics(12_000, 6)), 0);

    // Advance to 20s (line 2 at 20000ms -> active_line_index == Some(2))
    engine.update_position_secs(20.0);
    assert_eq!(engine.lyrics.active_line_index, Some(2));

    let req_before_prev = engine.active_req_id;
    let _ = engine.previous();
    assert_eq!(engine.active_req_id, req_before_prev + 1);
    assert_eq!(engine.position_secs, 0.0);
    assert_eq!(engine.live_pos_ms, 0);
    assert_eq!(engine.lyrics.active_line_index, None);

    // Stale in-flight PositionTick and PlaybackStateChanged from 20.0s must be ignored
    let _ = engine.apply_drm_event(DrmEvent::PositionTick {
        position_secs: 20.0,
        duration_secs: 210.0,
    });
    assert_eq!(engine.position_secs, 0.0);
    assert_eq!(engine.live_pos_ms, 0);
    assert_eq!(engine.lyrics.active_line_index, None);

    let _ = engine.apply_drm_event(DrmEvent::PlaybackStateChanged {
        is_playing: true,
        position_secs: 20.2,
        duration_secs: 210.0,
    });
    assert_eq!(engine.position_secs, 0.0);
    assert_eq!(engine.lyrics.active_line_index, None);

    // Once WebView2 confirms near-zero position, guard clears and normal ticks advance again
    let _ = engine.apply_drm_event(DrmEvent::PositionTick {
        position_secs: 0.15,
        duration_secs: 210.0,
    });
    assert!((engine.position_secs - 0.15).abs() < 1e-6);

    let _ = engine.apply_drm_event(DrmEvent::PositionTick {
        position_secs: 16.5,
        duration_secs: 210.0,
    });
    assert!((engine.position_secs - 16.5).abs() < 1e-6);
    assert_eq!(engine.lyrics.active_line_index, Some(1));

    // Verify seek() increments active_req_id and guards against stale pre-seek ticks
    let req_before_seek = engine.active_req_id;
    let cmds = engine.seek(4.0);
    assert_eq!(engine.active_req_id, req_before_seek + 1);
    assert_eq!(cmds, vec![DrmCommand::Seek { secs: 4.0 }]);
    let _ = engine.apply_drm_event(DrmEvent::PositionTick {
        position_secs: 16.6,
        duration_secs: 210.0,
    });
    assert!((engine.position_secs - 4.0).abs() < 1e-6);
    assert_eq!(engine.lyrics.active_line_index, None);
}

#[test]
fn stale_now_playing_changed_during_rapid_skips_is_rejected() {
    let mut engine = PlaybackEngine::new();
    let mut t1 = make_track("t1", "Track 1");
    t1.duration_ms = 200_000;
    let mut t2 = make_track("t2", "Track 2");
    t2.duration_ms = 95_000;
    let mut t3 = make_track("t3", "Track 3");
    t3.duration_ms = 240_000;

    let _ = engine.play_tracks(vec![t1, t2, t3], 0);
    let _ = engine.next(); // t2 Loading
    let _ = engine.next(); // t3 Loading
    assert_eq!(engine.current_track.as_ref().unwrap().id, "t3");
    assert_eq!(engine.transition_phase, TransitionPhase::Loading);
    assert_eq!(engine.duration_secs, 240.0);

    // Stale NowPlayingChanged for t2 must be rejected
    let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
        item_id: Some("t2".into()),
        duration_secs: 95.0,
    });
    assert_eq!(engine.transition_phase, TransitionPhase::Loading);
    assert_eq!(engine.duration_secs, 240.0);

    // Matching NowPlayingChanged for t3 (via catalog_id or id) transitions to Idle & updates duration
    let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
        item_id: Some("cat-t3".into()),
        duration_secs: 242.5,
    });
    assert_eq!(engine.transition_phase, TransitionPhase::Idle);
    assert_eq!(engine.duration_secs, 242.5);
}

#[test]
fn previous_restart_during_crossfade_fading_out_cancels_pending_transition() {
    let mut engine = PlaybackEngine::new();
    engine.crossfade_secs = 2.0;
    engine.sound_check = true;
    let _ = engine.set_volume(1.0);
    let expected_vol = engine.target_effective_volume();

    let t1 = make_track("t1", "Track 1");
    let t2 = make_track("t2", "Track 2");
    let _ = engine.play_tracks(vec![t1, t2], 0);
    let _ = engine.apply_drm_event(DrmEvent::NowPlayingChanged {
        item_id: Some("t1".into()),
        duration_secs: 210.0,
    });
    assert_eq!(engine.transition_phase, TransitionPhase::Idle);

    // Start crossfade to t2 (enters FadingOut with pending_queue_items)
    let _ = engine.next();
    assert_eq!(engine.transition_phase, TransitionPhase::FadingOut);
    let _ = engine.tick_transition(200);
    assert!(engine.effective_volume < expected_vol);

    // User seeks >3s and hits previous() -> restarts t2 synchronously and cancels pending crossfade
    let _ = engine.seek(10.0);
    let cmds = engine.previous();
    assert_eq!(engine.current_track.as_ref().unwrap().id, "t2");
    assert_eq!(engine.transition_phase, TransitionPhase::Idle);
    assert_eq!(engine.position_secs, 0.0);
    assert_eq!(engine.live_pos_ms, 0);
    assert!((engine.effective_volume - expected_vol).abs() < 1e-6);
    assert!(cmds.contains(&DrmCommand::SetVolume { volume: expected_vol }));
    assert!(cmds.contains(&DrmCommand::Seek { secs: 0.0 }));
    assert!(cmds.contains(&DrmCommand::Play));

    // Subsequent transition ticks must NOT emit a stale SetQueueAndPlay
    let follow_up = engine.tick_transition(1_000);
    assert!(follow_up.is_empty(), "expected no stale transition commands, got {follow_up:?}");
    assert_eq!(engine.transition_phase, TransitionPhase::Idle);
}
