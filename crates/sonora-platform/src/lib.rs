pub mod discord;
pub mod hotkeys;
pub mod identity;
pub mod memory;
pub mod smtc;
pub mod tray;
pub mod vibrancy;
pub mod video_decoder;

pub use discord::{DiscordPresenceUpdate, DiscordRpcClient};
pub use hotkeys::HotkeyController;
pub use identity::{init_app_identity, APP_USER_MODEL_ID};
pub use memory::{sample_memory_snapshot, MemorySnapshot};
pub use smtc::{SmtcAction, SmtcController, SmtcUpdate};
pub use tray::{TrayAction, TrayController};
pub use vibrancy::{apply_window_vibrancy, VibrancyMode};
pub use video_decoder::{
    clamp_dimensions, resolve_ffmpeg_bin, sample_video_palette, DoubleBufferedFrameSlot,
    VideoDecoderConfig, VideoDecoderHandle, VideoPaletteSample, VideoTargetAspect,
    MAX_VIDEO_FPS, MAX_VIDEO_FRAME_BYTES, PALETTE_SAMPLE_INTERVAL,
};
