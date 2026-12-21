use crate::error::{DrmError, DrmResult};
use sonora_core::auth::jwt_extractor::decode_jwt_parts;
use sonora_core::auth::vault::{Vault, KEY_DEVELOPER_JWT, KEY_MEDIA_USER_TOKEN};
use sonora_core::models::AuthStatus;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr;
use std::rc::Rc;
use std::sync::mpsc as std_mpsc;
use tokio::sync::oneshot;
use tracing::{info, warn};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Controller, ICoreWebView2Environment,
    ICoreWebView2EnvironmentOptions, ICoreWebView2_2,
};
use webview2_com::{
    CoTaskMemPWSTR, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, GetCookiesCompletedHandler,
};
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::UpdateWindow;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, KillTimer, PostMessageW, PostQuitMessage, RegisterClassW,
    SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage, GWLP_USERDATA, MSG, SM_CXSCREEN,
    SM_CYSCREEN, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_SIZE, WM_TIMER, WNDCLASSW,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

pub const APPLE_LOGIN_URL: &str = "https://music.apple.com/us/login";
pub const APPLE_COOKIE_URI: &str = "https://music.apple.com";
const LOGIN_WINDOW_CLASS: PCWSTR = w!("SonoraAppleIdLoginWindow");
const TIMER_POLL_COOKIES: usize = 1;
const COOKIE_POLL_INTERVAL_MS: u32 = 750;
const LOGIN_WIDTH: i32 = 520;
const LOGIN_HEIGHT: i32 = 720;

pub fn default_login_user_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Sonora")
        .join("EBWebView_Login")
}

/// Spawns an ephemeral visible WebView2 login window on a dedicated STA thread,
/// navigates to `https://music.apple.com/us/login`, polls cookies for `media-user-token`,
/// persists it into `sonora_core::auth::Vault`, closes and drops the login WebView2
/// controller immediately, and returns the updated `AuthStatus`.
pub async fn open_login_window() -> DrmResult<AuthStatus> {
    open_login_window_with_storefront("us").await
}

pub async fn open_login_window_with_storefront(storefront: &str) -> DrmResult<AuthStatus> {
    let sf = if storefront.trim().is_empty() {
        "us".to_string()
    } else {
        storefront.trim().to_ascii_lowercase()
    };

    let (tx, rx) = oneshot::channel::<DrmResult<Option<String>>>();
    std::thread::Builder::new()
        .name("sonora-apple-login".to_string())
        .spawn(move || {
            let res = run_login_window_sta();
            let _ = tx.send(res);
        })
        .map_err(|e| DrmError::WebView2(format!("Failed to spawn Apple ID login thread: {e}")))?;

    let captured_token = rx.await.map_err(|_| DrmError::ChannelClosed)??;
    if let Some(ref token) = captured_token {
        Vault::set_secret(KEY_MEDIA_USER_TOKEN, token)?;
        info!("Captured media-user-token into Windows Credential Manager");
    }

    Ok(build_auth_status(&sf))
}

pub fn build_auth_status(storefront: &str) -> AuthStatus {
    let dev_info = Vault::get_secret(KEY_DEVELOPER_JWT)
        .ok()
        .flatten()
        .and_then(|raw| decode_jwt_parts(&raw).map(|(_, pay)| (pay.exp, pay.iss)));

    let is_signed_in = Vault::get_secret(KEY_MEDIA_USER_TOKEN)
        .ok()
        .flatten()
        .is_some();

    AuthStatus {
        has_developer_token: dev_info.is_some(),
        developer_token_exp: dev_info.as_ref().and_then(|(exp, _)| *exp),
        developer_token_iss: dev_info.and_then(|(_, iss)| iss),
        is_signed_in,
        storefront: storefront.to_string(),
    }
}

/// Helper used by both live cookie polling and unit tests to find `media-user-token`.
pub fn extract_media_user_token_from_pairs<'a, I>(cookies: I) -> Option<String>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    cookies.into_iter().find_map(|(name, value)| {
        if name == "media-user-token" && !value.trim().is_empty() {
            Some(value.to_string())
        } else {
            None
        }
    })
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

struct LoginWindowState {
    controller: ICoreWebView2Controller,
    webview2: ICoreWebView2_2,
    poll_in_flight: Cell<bool>,
    captured_token: RefCell<Option<String>>,
}

fn run_login_window_sta() -> DrmResult<Option<String>> {
    let _com = ComStaGuard::init()?;

    let user_data_dir = default_login_user_data_dir();
    std::fs::create_dir_all(&user_data_dir)
        .map_err(|e| DrmError::WebView2(format!("Failed to create EBWebView_Login dir: {e}")))?;

    let hwnd = unsafe {
        let hinstance: Option<HINSTANCE> = GetModuleHandleW(None).ok().map(|h| HINSTANCE(h.0));
        let wc = WNDCLASSW {
            lpfnWndProc: Some(login_wnd_proc),
            hInstance: hinstance.unwrap_or_default(),
            lpszClassName: LOGIN_WINDOW_CLASS,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((screen_w - LOGIN_WIDTH) / 2).max(0);
        let y = ((screen_h - LOGIN_HEIGHT) / 2).max(0);

        CreateWindowExW(
            Default::default(),
            LOGIN_WINDOW_CLASS,
            w!("Sign in with Apple ID — Sonora"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            x,
            y,
            LOGIN_WIDTH,
            LOGIN_HEIGHT,
            None,
            None,
            hinstance,
            None,
        )?
    };

    let env_options = CoreWebView2EnvironmentOptions::default();
    let options_iface: ICoreWebView2EnvironmentOptions = env_options.into();
    let user_data_str = user_data_dir.to_string_lossy().into_owned();

    let environment: ICoreWebView2Environment = {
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

    let controller: ICoreWebView2Controller = {
        let (tx, rx) = std_mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                environment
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

    let webview = unsafe { controller.CoreWebView2()? };
    let webview2: ICoreWebView2_2 = webview.cast()?;

    unsafe {
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        let _ = controller.SetBounds(rect);
        let _ = controller.SetIsVisible(true);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let url = CoTaskMemPWSTR::from(APPLE_LOGIN_URL);
        webview.Navigate(*url.as_ref().as_pcwstr())?;
    }

    let state = Rc::new(LoginWindowState {
        controller,
        webview2,
        poll_in_flight: Cell::new(false),
        captured_token: RefCell::new(None),
    });

    let raw_ptr = Rc::into_raw(state.clone()) as isize;
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
        let _ = SetTimer(Some(hwnd), TIMER_POLL_COOKIES, COOKIE_POLL_INTERVAL_MS, None);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // Reclaim GWLP_USERDATA if WM_DESTROY did not already clear it.
    unsafe {
        let ptr_val = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if ptr_val != 0 {
            drop(Rc::from_raw(ptr_val as *const LoginWindowState));
        }
        let _ = DestroyWindow(hwnd);
    }

    let captured = state.captured_token.borrow().clone();

    // Immediately close & drop the login WebView2 controller before returning.
    unsafe {
        let _ = state.controller.Close();
    }
    drop(state);

    Ok(captured)
}

unsafe extern "system" fn login_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr_val = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    let state_opt = if ptr_val != 0 {
        let rc = Rc::from_raw(ptr_val as *const LoginWindowState);
        let cloned = rc.clone();
        std::mem::forget(rc);
        Some(cloned)
    } else {
        None
    };

    match msg {
        WM_SIZE => {
            if let Some(state) = state_opt {
                let mut rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut rect);
                let _ = state.controller.SetBounds(rect);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_POLL_COOKIES => {
            if let Some(state) = state_opt {
                poll_login_cookies(hwnd, &state);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = KillTimer(Some(hwnd), TIMER_POLL_COOKIES);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_POLL_COOKIES);
            let prev = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if prev != 0 {
                drop(Rc::from_raw(prev as *const LoginWindowState));
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn poll_login_cookies(hwnd: HWND, state: &Rc<LoginWindowState>) {
    if state.poll_in_flight.get() || state.captured_token.borrow().is_some() {
        return;
    }

    let Ok(cookie_mgr) = (unsafe { state.webview2.CookieManager() }) else {
        return;
    };

    state.poll_in_flight.set(true);
    let state_cb = state.clone();

    let handler = GetCookiesCompletedHandler::create(Box::new(move |hr, list| {
        state_cb.poll_in_flight.set(false);
        if hr.is_err() {
            return Ok(());
        }
        let Some(list) = list else {
            return Ok(());
        };

        let mut count = 0u32;
        if unsafe { list.Count(&mut count) }.is_err() {
            return Ok(());
        }

        for i in 0..count {
            let Ok(cookie) = (unsafe { list.GetValueAtIndex(i) }) else {
                continue;
            };
            let mut name_pwstr = PWSTR(ptr::null_mut());
            let mut val_pwstr = PWSTR(ptr::null_mut());
            if unsafe { cookie.Name(&mut name_pwstr) }.is_ok()
                && unsafe { cookie.Value(&mut val_pwstr) }.is_ok()
            {
                let name = CoTaskMemPWSTR::from(name_pwstr).to_string();
                let value = CoTaskMemPWSTR::from(val_pwstr).to_string();
                if let Some(tok) = extract_media_user_token_from_pairs([(name.as_str(), value.as_str())]) {
                    *state_cb.captured_token.borrow_mut() = Some(tok);
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_POLL_COOKIES);
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    break;
                }
            }
        }
        Ok(())
    }));

    unsafe {
        let uri = CoTaskMemPWSTR::from(APPLE_COOKIE_URI);
        if let Err(err) = cookie_mgr.GetCookies(*uri.as_ref().as_pcwstr(), &handler) {
            state.poll_in_flight.set(false);
            warn!("Failed polling login WebView2 cookies: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_non_empty_media_user_token_from_cookies() {
        assert_eq!(
            extract_media_user_token_from_pairs([
                ("geo", "US"),
                ("media-user-token", "   "),
                ("itua", "US"),
            ]),
            None
        );

        assert_eq!(
            extract_media_user_token_from_pairs([
                ("geo", "US"),
                ("media-user-token", "Atza|ExampleToken123"),
            ]),
            Some("Atza|ExampleToken123".to_string())
        );
    }

    #[test]
    fn login_user_data_dir_is_isolated_from_drm_worker() {
        let login_dir = default_login_user_data_dir();
        let s = login_dir.to_string_lossy();
        assert!(s.ends_with("Sonora\\EBWebView_Login") || s.ends_with("Sonora/EBWebView_Login"));
    }
}
