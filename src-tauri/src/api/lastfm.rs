use crate::auth::vault::{
    Vault, KEY_LASTFM_API_KEY, KEY_LASTFM_API_SECRET, KEY_LASTFM_SESSION_KEY,
};
use crate::error::{AppError, AppResult};
use serde_json::Value;
use std::collections::BTreeMap;

const LASTFM_ENDPOINT: &str = "https://ws.audioscrobbler.com/2.0/";

pub fn compute_api_sig(params: &BTreeMap<String, String>, secret: &str) -> String {
    let mut raw = String::new();
    for (k, v) in params {
        if k == "format" || k == "callback" {
            continue;
        }
        raw.push_str(k);
        raw.push_str(v);
    }
    raw.push_str(secret);
    format!("{:x}", md5::compute(raw.as_bytes()))
}

pub async fn get_auth_token(http: &reqwest::Client) -> AppResult<(String, String)> {
    let api_key = Vault::get_secret(KEY_LASTFM_API_KEY)?
        .ok_or_else(|| AppError::Vault("Last.fm API Key is not configured in Settings".into()))?;
    let api_secret = Vault::get_secret(KEY_LASTFM_API_SECRET)?.ok_or_else(|| {
        AppError::Vault("Last.fm API Secret is not configured in Settings".into())
    })?;

    let mut params = BTreeMap::new();
    params.insert("method".into(), "auth.getToken".into());
    params.insert("api_key".into(), api_key.clone());
    let sig = compute_api_sig(&params, &api_secret);

    let resp: Value = http
        .get(LASTFM_ENDPOINT)
        .query(&[
            ("method", "auth.getToken"),
            ("api_key", &api_key),
            ("api_sig", &sig),
            ("format", "json"),
        ])
        .send()
        .await?
        .json()
        .await?;

    let token = resp
        .get("token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Internal(format!("Last.fm auth.getToken failed: {resp}")))?
        .to_string();

    let auth_url = format!("https://www.last.fm/api/auth/?api_key={api_key}&token={token}");
    Ok((token, auth_url))
}

pub async fn complete_auth_session(http: &reqwest::Client, token: &str) -> AppResult<String> {
    let api_key = Vault::get_secret(KEY_LASTFM_API_KEY)?
        .ok_or_else(|| AppError::Vault("Last.fm API Key is not configured".into()))?;
    let api_secret = Vault::get_secret(KEY_LASTFM_API_SECRET)?
        .ok_or_else(|| AppError::Vault("Last.fm API Secret is not configured".into()))?;

    let mut params = BTreeMap::new();
    params.insert("method".into(), "auth.getSession".into());
    params.insert("api_key".into(), api_key.clone());
    params.insert("token".into(), token.to_string());
    let sig = compute_api_sig(&params, &api_secret);

    let resp: Value = http
        .get(LASTFM_ENDPOINT)
        .query(&[
            ("method", "auth.getSession"),
            ("api_key", &api_key),
            ("token", token),
            ("api_sig", &sig),
            ("format", "json"),
        ])
        .send()
        .await?
        .json()
        .await?;

    let session_key = resp
        .get("session")
        .and_then(|s| s.get("key"))
        .and_then(|k| k.as_str())
        .ok_or_else(|| AppError::Internal(format!("Last.fm auth.getSession failed: {resp}")))?
        .to_string();

    let username = resp
        .get("session")
        .and_then(|s| s.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("connected")
        .to_string();

    Vault::set_secret(KEY_LASTFM_SESSION_KEY, &session_key)?;
    Ok(username)
}

pub async fn update_now_playing(
    http: &reqwest::Client,
    track: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: Option<u64>,
) -> AppResult<()> {
    let Some(api_key) = Vault::get_secret(KEY_LASTFM_API_KEY)? else {
        return Ok(());
    };
    let Some(api_secret) = Vault::get_secret(KEY_LASTFM_API_SECRET)? else {
        return Ok(());
    };
    let Some(sk) = Vault::get_secret(KEY_LASTFM_SESSION_KEY)? else {
        return Ok(());
    };

    let mut params = BTreeMap::new();
    params.insert("method".into(), "track.updateNowPlaying".into());
    params.insert("api_key".into(), api_key);
    params.insert("sk".into(), sk);
    params.insert("track".into(), track.to_string());
    params.insert("artist".into(), artist.to_string());
    if let Some(a) = album {
        if !a.trim().is_empty() {
            params.insert("album".into(), a.to_string());
        }
    }
    if let Some(d) = duration_secs {
        if d > 0 {
            params.insert("duration".into(), d.to_string());
        }
    }

    let sig = compute_api_sig(&params, &api_secret);
    params.insert("api_sig".into(), sig);
    params.insert("format".into(), "json".into());

    let _ = http.post(LASTFM_ENDPOINT).form(&params).send().await?;
    Ok(())
}

pub async fn scrobble_track(
    http: &reqwest::Client,
    track: &str,
    artist: &str,
    album: Option<&str>,
    timestamp_unix: i64,
) -> AppResult<()> {
    let Some(api_key) = Vault::get_secret(KEY_LASTFM_API_KEY)? else {
        return Ok(());
    };
    let Some(api_secret) = Vault::get_secret(KEY_LASTFM_API_SECRET)? else {
        return Ok(());
    };
    let Some(sk) = Vault::get_secret(KEY_LASTFM_SESSION_KEY)? else {
        return Ok(());
    };

    let mut params = BTreeMap::new();
    params.insert("method".into(), "track.scrobble".into());
    params.insert("api_key".into(), api_key);
    params.insert("sk".into(), sk);
    params.insert("track".into(), track.to_string());
    params.insert("artist".into(), artist.to_string());
    params.insert("timestamp".into(), timestamp_unix.to_string());
    if let Some(a) = album {
        if !a.trim().is_empty() {
            params.insert("album".into(), a.to_string());
        }
    }

    let sig = compute_api_sig(&params, &api_secret);
    params.insert("api_sig".into(), sig);
    params.insert("format".into(), "json".into());

    let resp = http.post(LASTFM_ENDPOINT).form(&params).send().await?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Api {
            status,
            message: format!("Last.fm scrobble failed: {text}"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_standard_lastfm_md5_signature() {
        let mut params = BTreeMap::new();
        params.insert("api_key".into(), "KEY123".into());
        params.insert("method".into(), "auth.getToken".into());
        params.insert("format".into(), "json".into()); // excluded per spec
        let sig = compute_api_sig(&params, "SECRET456");
        // Expected: md5("api_keyKEY123methodauth.getTokenSECRET456")
        let expected = format!(
            "{:x}",
            md5::compute(b"api_keyKEY123methodauth.getTokenSECRET456")
        );
        assert_eq!(sig, expected);
    }
}
