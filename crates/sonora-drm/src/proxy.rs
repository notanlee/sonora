use crate::error::{DrmError, DrmResult};
use crate::worker_html::DRM_WORKER_HTML;
use axum::{
    body::Body,
    extract::{Path, RawQuery, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{any, get},
    Router,
};
use std::net::SocketAddr;
use tokio::sync::oneshot;
use tower_http::cors::{Any, CorsLayer};
use tracing::{info, warn};

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone)]
pub struct UpstreamTargets {
    pub amp: String,
    pub api: String,
    pub play: String,
}

impl Default for UpstreamTargets {
    fn default() -> Self {
        Self {
            amp: "https://amp-api.music.apple.com".to_string(),
            api: "https://api.music.apple.com".to_string(),
            play: "https://play.itunes.apple.com".to_string(),
        }
    }
}

#[derive(Clone)]
struct ProxyState {
    http: reqwest::Client,
    upstreams: UpstreamTargets,
}

#[derive(Debug)]
pub struct ProxyServerHandle {
    port: u16,
    shutdown_tx: Option<oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl ProxyServerHandle {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn worker_url(&self) -> String {
        format!("http://127.0.0.1:{}/drm-worker.html", self.port)
    }

    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for ProxyServerHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub fn build_proxy_router(http: reqwest::Client, upstreams: UpstreamTargets) -> Router {
    let state = ProxyState { http, upstreams };
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/drm-worker.html", get(serve_drm_worker_html))
        .route("/amp-proxy/{*path}", any(forward_amp_api))
        .route("/api-proxy/{*path}", any(forward_catalog_api))
        .route("/play-proxy/{*path}", any(forward_play_api))
        .layer(cors)
        .with_state(state)
}

pub async fn start_local_proxy(http: reqwest::Client) -> DrmResult<ProxyServerHandle> {
    start_local_proxy_with_upstreams(http, None, UpstreamTargets::default()).await
}

pub async fn start_local_proxy_with_port(
    http: reqwest::Client,
    preferred_port: Option<u16>,
) -> DrmResult<ProxyServerHandle> {
    start_local_proxy_with_upstreams(http, preferred_port, UpstreamTargets::default()).await
}

pub async fn start_local_proxy_with_upstreams(
    http: reqwest::Client,
    preferred_port: Option<u16>,
    upstreams: UpstreamTargets,
) -> DrmResult<ProxyServerHandle> {
    let app = build_proxy_router(http, upstreams);

    let listener = match preferred_port {
        Some(port) if port > 0 => match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => l,
            Err(_) => tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|e| DrmError::Proxy(format!("Failed to bind local origin proxy: {e}")))?,
        },
        _ => tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| DrmError::Proxy(format!("Failed to bind local origin proxy: {e}")))?,
    };

    let addr: SocketAddr = listener
        .local_addr()
        .map_err(|e| DrmError::Proxy(format!("Failed to read proxy local_addr: {e}")))?;
    let port = addr.port();
    info!(port, "Local MusicKit DRM origin/CORS proxy listening on 127.0.0.1");

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async {
            let _ = shutdown_rx.await;
        });
        if let Err(err) = server.await {
            warn!("Local DRM proxy server exited: {err}");
        }
    });

    Ok(ProxyServerHandle {
        port,
        shutdown_tx: Some(shutdown_tx),
        task: Some(task),
    })
}

async fn serve_drm_worker_html() -> Response {
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store, max-age=0"),
            ),
        ],
        DRM_WORKER_HTML,
    )
        .into_response()
}

async fn forward_amp_api(
    State(state): State<ProxyState>,
    method: Method,
    Path(path): Path<String>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    forward_upstream(
        &state.http,
        &state.upstreams.amp,
        method,
        &path,
        raw_query,
        headers,
        body,
    )
    .await
}

async fn forward_catalog_api(
    State(state): State<ProxyState>,
    method: Method,
    Path(path): Path<String>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    forward_upstream(
        &state.http,
        &state.upstreams.api,
        method,
        &path,
        raw_query,
        headers,
        body,
    )
    .await
}

async fn forward_play_api(
    State(state): State<ProxyState>,
    method: Method,
    Path(path): Path<String>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    forward_upstream(
        &state.http,
        &state.upstreams.play,
        method,
        &path,
        raw_query,
        headers,
        body,
    )
    .await
}

async fn forward_upstream(
    http: &reqwest::Client,
    upstream_base: &str,
    method: Method,
    path: &str,
    raw_query: Option<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let mut target_url = format!(
        "{}/{}",
        upstream_base.trim_end_matches('/'),
        path.trim_start_matches('/')
    );
    if let Some(q) = raw_query {
        if !q.is_empty() {
            target_url.push('?');
            target_url.push_str(&q);
        }
    }

    let req_method =
        reqwest::Method::from_bytes(method.as_str().as_bytes()).unwrap_or(reqwest::Method::GET);

    let mut req = http.request(req_method, &target_url);

    for (name, val) in &headers {
        let lower = name.as_str().to_ascii_lowercase();
        let should_forward = matches!(
            lower.as_str(),
            "authorization"
                | "music-user-token"
                | "media-user-token"
                | "content-type"
                | "accept"
                | "accept-language"
        ) || lower.starts_with("x-apple-");

        if should_forward {
            if let Ok(v) = val.to_str() {
                req = req.header(name.as_str(), v);
            }
        }
    }

    req = req
        .header("User-Agent", BROWSER_UA)
        .header("Origin", "https://music.apple.com")
        .header("Referer", "https://music.apple.com/");

    if !body.is_empty() {
        req = req.body(body.to_vec());
    }

    match req.send().await {
        Ok(resp) => {
            let status =
                StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let content_type = resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("application/json")
                .to_string();
            let bytes = resp.bytes().await.unwrap_or_default();

            let mut out = Response::new(Body::from(bytes));
            *out.status_mut() = status;
            if let Ok(hv) = HeaderValue::from_str(&content_type) {
                out.headers_mut().insert("content-type", hv);
            }
            out
        }
        Err(err) => {
            let mut out = Response::new(Body::from(err.to_string()));
            *out.status_mut() = StatusCode::BAD_GATEWAY;
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Json};
    use serde_json::{json, Value};

    async fn spawn_mock_upstream() -> (u16, oneshot::Sender<()>) {
        let app = Router::new().route(
            "/v1/test/{*rest}",
            any(|method: Method, Path(rest): Path<String>, RawQuery(q): RawQuery, headers: HeaderMap, body: axum::body::Bytes| async move {
                let auth = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                let mut_tok = headers
                    .get("music-user-token")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                let origin = headers
                    .get("origin")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                Json(json!({
                    "method": method.as_str(),
                    "rest": rest,
                    "query": q,
                    "auth": auth,
                    "musicUserToken": mut_tok,
                    "origin": origin,
                    "body": String::from_utf8_lossy(&body).to_string(),
                }))
            }),
        ).route("/ping", get(|| async { "pong" }));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await;
        });
        (port, tx)
    }

    #[tokio::test]
    async fn proxy_serves_health_and_drm_worker_html() {
        let client = reqwest::Client::new();
        let proxy = start_local_proxy(client.clone()).await.unwrap();

        let health = client
            .get(format!("{}/health", proxy.base_url()))
            .send()
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);
        assert_eq!(health.text().await.unwrap(), "ok");

        let html_resp = client
            .get(proxy.worker_url())
            .send()
            .await
            .unwrap();
        assert_eq!(html_resp.status(), StatusCode::OK);
        let ct = html_resp
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(ct.contains("text/html"));
        let body = html_resp.text().await.unwrap();
        assert!(body.contains("com.widevine.alpha"));
        assert!(body.contains("setQueueAndPlay"));
        assert!(body.contains("nowPlayingChanged"));
        assert!(body.contains("positionTick"));
        assert!(!body.contains("tailwindcss"));

        proxy.shutdown().await;
    }

    #[tokio::test]
    async fn proxy_forwards_amp_api_and_play_routes_with_apple_headers() {
        let (amp_port, amp_tx) = spawn_mock_upstream().await;
        let (api_port, api_tx) = spawn_mock_upstream().await;
        let (play_port, play_tx) = spawn_mock_upstream().await;

        let upstreams = UpstreamTargets {
            amp: format!("http://127.0.0.1:{amp_port}"),
            api: format!("http://127.0.0.1:{api_port}"),
            play: format!("http://127.0.0.1:{play_port}"),
        };

        let client = reqwest::Client::new();
        let proxy = start_local_proxy_with_upstreams(client.clone(), None, upstreams)
            .await
            .unwrap();

        let amp_resp: Value = client
            .post(format!(
                "{}/amp-proxy/v1/test/songs?l=en-US",
                proxy.base_url()
            ))
            .header("Authorization", "Bearer dev-jwt")
            .header("Music-User-Token", "user-tok-123")
            .body("hello-amp")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(amp_resp["method"], "POST");
        assert_eq!(amp_resp["rest"], "songs");
        assert_eq!(amp_resp["query"], "l=en-US");
        assert_eq!(amp_resp["auth"], "Bearer dev-jwt");
        assert_eq!(amp_resp["musicUserToken"], "user-tok-123");
        assert_eq!(amp_resp["origin"], "https://music.apple.com");
        assert_eq!(amp_resp["body"], "hello-amp");

        let api_resp: Value = client
            .get(format!("{}/api-proxy/v1/test/albums", proxy.base_url()))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(api_resp["rest"], "albums");

        let play_resp = client
            .get(format!("{}/play-proxy/ping", proxy.base_url()))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(play_resp, "pong");

        proxy.shutdown().await;
        let _ = amp_tx.send(());
        let _ = api_tx.send(());
        let _ = play_tx.send(());
    }

    #[tokio::test]
    async fn proxy_falls_back_to_ephemeral_port_when_preferred_port_occupied() {
        let occupied = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let occupied_port = occupied.local_addr().unwrap().port();

        let client = reqwest::Client::new();
        let proxy = start_local_proxy_with_port(client.clone(), Some(occupied_port))
            .await
            .unwrap();
        assert_ne!(proxy.port(), occupied_port);
        assert_ne!(proxy.port(), 0);

        let health = client
            .get(format!("{}/health", proxy.base_url()))
            .send()
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);

        proxy.shutdown().await;
        drop(occupied);
    }
}
