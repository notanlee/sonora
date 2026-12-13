use axum::{
    body::Body,
    extract::{Path, RawQuery, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode},
    response::Response,
    routing::{any, get},
    Router,
};
use std::net::SocketAddr;
use tower_http::cors::{Any, CorsLayer};
use tracing::{info, warn};

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Clone)]
struct ProxyState {
    http: reqwest::Client,
}

pub async fn start_local_proxy(http: reqwest::Client) -> Option<u16> {
    let state = ProxyState { http };
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/amp-proxy/{*path}", any(forward_amp_api))
        .route("/api-proxy/{*path}", any(forward_catalog_api))
        .route("/play-proxy/{*path}", any(forward_play_api))
        .layer(cors)
        .with_state(state);

    let listener = match tokio::net::TcpListener::bind("127.0.0.1:14280").await {
        Ok(l) => l,
        Err(_) => match tokio::net::TcpListener::bind("127.0.0.1:0").await {
            Ok(l) => l,
            Err(err) => {
                warn!("Failed to bind local origin proxy: {err}");
                return None;
            }
        },
    };

    let addr: SocketAddr = listener.local_addr().ok()?;
    let port = addr.port();
    info!(port, "Local MusicKit origin/CORS proxy listening on 127.0.0.1");

    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, app).await {
            warn!("Local proxy server exited: {err}");
        }
    });

    Some(port)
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
        "https://amp-api.music.apple.com",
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
        "https://api.music.apple.com",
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
        "https://play.itunes.apple.com",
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
    let mut target_url = format!("{}/{}", upstream_base, path.trim_start_matches('/'));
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
