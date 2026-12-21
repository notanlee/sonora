use sonora_core::theme::adaptive::{
    extract_palette_from_rgba, resolve_scrimmed_foreground, Rgb,
};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::warn;

/// Hard upper bound (1 MiB) for the decoded RGBA frame buffer slot.
pub const MAX_VIDEO_FRAME_BYTES: usize = 1024 * 1024;
/// Maximum decode frame rate (`<= 24 fps`).
pub const MAX_VIDEO_FPS: u32 = 24;
/// Interval (`~2 Hz`) between adaptive palette / WCAG scrim samples on moving video.
pub const PALETTE_SAMPLE_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoTargetAspect {
    /// Scaled `<= 512x512` (`512 * 512 * 4 == 1_048_576 == 1 MiB`).
    Square1x1,
    /// Scaled `<= 640x360` (`640 * 360 * 4 == 921_600 <= 1 MiB`).
    Wide16x9,
}

impl VideoTargetAspect {
    /// Returns `(width, height)` clamped so `width * height * 4 <= MAX_VIDEO_FRAME_BYTES`.
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Square1x1 => (512, 512),
            Self::Wide16x9 => (640, 360),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoPaletteSample {
    pub primary: Rgb,
    pub secondary: Rgb,
    pub temperature: f32,
    pub foreground: Rgb,
    pub scrim_rgba: [u8; 4],
}

#[derive(Debug, Clone, Copy)]
struct ThemeSampleConfig {
    is_dark_mode: bool,
    prefer_light_text: bool,
}

/// Single reusable double-buffered RGBA frame slot (`<= 1 MiB` per buffer).
pub struct DoubleBufferedFrameSlot {
    buffers: [Mutex<Vec<u8>>; 2],
    front_index: AtomicU8,
    frame_seq: AtomicU64,
    width: AtomicU32,
    height: AtomicU32,
    palette: Mutex<Option<VideoPaletteSample>>,
    theme_cfg: Mutex<ThemeSampleConfig>,
}

impl DoubleBufferedFrameSlot {
    pub fn new(width: u32, height: u32, is_dark_mode: bool, prefer_light_text: bool) -> Self {
        let (w, h) = clamp_dimensions(width, height);
        let byte_len = (w as usize) * (h as usize) * 4;
        Self {
            buffers: [
                Mutex::new(Vec::with_capacity(byte_len)),
                Mutex::new(Vec::with_capacity(byte_len)),
            ],
            front_index: AtomicU8::new(0),
            frame_seq: AtomicU64::new(0),
            width: AtomicU32::new(w),
            height: AtomicU32::new(h),
            palette: Mutex::new(None),
            theme_cfg: Mutex::new(ThemeSampleConfig {
                is_dark_mode,
                prefer_light_text,
            }),
        }
    }

    pub fn set_theme_context(&self, is_dark_mode: bool, prefer_light_text: bool) {
        if let Ok(mut cfg) = self.theme_cfg.lock() {
            cfg.is_dark_mode = is_dark_mode;
            cfg.prefer_light_text = prefer_light_text;
        }
    }

    pub fn frame_seq(&self) -> u64 {
        self.frame_seq.load(Ordering::Acquire)
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (
            self.width.load(Ordering::Acquire),
            self.height.load(Ordering::Acquire),
        )
    }

    pub fn latest_palette(&self) -> Option<VideoPaletteSample> {
        self.palette.lock().ok().and_then(|g| *g)
    }

    /// Publishes a completed RGBA frame into the inactive back buffer, swaps `front_index`,
    /// increments `frame_seq`, and optionally refreshes the WCAG palette sample.
    pub fn publish_frame(&self, rgba: &[u8], width: u32, height: u32, sample_palette: bool) -> bool {
        let expected_len = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if expected_len == 0 || expected_len > MAX_VIDEO_FRAME_BYTES || rgba.len() != expected_len {
            return false;
        }

        let front = self.front_index.load(Ordering::Acquire) as usize;
        let back = 1 - front;
        if let Ok(mut back_buf) = self.buffers[back].lock() {
            back_buf.clear();
            back_buf.extend_from_slice(rgba);
        } else {
            return false;
        }

        self.width.store(width, Ordering::Release);
        self.height.store(height, Ordering::Release);
        self.front_index.store(back as u8, Ordering::Release);
        self.frame_seq.fetch_add(1, Ordering::AcqRel);

        if sample_palette {
            let cfg = self
                .theme_cfg
                .lock()
                .map(|g| *g)
                .unwrap_or(ThemeSampleConfig {
                    is_dark_mode: true,
                    prefer_light_text: true,
                });
            let sample = sample_video_palette(rgba, width, height, cfg.is_dark_mode, cfg.prefer_light_text);
            if let Ok(mut p) = self.palette.lock() {
                *p = Some(sample);
            }
        }

        true
    }

    /// Copies the active front frame into `dst` (reusing `dst`'s allocation) and returns `(seq, width, height)`.
    pub fn copy_front_into(&self, dst: &mut Vec<u8>) -> Option<(u64, u32, u32)> {
        let seq = self.frame_seq.load(Ordering::Acquire);
        if seq == 0 {
            return None;
        }
        let front = self.front_index.load(Ordering::Acquire) as usize;
        let buf = self.buffers[front].lock().ok()?;
        if buf.is_empty() {
            return None;
        }
        dst.clear();
        dst.extend_from_slice(&buf);
        let w = self.width.load(Ordering::Acquire);
        let h = self.height.load(Ordering::Acquire);
        Some((seq, w, h))
    }

    /// Clears and releases backing memory of both frame buffers.
    pub fn clear(&self) {
        for buf_mutex in &self.buffers {
            if let Ok(mut buf) = buf_mutex.lock() {
                buf.clear();
                buf.shrink_to_fit();
            }
        }
        if let Ok(mut p) = self.palette.lock() {
            *p = None;
        }
    }
}

/// Clamps `(width, height)` proportionally so `width * height * 4 <= MAX_VIDEO_FRAME_BYTES` (and even dims).
pub fn clamp_dimensions(width: u32, height: u32) -> (u32, u32) {
    let w = width.max(2);
    let h = height.max(2);
    let bytes = (w as u64) * (h as u64) * 4;
    if bytes <= MAX_VIDEO_FRAME_BYTES as u64 {
        return (w - (w % 2), h - (h % 2));
    }
    let scale = ((MAX_VIDEO_FRAME_BYTES as f64) / (bytes as f64)).sqrt();
    let mut cw = ((w as f64 * scale).floor() as u32).max(2);
    let mut ch = ((h as f64 * scale).floor() as u32).max(2);
    cw -= cw % 2;
    ch -= ch % 2;
    while (cw as usize) * (ch as usize) * 4 > MAX_VIDEO_FRAME_BYTES && cw > 2 && ch > 2 {
        cw -= 2;
        ch -= 2;
    }
    (cw, ch)
}

/// Samples the full frame for adaptive palette colors and the lower-third text region
/// for a WCAG-legible (`>= 4.5:1`) foreground + scrim.
pub fn sample_video_palette(
    rgba: &[u8],
    width: u32,
    height: u32,
    is_dark_mode: bool,
    prefer_light_text: bool,
) -> VideoPaletteSample {
    let (primary, secondary, temperature) = extract_palette_from_rgba(rgba, width, height);
    let backdrop_sample = sample_lower_third_average(rgba, width, height).unwrap_or(primary);
    let (foreground, scrim_rgba) =
        resolve_scrimmed_foreground(backdrop_sample, is_dark_mode, prefer_light_text, 4.5);

    VideoPaletteSample {
        primary,
        secondary,
        temperature,
        foreground,
        scrim_rgba,
    }
}

fn sample_lower_third_average(rgba: &[u8], width: u32, height: u32) -> Option<Rgb> {
    let total_pixels = (width as usize).checked_mul(height as usize)?;
    if total_pixels == 0 || rgba.len() < total_pixels * 4 {
        return None;
    }
    let start_y = (height * 2) / 3;
    let step_x = (width / 32).max(1);
    let step_y = ((height - start_y) / 16).max(1);

    let mut r_sum = 0u64;
    let mut g_sum = 0u64;
    let mut b_sum = 0u64;
    let mut count = 0u64;

    let mut y = start_y;
    while y < height {
        let mut x = 0;
        while x < width {
            let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
            let a = rgba[idx + 3];
            if a >= 64 {
                r_sum += rgba[idx] as u64;
                g_sum += rgba[idx + 1] as u64;
                b_sum += rgba[idx + 2] as u64;
                count += 1;
            }
            x += step_x;
        }
        y += step_y;
    }

    if count == 0 {
        return None;
    }
    Some(Rgb::new(
        (r_sum / count) as u8,
        (g_sum / count) as u8,
        (b_sum / count) as u8,
    ))
}

#[derive(Debug, Clone)]
pub struct VideoDecoderConfig {
    pub aspect: VideoTargetAspect,
    pub max_fps: u32,
    pub is_dark_mode: bool,
    pub prefer_light_text: bool,
    pub ffmpeg_bin: Option<PathBuf>,
}

impl Default for VideoDecoderConfig {
    fn default() -> Self {
        Self {
            aspect: VideoTargetAspect::Wide16x9,
            max_fps: MAX_VIDEO_FPS,
            is_dark_mode: true,
            prefer_light_text: true,
            ffmpeg_bin: None,
        }
    }
}

/// Bounded child-process (`ffmpeg`) motion video decoder writing into a single reusable
/// double-buffered `<= 1 MiB` RGBA frame slot. Kills its child process immediately on `stop()` or `Drop`.
pub struct VideoDecoderHandle {
    slot: Arc<DoubleBufferedFrameSlot>,
    cancel: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Option<JoinHandle<()>>,
}

impl VideoDecoderHandle {
    pub fn start(url: &str, config: VideoDecoderConfig) -> Result<Self, String> {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return Err("Video URL is empty".to_string());
        }

        let ffmpeg_path = resolve_ffmpeg_bin(config.ffmpeg_bin.as_deref())
            .ok_or_else(|| "ffmpeg executable not found on PATH or standard locations".to_string())?;

        let (raw_w, raw_h) = config.aspect.dimensions();
        let (width, height) = clamp_dimensions(raw_w, raw_h);
        let fps = config.max_fps.clamp(1, MAX_VIDEO_FPS);
        let frame_bytes = (width as usize) * (height as usize) * 4;
        debug_assert!(frame_bytes <= MAX_VIDEO_FRAME_BYTES);

        let vf = format!(
            "fps={fps},scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black"
        );

        let mut cmd = Command::new(&ffmpeg_path);
        cmd.args([
            "-nostdin",
            "-loglevel",
            "error",
            "-re",
            "-stream_loop",
            "-1",
            "-i",
            trimmed,
            "-an",
            "-sn",
            "-dn",
            "-vf",
            &vf,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut spawned = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn ffmpeg ({}): {e}", ffmpeg_path.display()))?;

        let stdout = spawned
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg spawned without piped stdout".to_string())?;

        let slot = Arc::new(DoubleBufferedFrameSlot::new(
            width,
            height,
            config.is_dark_mode,
            config.prefer_light_text,
        ));
        let cancel = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(Some(spawned)));

        let slot_w = Arc::clone(&slot);
        let cancel_w = Arc::clone(&cancel);
        let child_w = Arc::clone(&child);

        let worker = std::thread::Builder::new()
            .name("sonora-video-decoder".into())
            .spawn(move || {
                run_pipe_reader(stdout, slot_w, cancel_w, child_w, width, height, frame_bytes);
            })
            .map_err(|e| {
                if let Ok(mut guard) = child.lock() {
                    if let Some(mut c) = guard.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
                format!("Failed to spawn video decoder thread: {e}")
            })?;

        Ok(Self {
            slot,
            cancel,
            child,
            worker: Some(worker),
        })
    }

    pub fn slot(&self) -> &Arc<DoubleBufferedFrameSlot> {
        &self.slot
    }

    pub fn frame_seq(&self) -> u64 {
        self.slot.frame_seq()
    }

    pub fn copy_latest_frame(&self, dst: &mut Vec<u8>) -> Option<(u64, u32, u32)> {
        self.slot.copy_front_into(dst)
    }

    pub fn latest_palette(&self) -> Option<VideoPaletteSample> {
        self.slot.latest_palette()
    }

    pub fn set_theme_context(&self, is_dark_mode: bool, prefer_light_text: bool) {
        self.slot.set_theme_context(is_dark_mode, prefer_light_text);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.slot.clear();
    }
}

impl Drop for VideoDecoderHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_pipe_reader<R: Read>(
    mut reader: R,
    slot: Arc<DoubleBufferedFrameSlot>,
    cancel: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    width: u32,
    height: u32,
    frame_bytes: usize,
) {
    let mut staging = vec![0u8; frame_bytes];
    let mut last_palette_at: Option<Instant> = None;

    while !cancel.load(Ordering::Acquire) {
        let mut filled = 0usize;
        while filled < frame_bytes {
            if cancel.load(Ordering::Acquire) {
                return;
            }
            match reader.read(&mut staging[filled..]) {
                Ok(0) => {
                    // EOF: stream ended or child terminated.
                    cleanup_child(&child);
                    return;
                }
                Ok(n) => {
                    filled += n;
                }
                Err(err) => {
                    if !cancel.load(Ordering::Acquire) {
                        warn!("Video decoder pipe read ended: {err}");
                    }
                    cleanup_child(&child);
                    return;
                }
            }
        }

        if cancel.load(Ordering::Acquire) {
            cleanup_child(&child);
            return;
        }

        let now = Instant::now();
        let should_sample = last_palette_at
            .map(|prev| now.duration_since(prev) >= PALETTE_SAMPLE_INTERVAL)
            .unwrap_or(true);
        if should_sample {
            last_palette_at = Some(now);
        }

        slot.publish_frame(&staging, width, height, should_sample);
    }

    cleanup_child(&child);
}

fn cleanup_child(child: &Arc<Mutex<Option<Child>>>) {
    if let Ok(mut guard) = child.lock() {
        if let Some(mut c) = guard.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

pub fn resolve_ffmpeg_bin(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let choco = Path::new(r"C:\ProgramData\chocolatey\bin\ffmpeg.exe");
        if choco.exists() {
            return Some(choco.to_path_buf());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonora_core::theme::adaptive::contrast_ratio;

    #[test]
    fn target_aspect_dimensions_fit_within_1mb_rgba_slot() {
        let (sw, sh) = VideoTargetAspect::Square1x1.dimensions();
        assert!(sw <= 512 && sh <= 512);
        assert!((sw as usize) * (sh as usize) * 4 <= MAX_VIDEO_FRAME_BYTES);

        let (ww, wh) = VideoTargetAspect::Wide16x9.dimensions();
        assert!(ww <= 640 && wh <= 360);
        assert!((ww as usize) * (wh as usize) * 4 <= MAX_VIDEO_FRAME_BYTES);

        let (cw, ch) = clamp_dimensions(1920, 1080);
        assert!((cw as usize) * (ch as usize) * 4 <= MAX_VIDEO_FRAME_BYTES);
    }

    #[test]
    fn double_buffered_slot_enforces_bounds_and_samples_wcag_palette() {
        let slot = DoubleBufferedFrameSlot::new(64, 64, false, false);
        assert_eq!(slot.frame_seq(), 0);

        // Oversized frame (> 1 MiB) must be rejected cleanly
        let oversized = vec![255u8; MAX_VIDEO_FRAME_BYTES + 4];
        assert!(!slot.publish_frame(&oversized, 512, 513, true));
        assert_eq!(slot.frame_seq(), 0);

        // Valid bright-yellow frame in Light Mode must produce >= 4.5:1 foreground+scrim
        let mut frame = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..(64 * 64) {
            frame.extend_from_slice(&[255, 245, 0, 255]);
        }
        assert!(slot.publish_frame(&frame, 64, 64, true));
        assert_eq!(slot.frame_seq(), 1);

        let mut out = Vec::new();
        let (seq, w, h) = slot.copy_front_into(&mut out).expect("frame present");
        assert_eq!((seq, w, h), (1, 64, 64));
        assert_eq!(out.len(), 64 * 64 * 4);

        let pal = slot.latest_palette().expect("palette sampled");
        let a = pal.scrim_rgba[3] as f32 / 255.0;
        let composited = Rgb::new(
            (255.0 * (1.0 - a) + pal.scrim_rgba[0] as f32 * a).round() as u8,
            (245.0 * (1.0 - a) + pal.scrim_rgba[1] as f32 * a).round() as u8,
            (0.0 * (1.0 - a) + pal.scrim_rgba[2] as f32 * a).round() as u8,
        );
        assert!(
            contrast_ratio(pal.foreground, composited) >= 4.5,
            "video foreground scrim contrast < 4.5"
        );

        slot.clear();
        assert!(slot.copy_front_into(&mut out).is_none());
    }

    #[test]
    fn video_decoder_rejects_empty_url_and_cancels_cleanly_with_ffmpeg_if_present() {
        let err = VideoDecoderHandle::start("   ", VideoDecoderConfig::default());
        assert!(err.is_err());

        if let Some(ffmpeg) = resolve_ffmpeg_bin(None) {
            let temp_mp4 = std::env::temp_dir().join(format!(
                "sonora_video_test_{}.mp4",
                std::process::id()
            ));
            let gen_status = Command::new(&ffmpeg)
                .args([
                    "-y",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=0x1E90FF:s=320x180:d=1.5",
                    "-pix_fmt",
                    "yuv420p",
                ])
                .arg(&temp_mp4)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();

            if let Ok(st) = gen_status {
                if st.success() && temp_mp4.exists() {
                    let url = temp_mp4.to_string_lossy().into_owned();
                    let mut handle = VideoDecoderHandle::start(
                        &url,
                        VideoDecoderConfig {
                            aspect: VideoTargetAspect::Wide16x9,
                            max_fps: 24,
                            is_dark_mode: false,
                            prefer_light_text: false,
                            ffmpeg_bin: Some(ffmpeg),
                        },
                    )
                    .expect("VideoDecoderHandle should start on generated mp4");

                    let deadline = Instant::now() + Duration::from_secs(5);
                    while Instant::now() < deadline && handle.frame_seq() == 0 {
                        std::thread::sleep(Duration::from_millis(25));
                    }

                    let mut frame_buf = Vec::new();
                    let (seq, w, h) = handle
                        .copy_latest_frame(&mut frame_buf)
                        .expect("at least one RGBA frame decoded");
                    assert!(seq >= 1);
                    assert_eq!((w, h), (640, 360));
                    assert!(frame_buf.len() <= MAX_VIDEO_FRAME_BYTES);
                    assert_eq!(frame_buf.len(), (w as usize) * (h as usize) * 4);
                    assert!(handle.latest_palette().is_some());

                    handle.stop();
                    assert!(handle.is_cancelled());
                    assert!(handle.copy_latest_frame(&mut frame_buf).is_none());
                }
            }
            let _ = std::fs::remove_file(&temp_mp4);
        }
    }
}
