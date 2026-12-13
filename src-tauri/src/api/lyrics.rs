use crate::api::client::AppleMusicClient;
use crate::api::models::{ApiListResponse, LyricLine, LyricWord, ParsedLyrics};
use crate::error::{AppError, AppResult};
use quick_xml::events::Event;
use quick_xml::Reader;

pub async fn fetch_apple_lyrics(
    client: &AppleMusicClient,
    song_id: &str,
) -> AppResult<Option<ParsedLyrics>> {
    let sf = client.get_storefront().await;

    // 1. Try syllable-level TTML first
    if let Ok(resp) = client
        .get_json::<ApiListResponse>(
            &format!("/v1/catalog/{sf}/songs/{song_id}/syllable-lyrics"),
            &[],
        )
        .await
    {
        if let Some(ttml) = resp
            .data
            .first()
            .and_then(|r| r.attributes.get("ttml"))
            .and_then(|v| v.as_str())
        {
            if let Ok(parsed) = parse_ttml(ttml, true) {
                if !parsed.lines.is_empty() {
                    return Ok(Some(parsed));
                }
            }
        }
    }

    // 2. Fallback to line-level TTML
    if let Ok(resp) = client
        .get_json::<ApiListResponse>(&format!("/v1/catalog/{sf}/songs/{song_id}/lyrics"), &[])
        .await
    {
        if let Some(ttml) = resp
            .data
            .first()
            .and_then(|r| r.attributes.get("ttml"))
            .and_then(|v| v.as_str())
        {
            if let Ok(parsed) = parse_ttml(ttml, false) {
                if !parsed.lines.is_empty() {
                    return Ok(Some(parsed));
                }
            }
        }
    }

    Ok(None)
}

pub fn parse_ttml_time_ms(raw: &str) -> u64 {
    let s = raw.trim();
    if let Some(stripped) = s.strip_suffix('s') {
        if let Ok(secs) = stripped.parse::<f64>() {
            return (secs * 1000.0).round() as u64;
        }
    }

    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        1 => (parts[0].parse::<f64>().unwrap_or(0.0) * 1000.0).round() as u64,
        2 => {
            let mins = parts[0].parse::<f64>().unwrap_or(0.0);
            let secs = parts[1].parse::<f64>().unwrap_or(0.0);
            ((mins * 60.0 + secs) * 1000.0).round() as u64
        }
        3 => {
            let hrs = parts[0].parse::<f64>().unwrap_or(0.0);
            let mins = parts[1].parse::<f64>().unwrap_or(0.0);
            let secs = parts[2].parse::<f64>().unwrap_or(0.0);
            ((hrs * 3600.0 + mins * 60.0 + secs) * 1000.0).round() as u64
        }
        _ => 0,
    }
}

pub fn parse_ttml(xml: &str, expect_syllables: bool) -> AppResult<ParsedLyrics> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut lines: Vec<LyricLine> = Vec::new();
    let mut in_p = false;
    let mut in_span = false;
    let mut in_bg_span = false;
    let mut in_translation = false;

    let mut p_start_ms = 0u64;
    let mut p_end_ms = 0u64;
    let mut p_text = String::new();
    let mut p_words: Vec<LyricWord> = Vec::new();
    let mut p_bg = false;
    let mut p_translation = String::new();

    let mut span_start_ms = 0u64;
    let mut span_end_ms = 0u64;
    let mut span_text = String::new();

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let local = name.rsplit(':').next().unwrap_or(&name);
                match local {
                    "p" => {
                        in_p = true;
                        p_start_ms = 0;
                        p_end_ms = 0;
                        p_text.clear();
                        p_words.clear();
                        p_bg = false;
                        p_translation.clear();
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            match k.as_str() {
                                "begin" => p_start_ms = parse_ttml_time_ms(&v),
                                "end" => p_end_ms = parse_ttml_time_ms(&v),
                                "ttm:role" | "role" if v == "x-bg" => p_bg = true,
                                _ => {}
                            }
                        }
                    }
                    "span" if in_p => {
                        let mut role = String::new();
                        let mut b = 0u64;
                        let mut end = 0u64;
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            match k.as_str() {
                                "begin" => b = parse_ttml_time_ms(&v),
                                "end" => end = parse_ttml_time_ms(&v),
                                "ttm:role" | "role" => role = v,
                                _ => {}
                            }
                        }
                        if role == "x-bg" {
                            in_bg_span = true;
                        } else if role == "x-translation" {
                            in_translation = true;
                        } else {
                            in_span = true;
                            span_start_ms = b;
                            span_end_ms = end;
                            span_text.clear();
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                let txt = t.unescape().unwrap_or_default().to_string();
                if in_translation {
                    p_translation.push_str(&txt);
                } else if in_span {
                    span_text.push_str(&txt);
                } else if in_p {
                    p_text.push_str(&txt);
                    if let Some(last) = p_words.last_mut() {
                        let normalized = txt.replace(['\r', '\n', '\t'], " ");
                        if normalized.trim().is_empty() {
                            if !normalized.is_empty() && !last.text.ends_with(' ') {
                                last.text.push(' ');
                            }
                        } else {
                            last.text.push_str(&normalized);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let local = name.rsplit(':').next().unwrap_or(&name);
                match local {
                    "span" if in_translation => {
                        in_translation = false;
                    }
                    "span" if in_span => {
                        in_span = false;
                        if !span_text.is_empty() {
                            p_text.push_str(&span_text);
                            p_words.push(LyricWord {
                                text: span_text.clone(),
                                start_ms: span_start_ms,
                                end_ms: if span_end_ms > span_start_ms {
                                    span_end_ms
                                } else {
                                    p_end_ms
                                },
                            });
                        }
                        span_text.clear();
                    }
                    "span" if in_bg_span => {
                        in_bg_span = false;
                    }
                    "p" if in_p => {
                        in_p = false;
                        if let Some(last) = p_words.last_mut() {
                            let trimmed = last.text.trim_end().to_string();
                            last.text = trimmed;
                        }
                        let cleaned = p_text.trim().to_string();
                        if !cleaned.is_empty() {
                            let trans = p_translation.trim().to_string();
                            lines.push(LyricLine {
                                start_ms: p_start_ms,
                                end_ms: p_end_ms.max(p_start_ms),
                                text: cleaned,
                                words: p_words.clone(),
                                is_background: p_bg,
                                translation: if trans.is_empty() { None } else { Some(trans) },
                            });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(AppError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    let has_syllables = expect_syllables && lines.iter().any(|l| !l.words.is_empty());
    let source = if has_syllables {
        "apple_syllable"
    } else {
        "apple_line"
    };

    Ok(ParsedLyrics {
        source: source.to_string(),
        is_synced: lines.iter().any(|l| l.start_ms > 0 || l.end_ms > 0),
        is_syllable_synced: has_syllables,
        lines,
        plain_text: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apple_syllable_ttml_with_bg_and_translation() {
        let sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata">
  <body>
    <div>
      <p begin="00:12.340" end="00:15.800">
        <span begin="00:12.340" end="00:13.000">Hello </span>
        <span begin="00:13.000" end="00:14.200">world</span>
        <span ttm:role="x-translation">Xin chào thế giới</span>
      </p>
      <p begin="16.100s" end="18.000s" ttm:role="x-bg">(ooh yeah)</p>
    </div>
  </body>
</tt>"#;

        let parsed = parse_ttml(sample, true).expect("ttml should parse");
        assert!(parsed.is_synced);
        assert!(parsed.is_syllable_synced);
        assert_eq!(parsed.lines.len(), 2);
        assert_eq!(parsed.lines[0].start_ms, 12340);
        assert_eq!(parsed.lines[0].words.len(), 2);
        assert_eq!(parsed.lines[0].words[0].text, "Hello ");
        assert_eq!(
            parsed.lines[0].translation.as_deref(),
            Some("Xin chào thế giới")
        );
        assert!(parsed.lines[1].is_background);
        assert_eq!(parsed.lines[1].start_ms, 16100);
    }

    #[test]
    fn preserves_inter_span_spaces_and_joins_split_syllables() {
        let sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml">
  <body>
    <div>
      <p begin="00:01.000" end="00:03.000"><span begin="00:01.000" end="00:01.400">Young</span> <span begin="00:01.400" end="00:01.800">boy</span> <span begin="00:01.800" end="00:02.200">pas</span><span begin="00:02.200" end="00:02.800">sion</span></p>
    </div>
  </body>
</tt>"#;

        let parsed = parse_ttml(sample, true).expect("ttml should parse");
        assert_eq!(parsed.lines.len(), 1);
        let joined: String = parsed.lines[0]
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(joined, "Young boy passion");
    }
}
