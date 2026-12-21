#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod runner;

use anyhow::Result;
use sonora_core::api::client::AppleMusicClient;
use sonora_core::auth::jwt_extractor::TokenManager;
use sonora_core::cache::db::CacheDb;
use sonora_drm::{DrmWorkerConfig, DrmWorkerHandle};
use sonora_platform::{
    init_app_identity, sample_memory_snapshot, DiscordRpcClient, HotkeyController, SmtcController,
    TrayController,
};
use sonora_ui::{AppController, AppControllerDeps, ProbeMemoryConfig, SonoraApp};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tracing::{info, warn};

const MEMORY_BUDGET_BYTES: u64 = 83_886_080; // 80 MiB strict cap

struct CliArgs {
    probe_memory: bool,
    showcase_scene: Option<String>,
}

fn parse_cli_args() -> CliArgs {
    let mut args = std::env::args().skip(1);
    let mut probe_memory = false;
    let mut showcase_scene = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--probe-memory" => probe_memory = true,
            "--showcase-scene" => {
                if let Some(val) = args.next() {
                    showcase_scene = Some(val);
                }
            }
            other if other.starts_with("--showcase-scene=") => {
                showcase_scene = Some(other.trim_start_matches("--showcase-scene=").to_string());
            }
            _ => {}
        }
    }

    CliArgs {
        probe_memory,
        showcase_scene,
    }
}

fn main() -> Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let cli = parse_cli_args();

    if let Err(err) = init_app_identity() {
        warn!("Failed to initialize AppUserModelID: {err}");
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let tokio_handle = rt.handle().clone();

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let tokens = TokenManager::new(http.clone());
    let api = AppleMusicClient::new(http.clone(), tokens.clone());
    let db = Arc::new(CacheDb::open_default()?);
    let settings = db.get_settings().unwrap_or_default();

    let drm = rt.block_on(async {
        match DrmWorkerHandle::spawn(DrmWorkerConfig::default()).await {
            Ok(handle) => Some(handle),
            Err(err) => {
                warn!("Headless DRM worker unavailable at startup: {err}");
                None
            }
        }
    });

    let smtc = SmtcController::noop();
    let smtc_rx = None;
    let discord = DiscordRpcClient::spawn();

    let probe_cfg = if cli.probe_memory {
        Some(ProbeMemoryConfig {
            active_frames_target: 12,
        })
    } else {
        None
    };
    let showcase_scene = cli.showcase_scene.clone();
    let is_probe = cli.probe_memory;

    let probe_res = runner::run_native_software_app(Box::new(move |ctx, hwnd| {
        let tray = if is_probe {
            None
        } else {
            let icon_ico = PathBuf::from("src-tauri/icons/icon.ico");
            let icon_ref = if icon_ico.exists() {
                Some(icon_ico.as_path())
            } else {
                None
            };
            match TrayController::new(icon_ref) {
                Ok(t) => Some(t),
                Err(err) => {
                    warn!("Tray icon unavailable: {err}");
                    None
                }
            }
        };

        let hotkeys = if is_probe {
            None
        } else {
            match HotkeyController::new() {
                Ok(mut hk) => {
                    let warnings = hk.register(&settings.hotkeys);
                    for w in warnings {
                        warn!("{w}");
                    }
                    Some(hk)
                }
                Err(err) => {
                    warn!("Global hotkeys unavailable: {err}");
                    None
                }
            }
        };

        let ctrl = AppController::new(AppControllerDeps {
            http,
            tokens,
            api,
            db,
            tokio: tokio_handle,
            drm,
            smtc,
            smtc_rx,
            discord,
        });

        SonoraApp::new(ctx, hwnd, ctrl, tray, hotkeys, showcase_scene, probe_cfg)
    }))?;

    if cli.probe_memory {
        let snap = probe_res.unwrap_or_else(sample_memory_snapshot);
        println!("{}", serde_json::to_string_pretty(&snap)?);

        let ws_mb = snap.main_working_set_bytes as f64 / (1024.0 * 1024.0);
        let priv_mb = snap.main_private_bytes as f64 / (1024.0 * 1024.0);
        info!(
            working_set_mb = format!("{ws_mb:.2}"),
            private_mb = format!("{priv_mb:.2}"),
            webview_count = snap.webview_process_count,
            "Memory probe completed"
        );

        if snap.main_working_set_bytes >= MEMORY_BUDGET_BYTES
            || snap.main_private_bytes >= MEMORY_BUDGET_BYTES
        {
            eprintln!(
                "MEMORY BUDGET EXCEEDED: working_set={} bytes ({:.2} MiB), private={} bytes ({:.2} MiB), limit={} bytes (80 MiB)",
                snap.main_working_set_bytes, ws_mb, snap.main_private_bytes, priv_mb, MEMORY_BUDGET_BYTES
            );
            std::process::exit(1);
        }
    }

    Ok(())
}
