use crate::bridge::{decode_event, encode_command};
use crate::error::{DrmError, DrmResult};
use crate::proxy::{start_local_proxy_with_port, ProxyServerHandle};
use sonora_core::playback::ipc::{DrmCommand, DrmEvent};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, oneshot};
use tracing::{debug, info, warn};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Environment, ICoreWebView2Environment5, ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    BrowserProcessExitedEventHandler, CoTaskMemPWSTR, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, NavigationCompletedEventHandler,
    WebMessageReceivedEventHandler,
};
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PeekMessageW,
    PostQuitMessage, PostThreadMessageW, RegisterClassW, ShowWindow, TranslateMessage, MSG,
    PM_REMOVE, SW_HIDE, WM_APP, WNDCLASSW, WS_POPUP,
};

const WORKER_WINDOW_CLASS: PCWSTR = w!("SonoraDrmHiddenWorkerWindow");
const GPU_RETRY_WAIT_MS: u64 = 2500;

#[derive(Debug, Clone)]
pub struct DrmWorkerConfig {
    pub preferred_proxy_port: Option<u16>,
    pub user_data_dir: Option<PathBuf>,
    pub disable_gpu_initially: bool,
}

impl Default for DrmWorkerConfig {
    fn default() -> Self {
        Self {
            preferred_proxy_port: None,
            user_data_dir: None,
            disable_gpu_initially: true,
        }
    }
}

pub fn default_drm_user_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Sonora")
        .join("EBWebView_DRM")
}

pub fn build_browser_args(disable_gpu: bool) -> String {
    let mut flags = Vec::with_capacity(10);
    if disable_gpu {
        flags.push("--disable-gpu");
    }
    flags.extend_from_slice(&[
        "--disable-extensions",
        "--disable-sync",
        "--disable-default-apps",
        "--disable-background-networking",
        "--disable-features=Translate,BackForwardCache,AutofillServerCommunication,MediaRouter,OptimizationHints",
        "--disable-breakpad",
        "--renderer-process-limit=1",
        "--js-flags=--max-old-space-size=64",
        "--autoplay-policy=no-user-gesture-required",
    ]);
    flags.join(" ")
}

enum WorkerOp {
    Command(DrmCommand),
    RetryWithoutGpu,
    NavigationCompleted(bool),
    Shutdown,
}

pub struct DrmWorkerHandle {
    proxy: Option<ProxyServerHandle>,
    proxy_port: u16,
    worker_url: String,
    op_tx: std_mpsc::Sender<WorkerOp>,
    thread_id: u32,
    events_tx: broadcast::Sender<DrmEvent>,
    thread_join: Option<std::thread::JoinHandle<()>>,
}

impl DrmWorkerHandle {
    pub async fn spawn(config: DrmWorkerConfig) -> DrmResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| DrmError::Proxy(format!("Failed to construct proxy HTTP client: {e}")))?;

        let proxy = start_local_proxy_with_port(http, config.preferred_proxy_port).await?;
        let proxy_port = proxy.port();
        let worker_url = proxy.worker_url();

        let user_data_dir = config
            .user_data_dir
            .clone()
            .unwrap_or_else(default_drm_user_data_dir);
        std::fs::create_dir_all(&user_data_dir)
            .map_err(|e| DrmError::WebView2(format!("Failed to create EBWebView_DRM dir: {e}")))?;

        let (events_tx, _) = broadcast::channel(128);
        let (op_tx, op_rx) = std_mpsc::channel::<WorkerOp>();
        let (ready_tx, ready_rx) = oneshot::channel::<DrmResult<u32>>();

        let events_tx_clone = events_tx.clone();
        let op_tx_clone = op_tx.clone();
        let worker_url_clone = worker_url.clone();
        let disable_gpu = config.disable_gpu_initially;

        let thread_join = std::thread::Builder::new()
            .name("sonora-drm-sta".to_string())
            .spawn(move || {
                run_sta_worker_thread(
                    worker_url_clone,
                    user_data_dir,
                    disable_gpu,
                    op_tx_clone,
                    op_rx,
                    events_tx_clone,
                    ready_tx,
                );
            })
            .map_err(|e| DrmError::WebView2(format!("Failed to spawn STA thread: {e}")))?;

        let thread_id = ready_rx
            .await
            .map_err(|_| DrmError::ChannelClosed)??;

        Ok(Self {
            proxy: Some(proxy),
            proxy_port,
            worker_url,
            op_tx,
            thread_id,
            events_tx,
            thread_join: Some(thread_join),
        })
    }

    pub fn proxy_port(&self) -> u16 {
        self.proxy_port
    }

    pub fn worker_url(&self) -> String {
        self.worker_url.clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DrmEvent> {
        self.events_tx.subscribe()
    }

    pub fn send(&self, cmd: DrmCommand) -> DrmResult<()> {
        let is_shutdown = matches!(cmd, DrmCommand::Shutdown);
        self.op_tx
            .send(WorkerOp::Command(cmd))
            .map_err(|_| DrmError::ChannelClosed)?;
        wake_sta_thread(self.thread_id);
        if is_shutdown {
            let _ = self.op_tx.send(WorkerOp::Shutdown);
            wake_sta_thread(self.thread_id);
        }
        Ok(())
    }

    pub async fn shutdown(mut self) {
        self.stop_sta_thread();
        if let Some(proxy) = self.proxy.take() {
            proxy.shutdown().await;
        }
    }

    fn stop_sta_thread(&mut self) {
        let _ = self.op_tx.send(WorkerOp::Command(DrmCommand::Shutdown));
        let _ = self.op_tx.send(WorkerOp::Shutdown);
        wake_sta_thread(self.thread_id);
        if let Some(join) = self.thread_join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for DrmWorkerHandle {
    fn drop(&mut self) {
        self.stop_sta_thread();
    }
}

fn wake_sta_thread(thread_id: u32) {
    if thread_id != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread_id, WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

struct ComStaGuard;

impl ComStaGuard {
    fn init() -> DrmResult<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(DrmError::from)?;
        }
        Ok(Self)
    }
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

struct HiddenWindow {
    hwnd: HWND,
}

impl HiddenWindow {
    fn create() -> DrmResult<Self> {
        unsafe {
            let hinstance: Option<HINSTANCE> = GetModuleHandleW(None).ok().map(|h| HINSTANCE(h.0));
            let wc = WNDCLASSW {
                lpfnWndProc: Some(hidden_wnd_proc),
                hInstance: hinstance.unwrap_or_default(),
                lpszClassName: WORKER_WINDOW_CLASS,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                Default::default(),
                WORKER_WINDOW_CLASS,
                w!("Sonora DRM Worker"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                hinstance,
                None,
            )?;

            let _ = ShowWindow(hwnd, SW_HIDE);
            Ok(Self { hwnd })
        }
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn hidden_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

struct WebViewInstance {
    environment: ICoreWebView2Environment,
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    web_message_token: i64,
    nav_completed_token: i64,
    browser_exited_token: Option<i64>,
    browser_exited_rx: std_mpsc::Receiver<()>,
    browser_pid: Option<u32>,
}

struct WebViewCreateParams<'a> {
    hwnd: HWND,
    worker_url: &'a str,
    user_data_dir: &'a Path,
    disable_gpu: bool,
    op_tx: std_mpsc::Sender<WorkerOp>,
    events_tx: broadcast::Sender<DrmEvent>,
    can_retry_gpu: bool,
}

impl WebViewInstance {
    fn create(params: WebViewCreateParams<'_>) -> DrmResult<Self> {
        let WebViewCreateParams {
            hwnd,
            worker_url,
            user_data_dir,
            disable_gpu,
            op_tx,
            events_tx,
            can_retry_gpu,
        } = params;
        let args = build_browser_args(disable_gpu);
        let env_options = CoreWebView2EnvironmentOptions::default();
        unsafe {
            env_options.set_additional_browser_arguments(args);
        }
        let options_iface: ICoreWebView2EnvironmentOptions = env_options.into();
        let user_data_str = user_data_dir.to_string_lossy().into_owned();

        let environment = {
            let (tx, rx) = std_mpsc::channel();
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| unsafe {
                    let udf = CoTaskMemPWSTR::from(user_data_str.as_str());
                    CreateCoreWebView2EnvironmentWithOptions(
                        PCWSTR::null(),
                        *udf.as_ref().as_pcwstr(),
                        &options_iface,
                        &handler,
                    )
                    .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |hr, env| {
                    hr?;
                    let _ = tx.send(env.ok_or_else(|| {
                        windows_core::Error::from(windows::Win32::Foundation::E_POINTER)
                    }));
                    Ok(())
                }),
            )?;
            rx.recv().map_err(|_| DrmError::ChannelClosed)??
        };

        let (exited_tx, browser_exited_rx) = std_mpsc::channel();
        let browser_exited_token = if let Ok(env5) = environment.cast::<ICoreWebView2Environment5>()
        {
            let mut token = 0i64;
            let handler = BrowserProcessExitedEventHandler::create(Box::new(move |_env, _args| {
                let _ = exited_tx.send(());
                Ok(())
            }));
            unsafe {
                if env5.add_BrowserProcessExited(&handler, &mut token).is_ok() {
                    Some(token)
                } else {
                    None
                }
            }
        } else {
            None
        };

        let env_for_ctrl = environment.clone();
        let controller = {
            let (tx, rx) = std_mpsc::channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| unsafe {
                    env_for_ctrl
                        .CreateCoreWebView2Controller(hwnd, &handler)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |hr, ctrl| {
                    hr?;
                    let _ = tx.send(ctrl.ok_or_else(|| {
                        windows_core::Error::from(windows::Win32::Foundation::E_POINTER)
                    }));
                    Ok(())
                }),
            )?;
            rx.recv().map_err(|_| DrmError::ChannelClosed)??
        };

        unsafe {
            let _ = controller.SetBounds(RECT {
                left: 0,
                top: 0,
                right: 1,
                bottom: 1,
            });
            let _ = controller.SetIsVisible(false);
        }

        let webview = unsafe { controller.CoreWebView2()? };
        let browser_pid = unsafe {
            let mut pid = 0u32;
            if webview.BrowserProcessId(&mut pid).is_ok() && pid != 0 {
                Some(pid)
            } else {
                None
            }
        };

        unsafe {
            if let Ok(settings) = webview.Settings() {
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetAreDefaultContextMenusEnabled(false);
                let _ = settings.SetAreDevToolsEnabled(false);
            }
        }

        let thread_id = unsafe { GetCurrentThreadId() };

        let op_tx_msg = op_tx.clone();
        let mut web_message_token = 0i64;
        unsafe {
            webview.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_sender, args| {
                    if let Some(args) = args {
                        let mut pwstr = PWSTR(ptr::null_mut());
                        if args.WebMessageAsJson(&mut pwstr).is_ok() {
                            let raw = CoTaskMemPWSTR::from(pwstr).to_string();
                            match decode_event(&raw) {
                                Ok(DrmEvent::Ready {
                                    widevine_supported: false,
                                    ref detail,
                                }) if can_retry_gpu => {
                                    warn!(
                                        detail = %detail,
                                        "Widevine unavailable with --disable-gpu; scheduling GPU retry"
                                    );
                                    let _ = op_tx_msg.send(WorkerOp::RetryWithoutGpu);
                                    wake_sta_thread(thread_id);
                                }
                                Ok(evt) => {
                                    let _ = events_tx.send(evt);
                                }
                                Err(err) => {
                                    debug!(error = %err, raw = %raw, "Failed to decode DRM worker WebMessage");
                                }
                            }
                        }
                    }
                    Ok(())
                })),
                &mut web_message_token,
            )?;
        }

        let op_tx_nav = op_tx;
        let mut nav_completed_token = 0i64;
        unsafe {
            webview.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_sender, args| {
                    let ok = args
                        .and_then(|a| {
                            let mut success = windows_core::BOOL(0);
                            a.IsSuccess(&mut success).ok().map(|()| success.as_bool())
                        })
                        .unwrap_or(true);
                    let _ = op_tx_nav.send(WorkerOp::NavigationCompleted(ok));
                    wake_sta_thread(thread_id);
                    Ok(())
                })),
                &mut nav_completed_token,
            )?;

            let url_pwstr = CoTaskMemPWSTR::from(worker_url);
            webview.Navigate(*url_pwstr.as_ref().as_pcwstr())?;
        }

        Ok(Self {
            environment,
            controller,
            webview,
            web_message_token,
            nav_completed_token,
            browser_exited_token,
            browser_exited_rx,
            browser_pid,
        })
    }

    fn post_command(&self, cmd: &DrmCommand) -> DrmResult<()> {
        let json = encode_command(cmd)?;
        unsafe {
            let pwstr = CoTaskMemPWSTR::from(json.as_str());
            self.webview.PostWebMessageAsJson(*pwstr.as_ref().as_pcwstr())?;
        }
        Ok(())
    }

    fn close_and_wait_for_exit(self) {
        let Self {
            environment,
            controller,
            webview,
            web_message_token,
            nav_completed_token,
            browser_exited_token,
            browser_exited_rx,
            browser_pid,
        } = self;

        unsafe {
            let _ = webview.remove_WebMessageReceived(web_message_token);
            let _ = webview.remove_NavigationCompleted(nav_completed_token);
            let _ = controller.Close();
        }
        drop(webview);
        drop(controller);

        let deadline = Instant::now() + Duration::from_millis(GPU_RETRY_WAIT_MS);
        let mut msg = MSG::default();
        while Instant::now() < deadline {
            if browser_exited_rx.try_recv().is_ok() {
                break;
            }
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        if let Some(token) = browser_exited_token {
            if let Ok(env5) = environment.cast::<ICoreWebView2Environment5>() {
                unsafe {
                    let _ = env5.remove_BrowserProcessExited(token);
                }
            }
        }
        drop(environment);

        if let Some(root_pid) = browser_pid {
            ensure_webview_processes_exited(root_pid, Duration::from_millis(1500));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn ensure_webview_processes_exited(root_pid: u32, wait_timeout: Duration) {
    let related_pids = collect_webview_process_tree(root_pid);
    for pid in related_pids {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
                let wait_ms = wait_timeout.as_millis().min(u32::MAX as u128) as u32;
                let res = WaitForSingleObject(handle, wait_ms);
                if res != WAIT_OBJECT_0 {
                    warn!(pid, "Terminating lingering msedgewebview2.exe before GPU retry");
                    let _ = TerminateProcess(handle, 1);
                    let _ = WaitForSingleObject(handle, 500);
                }
                let _ = CloseHandle(handle);
            }
        }
    }
}

fn collect_webview_process_tree(root_pid: u32) -> Vec<u32> {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return vec![root_pid];
    };

    let mut entries = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                entries.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }

    let mut tree = HashSet::new();
    tree.insert(root_pid);
    let mut changed = true;
    while changed {
        changed = false;
        for &(pid, parent) in &entries {
            if tree.contains(&parent) && tree.insert(pid) {
                changed = true;
            }
        }
    }

    // Terminate children first, then root browser process.
    let mut ordered: Vec<u32> = tree.into_iter().filter(|&p| p != root_pid).collect();
    ordered.push(root_pid);
    ordered
}

#[allow(clippy::too_many_arguments)]
fn run_sta_worker_thread(
    worker_url: String,
    user_data_dir: PathBuf,
    disable_gpu_initially: bool,
    op_tx: std_mpsc::Sender<WorkerOp>,
    op_rx: std_mpsc::Receiver<WorkerOp>,
    events_tx: broadcast::Sender<DrmEvent>,
    ready_tx: oneshot::Sender<DrmResult<u32>>,
) {
    let _com = match ComStaGuard::init() {
        Ok(g) => g,
        Err(err) => {
            let _ = ready_tx.send(Err(err));
            return;
        }
    };

    let window = match HiddenWindow::create() {
        Ok(w) => w,
        Err(err) => {
            let _ = ready_tx.send(Err(err));
            return;
        }
    };

    let thread_id = unsafe { GetCurrentThreadId() };

    let mut instance = match WebViewInstance::create(WebViewCreateParams {
        hwnd: window.hwnd,
        worker_url: &worker_url,
        user_data_dir: &user_data_dir,
        disable_gpu: disable_gpu_initially,
        op_tx: op_tx.clone(),
        events_tx: events_tx.clone(),
        can_retry_gpu: disable_gpu_initially,
    }) {
        Ok(inst) => Some(inst),
        Err(err) => {
            let _ = ready_tx.send(Err(err));
            return;
        }
    };

    let _ = ready_tx.send(Ok(thread_id));

    let mut nav_ready = false;
    let mut retried_gpu = !disable_gpu_initially;
    let mut cached_init: Option<DrmCommand> = None;
    let mut pending_commands: Vec<DrmCommand> = Vec::new();
    let mut msg = MSG::default();
    let mut should_exit = false;

    loop {
        while let Ok(op) = op_rx.try_recv() {
            match op {
                WorkerOp::NavigationCompleted(ok) => {
                    if ok {
                        nav_ready = true;
                        if let Some(ref inst) = instance {
                            for cmd in pending_commands.drain(..) {
                                if let Err(err) = inst.post_command(&cmd) {
                                    warn!("Failed posting queued DRM command: {err}");
                                }
                            }
                        }
                    } else {
                        let _ = events_tx.send(DrmEvent::Error {
                            code: "WORKER_NAVIGATION_FAILED".to_string(),
                            message: format!("Failed navigating to {worker_url}"),
                        });
                    }
                }
                WorkerOp::Command(cmd) => {
                    if matches!(cmd, DrmCommand::Initialize { .. }) {
                        cached_init = Some(cmd.clone());
                    }
                    if nav_ready {
                        if let Some(ref inst) = instance {
                            if let Err(err) = inst.post_command(&cmd) {
                                warn!("Failed posting DRM command: {err}");
                            }
                        }
                    } else {
                        pending_commands.push(cmd);
                    }
                }
                WorkerOp::RetryWithoutGpu => {
                    if retried_gpu {
                        continue;
                    }
                    retried_gpu = true;
                    nav_ready = false;
                    info!("Retrying headless WebView2 DRM worker without --disable-gpu");

                    if let Some(prev) = instance.take() {
                        prev.close_and_wait_for_exit();
                    }

                    match WebViewInstance::create(WebViewCreateParams {
                        hwnd: window.hwnd,
                        worker_url: &worker_url,
                        user_data_dir: &user_data_dir,
                        disable_gpu: false,
                        op_tx: op_tx.clone(),
                        events_tx: events_tx.clone(),
                        can_retry_gpu: false,
                    }) {
                        Ok(new_inst) => {
                            instance = Some(new_inst);
                            if let Some(init_cmd) = cached_init.clone() {
                                pending_commands.insert(0, init_cmd);
                            }
                        }
                        Err(err) => {
                            let _ = events_tx.send(DrmEvent::Error {
                                code: "GPU_RETRY_FAILED".to_string(),
                                message: err.to_string(),
                            });
                        }
                    }
                }
                WorkerOp::Shutdown => {
                    should_exit = true;
                    unsafe {
                        PostQuitMessage(0);
                    }
                }
            }
        }

        if should_exit {
            break;
        }

        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0).0 };
        if ret <= 0 {
            break;
        }
        if msg.message != WM_APP {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    if let Some(inst) = instance.take() {
        inst.close_and_wait_for_exit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_args_include_minimal_flags_and_toggle_disable_gpu() {
        let with_gpu_disabled = build_browser_args(true);
        assert!(with_gpu_disabled.contains("--disable-gpu"));
        assert!(with_gpu_disabled.contains("--disable-extensions"));
        assert!(with_gpu_disabled.contains("--disable-sync"));
        assert!(with_gpu_disabled.contains("--disable-default-apps"));
        assert!(with_gpu_disabled.contains("--disable-background-networking"));
        assert!(with_gpu_disabled.contains(
            "--disable-features=Translate,BackForwardCache,AutofillServerCommunication,MediaRouter,OptimizationHints"
        ));
        assert!(with_gpu_disabled.contains("--disable-breakpad"));
        assert!(with_gpu_disabled.contains("--renderer-process-limit=1"));
        assert!(with_gpu_disabled.contains("--js-flags=--max-old-space-size=64"));

        let without_gpu_disabled = build_browser_args(false);
        assert!(!without_gpu_disabled.contains("--disable-gpu"));
        assert!(without_gpu_disabled.contains(
            "--disable-features=Translate,BackForwardCache,AutofillServerCommunication,MediaRouter,OptimizationHints"
        ));
        assert!(without_gpu_disabled.contains("--disable-breakpad"));
        assert!(without_gpu_disabled.contains("--renderer-process-limit=1"));
    }

    #[test]
    fn default_user_data_dir_targets_sonora_ebwebview_drm() {
        let dir = default_drm_user_data_dir();
        let s = dir.to_string_lossy();
        assert!(s.ends_with("Sonora\\EBWebView_DRM") || s.ends_with("Sonora/EBWebView_DRM"));
    }

    #[tokio::test]
    #[ignore]
    async fn live_headless_webview2_worker_spawns_and_reports_widevine_ready() {
        let temp_dir = std::env::temp_dir().join(format!(
            "sonora_drm_test_{}",
            std::process::id()
        ));
        let worker = DrmWorkerHandle::spawn(DrmWorkerConfig {
            preferred_proxy_port: None,
            user_data_dir: Some(temp_dir.clone()),
            disable_gpu_initially: true,
        })
        .await
        .expect("headless WebView2 worker should spawn");

        let mut rx = worker.subscribe();
        let port = worker.proxy_port();
        worker
            .send(DrmCommand::Initialize {
                developer_token: "invalid.jwt.smoke".to_string(),
                media_user_token: None,
                storefront: "us".to_string(),
                proxy_port: port,
            })
            .expect("send Initialize");

        let evt = tokio::time::timeout(Duration::from_secs(15), rx.recv())
            .await
            .expect("timed out waiting for worker event")
            .expect("event channel closed");

        match evt {
            DrmEvent::Ready { widevine_supported, detail } => {
                assert!(widevine_supported, "Widevine expected supported: {detail}");
            }
            DrmEvent::Error { code, message } => {
                // MusicKit.configure may fail on fake JWT after Widevine EME check passes;
                // ensure it wasn't a WebView2 launch failure.
                assert!(!code.contains("GPU_RETRY_FAILED"), "{code}: {message}");
            }
            other => panic!("unexpected initial event: {other:?}"),
        }

        worker.shutdown().await;
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
