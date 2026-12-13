use crate::api::models::{LyricLine, ParsedLyrics};
use crate::error::AppResult;
use regex::Regex;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibResponse {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

pub async fn fetch_lrclib_lyrics(
    http: &reqwest::Client,
    track_name: &str,
    artist_name: &str,
    album_name: Option<&str>,
    duration_secs: Option<u64>,
) -> AppResult<Option<ParsedLyrics>> {
    let mut query: Vec<(&str, String)> = vec![
        ("track_name", track_name.to_string()),
        ("artist_name", artist_name.to_string()),
    ];
    if let Some(alb) = album_name {
        if !alb.trim().is_empty() {
            query.push(("album_name", alb.to_string()));
        }
    }
    if let Some(dur) = duration_secs {
        if dur > 0 {
            query.push(("duration", dur.to_string()));
        }
    }

    let resp = http
        .get("https://lrclib.net/api/get")
        .header("User-Agent", "Sonora/0.1.0 (https://github.com/sonora)")
        .query(&query)
        .send()
        .await?;

    if !resp.status().is_success() {
        return Ok(None);
    }

    let data: LrclibResponse = resp.json().await?;
    if let Some(synced) = data.synced_lyrics {
        let lines = parse_lrc(&synced);
        if !lines.is_empty() {
            return Ok(Some(ParsedLyrics {
                source: "lrclib_synced".into(),
                is_synced: true,
                is_syllable_synced: false,
                lines,
                plain_text: data.plain_lyrics,
            }));
        }
    }

    if let Some(plain) = data.plain_lyrics {
        if !plain.trim().is_empty() {
            let lines = plain
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| LyricLine {
                    start_ms: 0,
                    end_ms: 0,
                    text: l.trim().to_string(),
                    words: Vec::new(),
                    is_background: false,
                    translation: None,
                })
                .collect();
            return Ok(Some(ParsedLyrics {
                source: "lrclib_plain".into(),
                is_synced: false,
                is_syllable_synced: false,
                lines,
                plain_text: Some(plain),
            }));
        }
    }

    Ok(None)
}

pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let Ok(re) = Regex::new(r"\[(\d{1,3}):(\d{2})(?:\.(\d{1,3}))?\](.*)") else {
        return Vec::new();
    };
    let mut parsed: Vec<(u64, String)> = Vec::new();
    for line in lrc.lines() {
        if let Some(caps) = re.captures(line.trim()) {
            let mins: u64 = caps[1].parse().unwrap_or(0);
            let secs: u64 = caps[2].parse().unwrap_or(0);
            let frac_str = caps.get(3).map(|m| m.as_str()).unwrap_or("0");
            let ms: u64 = match frac_str.len() {
                1 => frac_str.parse::<u64>().unwrap_or(0) * 100,
                2 => frac_str.parse::<u64>().unwrap_or(0) * 10,
                _ => frac_str[..3.min(frac_str.len())].parse::<u64>().unwrap_or(0),
            };
            let start_ms = mins * 60_000 + secs * 1000 + ms;
            let text = caps[4].trim().to_string();
            if !text.is_empty() {
                parsed.push((start_ms, text));
            }
        }
    }

    let mut lines = Vec::with_capacity(parsed.len());
    for i in 0..parsed.len() {
        let end_ms = if i + 1 < parsed.len() {
            parsed[i + 1].0
        } else {
            parsed[i].0 + 4000
        };
        lines.push(LyricLine {
            start_ms: parsed[i].0,
            end_ms,
            text: parsed[i].1.clone(),
            words: Vec::new(),
            is_background: false,
            translation: None,
        });
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_timestamps() {
        let sample = "[00:05.25] First line\n[00:10.500] Second line";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start_ms, 5250);
        assert_eq!(lines[0].end_ms, 10500);
        assert_eq!(lines[0].text, "First line");
        assert_eq!(lines[1].start_ms, 10500);
    }
}
