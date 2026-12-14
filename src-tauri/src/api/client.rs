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
}

impl AppleMusicClient {
    pub fn new(http: reqwest::Client, tokens: TokenManager) -> Self {
        Self {
            http,
            tokens,
            storefront: Arc::new(RwLock::new("us".to_string())),
        }
    }

    pub fn has_user_token(&self) -> bool {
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
        let url = if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
            path_or_url.to_string()
        } else {
            format!("{AMP_API_BASE}{path_or_url}")
        };

        let mut refreshed_jwt = false;
        let mut rate_attempt: u32 = 0;

        loop {
            let dev_tok = self.tokens.get_developer_token(false).await?;
            let mut headers = HeaderMap::new();
            headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
            headers.insert(ORIGIN, HeaderValue::from_static("https://music.apple.com"));
            headers.insert(REFERER, HeaderValue::from_static("https://music.apple.com/"));
            headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

            let auth_val = HeaderValue::from_str(&format!("Bearer {}", dev_tok.token))
                .map_err(|e| AppError::Internal(e.to_string()))?;
            headers.insert(AUTHORIZATION, auth_val);

            if let Ok(Some(mut_tok)) = Vault::get_secret(KEY_MEDIA_USER_TOKEN) {
                if let Ok(hv) = HeaderValue::from_str(&mut_tok) {
                    headers.insert("Music-User-Token", hv);
                }
            }

            let mut req = self.http.request(method.clone(), &url).headers(headers);
            if !query.is_empty() {
                req = req.query(query);
            }
            if let Some(ref b) = body {
                req = req.json(b);
            }

            debug!(method = %method, url = %url, "Sending Apple Music API request");
            let resp = req.send().await?;
            let status = resp.status();

            if status == StatusCode::UNAUTHORIZED && !refreshed_jwt {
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
}
