use crate::auth::jwt_extractor::TokenManager;
use crate::auth::vault::{Vault, KEY_MEDIA_USER_TOKEN};
use crate::error::{AppError, AppResult};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, ORIGIN, REFERER, USER_AGENT};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tracing::{debug, warn};

const AMP_API_BASE: &str = "https://amp-api.music.apple.com";
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Clone)]
pub struct AppleMusicClient {
    pub http: reqwest::Client,
    pub tokens: TokenManager,
    storefront: Arc<RwLock<String>>,
    base_url: String,
    dev_token_override: Option<String>,
    user_token_override: Option<String>,
}

impl AppleMusicClient {
    pub fn new(http: reqwest::Client, tokens: TokenManager) -> Self {
        Self {
            http,
            tokens,
            storefront: Arc::new(RwLock::new("us".to_string())),
            base_url: AMP_API_BASE.to_string(),
            dev_token_override: None,
            user_token_override: None,
        }
    }

    #[cfg(test)]
    pub fn new_with_base_url_and_tokens(
        http: reqwest::Client,
        tokens: TokenManager,
        base_url: impl Into<String>,
        dev_token: impl Into<String>,
        user_token: Option<String>,
    ) -> Self {
        Self {
            http,
            tokens,
            storefront: Arc::new(RwLock::new("us".to_string())),
            base_url: base_url.into(),
            dev_token_override: Some(dev_token.into()),
            user_token_override: user_token,
        }
    }

    pub fn has_user_token(&self) -> bool {
        if let Some(ref tok) = self.user_token_override {
            return !tok.trim().is_empty();
        }
        if self.dev_token_override.is_some() {
            return false;
        }
        Vault::get_secret(KEY_MEDIA_USER_TOKEN)
            .ok()
            .flatten()
            .is_some()
    }

    pub async fn get_storefront(&self) -> String {
        self.storefront.read().await.clone()
    }

    pub async fn refresh_storefront(&self) -> AppResult<String> {
        if !self.has_user_token() {
            return Ok(self.get_storefront().await);
        }
        let resp: Value = self.get_json("/v1/me/storefront", &[]).await?;
        if let Some(sf) = resp
            .get("data")
            .and_then(|d| d.as_array())
            .and_then(|arr| arr.first())
            .and_then(|item| item.get("id"))
            .and_then(|id| id.as_str())
        {
            let mut guard = self.storefront.write().await;
            *guard = sf.to_string();
            return Ok(sf.to_string());
        }
        Ok(self.get_storefront().await)
    }

    pub async fn get_json<T: DeserializeOwned>(
        &self,
        path_or_url: &str,
        query: &[(&str, &str)],
    ) -> AppResult<T> {
        self.request_json(Method::GET, path_or_url, query, None)
            .await
    }

    pub async fn post_json<T: DeserializeOwned>(
        &self,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<T> {
        self.request_json(Method::POST, path_or_url, query, body)
            .await
    }

    pub async fn put_json<T: DeserializeOwned>(
        &self,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<T> {
        self.request_json(Method::PUT, path_or_url, query, body)
            .await
    }

    pub async fn put_empty(
        &self,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<()> {
        let _: Value = self
            .request_json_allow_empty(Method::PUT, path_or_url, query, body)
            .await?;
        Ok(())
    }

    pub async fn patch_json<T: DeserializeOwned>(
        &self,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<T> {
        self.request_json(Method::PATCH, path_or_url, query, body)
            .await
    }

    pub async fn patch_empty(
        &self,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<()> {
        let _: Value = self
            .request_json_allow_empty(Method::PATCH, path_or_url, query, body)
            .await?;
        Ok(())
    }

    pub async fn delete_empty(&self, path_or_url: &str, query: &[(&str, &str)]) -> AppResult<()> {
        let _: Value = self
            .request_json_allow_empty(Method::DELETE, path_or_url, query, None)
            .await?;
        Ok(())
    }

    pub async fn post_empty(
        &self,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<()> {
        let _: Value = self
            .request_json_allow_empty(Method::POST, path_or_url, query, body)
            .await?;
        Ok(())
    }

    async fn request_json<T: DeserializeOwned>(
        &self,
        method: Method,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<T> {
        let text = self
            .send_with_retry(method, path_or_url, query, body)
            .await?;
        Ok(serde_json::from_str(&text)?)
    }

    async fn request_json_allow_empty(
        &self,
        method: Method,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<Value> {
        let text = self
            .send_with_retry(method, path_or_url, query, body)
            .await?;
        if text.trim().is_empty() {
            Ok(Value::Null)
        } else {
            Ok(serde_json::from_str(&text)?)
        }
    }

    async fn send_with_retry(
        &self,
        method: Method,
        path_or_url: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> AppResult<String> {
        let url = resolve_request_url(&self.base_url, path_or_url);
        let filtered_query = filter_duplicate_query_params(&url, query);

        let mut refreshed_jwt = false;
        let mut rate_attempt: u32 = 0;

        loop {
            let dev_tok_str = if let Some(ref override_tok) = self.dev_token_override {
                override_tok.clone()
            } else {
                self.tokens.get_developer_token(false).await?.token
            };
            let mut headers = HeaderMap::new();
            headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
            headers.insert(ORIGIN, HeaderValue::from_static("https://music.apple.com"));
            headers.insert(REFERER, HeaderValue::from_static("https://music.apple.com/"));
            headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

            let auth_val = HeaderValue::from_str(&format!("Bearer {dev_tok_str}"))
                .map_err(|e| AppError::Internal(e.to_string()))?;
            headers.insert(AUTHORIZATION, auth_val);

            let user_tok = if let Some(ref tok) = self.user_token_override {
                Some(tok.clone())
            } else if self.dev_token_override.is_some() {
                None
            } else {
                Vault::get_secret(KEY_MEDIA_USER_TOKEN).ok().flatten()
            };
            if let Some(mut_tok) = user_tok {
                if let Ok(hv) = HeaderValue::from_str(&mut_tok) {
                    headers.insert("Music-User-Token", hv);
                }
            }

            let mut req = self.http.request(method.clone(), &url).headers(headers);
            if !filtered_query.is_empty() {
                req = req.query(&filtered_query);
            }
            if let Some(ref b) = body {
                req = req.json(b);
            }

            debug!(method = %method, url = %url, "Sending Apple Music API request");
            let resp = req.send().await?;
            let status = resp.status();

            if status == StatusCode::UNAUTHORIZED && !refreshed_jwt && self.dev_token_override.is_none() {
                warn!("Received 401 from amp-api; refreshing public Developer JWT");
                refreshed_jwt = true;
                let _ = self.tokens.get_developer_token(true).await?;
                continue;
            }

            if status == StatusCode::TOO_MANY_REQUESTS && rate_attempt < 4 {
                let retry_after_secs = resp
                    .headers()
                    .get("Retry-After")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or_else(|| backoff_seconds(rate_attempt));
                rate_attempt += 1;
                warn!(
                    retry_after_secs,
                    attempt = rate_attempt,
                    "Rate limited (429) by amp-api; backing off"
                );
                tokio::time::sleep(Duration::from_secs(retry_after_secs.min(16))).await;
                continue;
            }

            let body_text = resp.text().await?;
            if !status.is_success() {
                if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                    return Err(AppError::Unauthorized(format!(
                        "Apple Music API returned {status}: {body_text}"
                    )));
                }
                return Err(AppError::Api {
                    status: status.as_u16(),
                    message: body_text,
                });
            }

            return Ok(body_text);
        }
    }
}

pub fn resolve_request_url(base_url: &str, path_or_url: &str) -> String {
    if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
        path_or_url.to_string()
    } else {
        format!(
            "{}/{}",
            base_url.trim_end_matches('/'),
            path_or_url.trim_start_matches('/')
        )
    }
}

fn decode_query_key(raw_key: &str) -> String {
    let plus_spaces = raw_key.replace('+', " ");
    urlencoding::decode(&plus_spaces)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| raw_key.to_string())
}

pub fn filter_duplicate_query_params<'a>(
    url: &str,
    query: &[(&'a str, &'a str)],
) -> Vec<(&'a str, &'a str)> {
    let before_frag = url.split('#').next().unwrap_or(url);
    let mut existing_keys = std::collections::HashSet::new();
    if let Some((_, qs)) = before_frag.split_once('?') {
        for pair in qs.split('&') {
            if pair.is_empty() {
                continue;
            }
            let raw_key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
            existing_keys.insert(decode_query_key(raw_key));
        }
    }

    let mut seen_incoming = std::collections::HashSet::new();
    query
        .iter()
        .copied()
        .filter(|(k, _)| {
            let decoded = decode_query_key(k);
            !existing_keys.contains(&decoded) && seen_incoming.insert(decoded)
        })
        .collect()
}

pub fn backoff_seconds(attempt: u32) -> u64 {
    2u64.saturating_pow(attempt).min(16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_backoff_caps_at_16_seconds() {
        assert_eq!(backoff_seconds(0), 1);
        assert_eq!(backoff_seconds(1), 2);
        assert_eq!(backoff_seconds(2), 4);
        assert_eq!(backoff_seconds(3), 8);
        assert_eq!(backoff_seconds(4), 16);
        assert_eq!(backoff_seconds(10), 16);
    }

    #[test]
    fn resolves_relative_and_absolute_urls() {
        assert_eq!(
            resolve_request_url("https://amp-api.music.apple.com", "/v1/me/library/playlists"),
            "https://amp-api.music.apple.com/v1/me/library/playlists"
        );
        assert_eq!(
            resolve_request_url("https://amp-api.music.apple.com/", "v1/me/library/playlists?offset=100"),
            "https://amp-api.music.apple.com/v1/me/library/playlists?offset=100"
        );
        assert_eq!(
            resolve_request_url("https://amp-api.music.apple.com", "http://127.0.0.1:9999/tracks"),
            "http://127.0.0.1:9999/tracks"
        );
    }

    #[test]
    fn deduplicates_percent_encoded_query_keys() {
        let url = "https://amp-api.music.apple.com/v1/me/library/playlists/p.1/tracks?offset=100&include%5Blibrary-songs%5D=catalog&limit=50";
        let filtered = filter_duplicate_query_params(
            url,
            &[
                ("limit", "100"),
                ("include[library-songs]", "catalog,artists,albums"),
                ("include[songs]", "artists,albums"),
            ],
        );
        assert_eq!(filtered, vec![("include[songs]", "artists,albums")]);
    }
}
