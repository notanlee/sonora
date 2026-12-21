pub mod bridge;
pub mod error;
pub mod login;
pub mod proxy;
pub mod worker;
pub mod worker_html;

pub use bridge::{decode_command, decode_event, encode_command, encode_event, MockBridgeState, MockDrmBridge};
pub use error::{DrmError, DrmResult};
pub use login::{open_login_window, open_login_window_with_storefront};
pub use proxy::{
    build_proxy_router, start_local_proxy, start_local_proxy_with_port,
    start_local_proxy_with_upstreams, ProxyServerHandle, UpstreamTargets,
};
pub use sonora_core::playback::ipc::{AudioOutputDevice, DrmCommand, DrmEvent, DrmQueueItem};
pub use worker::{
    build_browser_args, default_drm_user_data_dir, DrmWorkerConfig, DrmWorkerHandle,
};
