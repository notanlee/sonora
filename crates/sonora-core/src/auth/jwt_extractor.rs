use crate::auth::vault::{Vault, KEY_DEVELOPER_JWT};
use crate::error::{AppError, AppResult};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, USER_AGENT};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tracing::{info, warn};

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtHeader {
    pub typ: Option<String>,
    pub alg: Option<String>,
    pub kid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtPayload {
    pub iss: Option<String>,
    pub iat: Option<i64>,
    pub exp: Option<i64>,
    pub origin: Option<String>,
    pub root_https_origin: Option<Vec<String>>,
}

#[derive(Clone)]
pub struct DeveloperToken {
    pub token: String,
    pub iss: Option<String>,
    pub kid: Option<String>,
    pub exp: i64,
}

impl std::fmt::Debug for DeveloperToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeveloperToken")
            .field("token", &"<redacted>")
            .field("iss", &self.iss)
            .field("kid", &self.kid)
            .field("exp", &self.exp)
            .finish()
    }
}

impl DeveloperToken {
    pub fn is_valid(&self, min_ttl_secs: i64) -> bool {
        let now = chrono::Utc::now().timestamp();
        self.exp > now + min_ttl_secs
    }
}

pub fn decode_jwt_parts(jwt: &str) -> Option<(JwtHeader, JwtPayload)> {
    let mut parts = jwt.split('.');
    let hdr_b64 = parts.next()?;
    let pay_b64 = parts.next()?;
    let _sig = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    let hdr_bytes = URL_SAFE_NO_PAD
        .decode(hdr_b64.trim_end_matches('='))
        .ok()?;
    let pay_bytes = URL_SAFE_NO_PAD
        .decode(pay_b64.trim_end_matches('='))
        .ok()?;

    let header: JwtHeader = serde_json::from_slice(&hdr_bytes).ok()?;
    let payload: JwtPayload = serde_json::from_slice(&pay_bytes).ok()?;
    Some((header, payload))
}

pub fn select_best_jwt_from_bundle(bundle_text: &str, now_ts: i64) -> Option<DeveloperToken> {
    let jwt_re =
        Regex::new(r"eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}").ok()?;

    let mut candidates: Vec<(u8, DeveloperToken)> = Vec::new();
    for m in jwt_re.find_iter(bundle_text) {
        let raw = m.as_str();
        let Some((hdr, pay)) = decode_jwt_parts(raw) else {
            continue;
        };
        if hdr.alg.as_deref() != Some("ES256") {
            continue;
        }
        let exp = pay.exp.unwrap_or(0);
        if exp <= now_ts + 300 {
            continue;
        }

        // Priority: AMPWebPlay / WebPlayKid (3) > unrestricted ES256 (2) > origin-pinned ES256 (1)
        let score = if pay.iss.as_deref() == Some("AMPWebPlay")
            || hdr.kid.as_deref() == Some("WebPlayKid")
        {
            3
        } else if pay.origin.is_none() {
            2
        } else {
            1
        };

        candidates.push((
            score,
            DeveloperToken {
                token: raw.to_string(),
                iss: pay.iss,
                kid: hdr.kid,
                exp,
            },
        ));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.exp.cmp(&a.1.exp)));
    candidates.into_iter().next().map(|(_, tok)| tok)
}

pub async fn extract_developer_token(http: &reqwest::Client) -> AppResult<DeveloperToken> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));

    let html = http
        .get("https://music.apple.com/us/browse")
        .headers(headers.clone())
        .send()
        .await?
        .error_for_status()
        .map_err(|e| AppError::JwtExtraction(format!("Failed to load music.apple.com: {e}")))?
        .text()
        .await?;

    let bundle_re = Regex::new(r#"(/assets/index[^"'\s]+\.js)"#)
        .map_err(|e| AppError::JwtExtraction(e.to_string()))?;

    let mut bundle_paths: Vec<String> = bundle_re
        .captures_iter(&html)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect();
    bundle_paths.dedup();

    if bundle_paths.is_empty() {
        return Err(AppError::JwtExtraction(
            "Could not locate /assets/index*.js bundle on music.apple.com".into(),
        ));
    }

    let now = chrono::Utc::now().timestamp();
    for path in bundle_paths {
        let url = format!("https://music.apple.com{path}");
        let js = http
            .get(&url)
            .headers(headers.clone())
            .send()
            .await?
            .error_for_status()
            .map_err(|e| AppError::JwtExtraction(format!("Failed to fetch bundle {url}: {e}")))?
            .text()
            .await?;

        if let Some(tok) = select_best_jwt_from_bundle(&js, now) {
            info!(
                iss = ?tok.iss,
                kid = ?tok.kid,
                exp = tok.exp,
                "Extracted public Apple Music Developer JWT"
            );
            return Ok(tok);
        }
    }

    Err(AppError::JwtExtraction(
        "No valid ES256 Developer JWT found in Apple Music JS bundles".into(),
    ))
}

#[derive(Clone)]
pub struct TokenManager {
    http: reqwest::Client,
    cached_jwt: Arc<RwLock<Option<DeveloperToken>>>,
    refresh_lock: Arc<Mutex<()>>,
}

impl TokenManager {
    pub fn new(http: reqwest::Client) -> Self {
        let initial = Vault::get_secret(KEY_DEVELOPER_JWT)
            .ok()
            .flatten()
            .and_then(|raw| {
                let (hdr, pay) = decode_jwt_parts(&raw)?;
                let tok = DeveloperToken {
                    token: raw,
                    iss: pay.iss,
                    kid: hdr.kid,
                    exp: pay.exp.unwrap_or(0),
                };
                if tok.is_valid(300) {
                    Some(tok)
                } else {
                    None
                }
            });

        Self {
            http,
            cached_jwt: Arc::new(RwLock::new(initial)),
            refresh_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn get_developer_token(&self, force_refresh: bool) -> AppResult<DeveloperToken> {
        if !force_refresh {
            let guard = self.cached_jwt.read().await;
            if let Some(tok) = guard.as_ref() {
                if tok.is_valid(300) {
                    return Ok(tok.clone());
                }
            }
        }

        let _flight = self.refresh_lock.lock().await;
        if !force_refresh {
            let guard = self.cached_jwt.read().await;
            if let Some(tok) = guard.as_ref() {
                if tok.is_valid(300) {
                    return Ok(tok.clone());
                }
            }
        }

        let fresh = extract_developer_token(&self.http).await?;
        if let Err(err) = Vault::set_secret(KEY_DEVELOPER_JWT, &fresh.token) {
            warn!("Could not persist developer JWT to Credential Manager: {err}");
        }
        let mut guard = self.cached_jwt.write().await;
        *guard = Some(fresh.clone());
        Ok(fresh)
    }

    pub async fn current_cached_info(&self) -> Option<DeveloperToken> {
        self.cached_jwt.read().await.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_fake_jwt(header_json: &str, payload_json: &str) -> String {
        let h = URL_SAFE_NO_PAD.encode(header_json.as_bytes());
        let p = URL_SAFE_NO_PAD.encode(payload_json.as_bytes());
        let s = URL_SAFE_NO_PAD.encode(b"fake_signature_bytes_for_unit_test_123456");
        format!("{h}.{p}.{s}")
    }

    #[test]
    fn prioritizes_amp_web_play_over_origin_pinned() {
        let now = 1_700_000_000;
        let tok_pinned = make_fake_jwt(
            r#"{"typ":"JWT","alg":"ES256","kid":"97DQU9QUD6"}"#,
            r#"{"iss":"M62YD85FTQ","iat":1700000000,"exp":1800000000,"origin":"*.apple.com"}"#,
        );
        let tok_amp = make_fake_jwt(
            r#"{"typ":"JWT","alg":"ES256","kid":"WebPlayKid"}"#,
            r#"{"iss":"AMPWebPlay","iat":1700000000,"exp":1800000000}"#,
        );
        let tok_expired = make_fake_jwt(
            r#"{"typ":"JWT","alg":"ES256","kid":"WebPlayKid"}"#,
            r#"{"iss":"AMPWebPlay","iat":1600000000,"exp":1650000000}"#,
        );

        let bundle = format!(
            "const a=\"{tok_expired}\"; const b=\"{tok_pinned}\"; const c=\"{tok_amp}\";"
        );
        let best = select_best_jwt_from_bundle(&bundle, now).expect("should find best JWT");
        assert_eq!(best.iss.as_deref(), Some("AMPWebPlay"));
        assert_eq!(best.kid.as_deref(), Some("WebPlayKid"));
    }

    #[tokio::test]
    #[ignore]
    async fn live_jwt_and_charts_smoke() {
        let client = reqwest::Client::new();
        let tok = extract_developer_token(&client)
            .await
            .expect("live extraction should succeed");
        assert!(tok.is_valid(60));

        let resp = client
            .get("https://amp-api.music.apple.com/v1/catalog/us/charts?types=songs&limit=1")
            .bearer_auth(&tok.token)
            .header("Origin", "https://music.apple.com")
            .header("Referer", "https://music.apple.com/")
            .send()
            .await
            .expect("charts request should succeed");
        assert_eq!(resp.status(), 200);
    }
}
