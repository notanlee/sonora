use crate::models::{CachedTrack, PlayParams, QueueTrack, Relationship, Resource};
use serde_json::json;
use std::collections::HashMap;

pub fn format_artwork_url(url: Option<&str>, width: u32, height: u32) -> String {
    let Some(raw) = url else {
        return String::new();
    };
    if raw.starts_with("data:") {
        return raw.to_string();
    }
    raw.replace("{w}", &width.to_string())
        .replace("{h}", &height.to_string())
        .replace("{f}", "jpg")
}

pub fn format_logo_artwork_url(url: Option<&str>, width: u32, height: u32) -> String {
    let Some(raw) = url else {
        return String::new();
    };
    if raw.starts_with("data:") {
        return raw.to_string();
    }
    let replaced = raw
        .replace("{w}", &width.to_string())
        .replace("{h}", &height.to_string())
        .replace("{f}", "png");
    if let Some((base, q)) = replaced.split_once('?') {
        if base.to_ascii_lowercase().ends_with(".jpg") {
            let prefix = &base[..base.len() - 4];
            return format!("{prefix}.png?{q}");
        }
        return replaced;
    }
    if replaced.to_ascii_lowercase().ends_with(".jpg") {
        let prefix = &replaced[..replaced.len() - 4];
        return format!("{prefix}.png");
    }
    replaced
}

fn is_dark_hex_color(hex: Option<&str>) -> bool {
    let Some(hex) = hex else { return false };
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return false;
    }
    let Ok(r) = u8::from_str_radix(&clean[0..2], 16) else {
        return false;
    };
    let Ok(g) = u8::from_str_radix(&clean[2..4], 16) else {
        return false;
    };
    let Ok(b) = u8::from_str_radix(&clean[4..6], 16) else {
        return false;
    };
    0.299 * (r as f64) + 0.587 * (g as f64) + 0.114 * (b as f64) < 110.0
}

#[derive(Debug, Clone, Default)]
pub struct ArtistHeroMedia {
    pub image_url: String,
    pub avatar_url: String,
    pub video_url: Option<String>,
    pub is_wide_banner: bool,
    pub logo_url: Option<String>,
    pub invert_logo: bool,
    pub is_white_logo: bool,
}

pub fn extract_animated_video_url(resource: &Resource) -> Option<String> {
    let ev = resource.attributes.get("editorialVideo")?.as_object()?;
    for key in [
        "motionDetailSquare",
        "motionSquareVideo1x1",
        "motionDetailTall",
        "motionTallVideo3x4",
    ] {
        if let Some(v) = ev.get(key).and_then(|o| o.get("video")).and_then(|v| v.as_str()) {
            return Some(v.to_string());
        }
    }
    None
}

pub fn extract_artist_hero_media(artist: &Resource) -> ArtistHeroMedia {
    let attrs = &artist.attributes;
    let ea = attrs.get("editorialArtwork").and_then(|v| v.as_object());
    let ev = attrs.get("editorialVideo").and_then(|v| v.as_object());

    let ev_video = |key: &str| -> Option<String> {
        ev.and_then(|m| m.get(key))
            .and_then(|v| v.get("video"))
            .and_then(|s| s.as_str())
            .map(ToString::to_string)
    };
    let ev_preview = |key: &str| -> Option<&str> {
        ev.and_then(|m| m.get(key))
            .and_then(|v| v.get("previewFrame"))
            .and_then(|p| p.get("url"))
            .and_then(|u| u.as_str())
    };
    let ea_url = |key: &str| -> Option<&str> {
        ea.and_then(|m| m.get(key))
            .and_then(|a| a.get("url"))
            .and_then(|u| u.as_str())
    };

    let fallback_video = ev.and_then(|m| {
        m.values()
            .find_map(|v| v.get("video").and_then(|s| s.as_str()).map(ToString::to_string))
    });

    let video_url = ev_video("motionArtistWide16x9")
        .or_else(|| ev_video("motionArtistFullscreen16x9"))
        .or_else(|| ev_video("motionArtistSquare1x1"))
        .or_else(|| ev_video("motionDetailSquare"))
        .or_else(|| ev_video("motionSquareVideo1x1"))
        .or_else(|| ev_video("motionDetailTall"))
        .or_else(|| ev_video("motionTallVideo3x4"))
        .or(fallback_video);

    let raw_wide_img = ea_url("subscriptionHero")
        .or_else(|| ea_url("bannerUber"))
        .or_else(|| ea_url("storeFlowcase"))
        .or_else(|| ea_url("centeredFullscreenBackground"))
        .or_else(|| ev_preview("motionArtistWide16x9"))
        .or_else(|| ev_preview("motionArtistFullscreen16x9"));

    let raw_avatar = attrs
        .get("artwork")
        .and_then(|a| a.get("url"))
        .and_then(|u| u.as_str())
        .or_else(|| ev_preview("motionArtistSquare1x1"))
        .or_else(|| ev_preview("motionDetailSquare"))
        .or_else(|| ev_preview("motionDetailTall"))
        .or_else(|| ev_preview("motionTallVideo3x4"));

    let formatted_avatar = raw_avatar
        .map(|u| format_artwork_url(Some(u), 600, 600))
        .unwrap_or_default();
    let image_url = raw_wide_img
        .map(|u| format_artwork_url(Some(u), 1600, 900))
        .unwrap_or_else(|| formatted_avatar.clone());
    let avatar_url = if formatted_avatar.is_empty() {
        image_url.clone()
    } else {
        formatted_avatar
    };

    let is_wide_banner = raw_wide_img.is_some()
        || ev_video("motionArtistWide16x9").is_some()
        || ev_video("motionArtistFullscreen16x9").is_some();

    let white_logo = ea.and_then(|m| m.get("musicContentWhiteLogoTrimmed"));
    let color_logo = ea.and_then(|m| m.get("musicContentColorLogoTrimmed"));
    let centered_logo = ea.and_then(|m| m.get("centeredFullscreenBackgroundLogo"));
    let chosen_logo = white_logo.or(color_logo).or(centered_logo);

    let logo_url = chosen_logo
        .and_then(|l| l.get("url"))
        .and_then(|u| u.as_str())
        .map(|u| format_logo_artwork_url(Some(u), 960, 420));
    let is_white_logo = white_logo.is_some();
    let invert_logo = white_logo.is_none()
        && is_dark_hex_color(
            chosen_logo
                .and_then(|l| l.get("textColor1"))
                .and_then(|s| s.as_str()),
        );

    ArtistHeroMedia {
        image_url,
        avatar_url,
        video_url,
        is_wide_banner,
        logo_url,
        invert_logo,
        is_white_logo,
    }
}

pub fn resource_to_queue_track(res: &Resource) -> QueueTrack {
    let attrs = &res.attributes;
    let play_params: Option<PlayParams> = attrs
        .get("playParams")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let catalog_rel = res.relationships.get("catalog").and_then(|r| r.data.first());
    let catalog_rel_id = catalog_rel.map(|r| r.id.clone());
    let catalog_id = play_params
        .as_ref()
        .and_then(|p| p.catalog_id.clone())
        .or(catalog_rel_id)
        .or_else(|| {
            if !res.id.starts_with("i.") {
                Some(res.id.clone())
            } else {
                None
            }
        });

    let album_id = catalog_rel
        .and_then(|c| c.relationships.get("albums"))
        .and_then(|r| r.data.first())
        .map(|d| d.id.clone())
        .or_else(|| {
            res.relationships
                .get("albums")
                .and_then(|r| r.data.first())
                .map(|d| d.id.clone())
        });

    let artist_id = catalog_rel
        .and_then(|c| c.relationships.get("artists"))
        .and_then(|r| r.data.first())
        .map(|d| d.id.clone())
        .or_else(|| {
            res.relationships
                .get("artists")
                .and_then(|r| r.data.first())
                .map(|d| d.id.clone())
        });

    let audio_traits: Vec<String> = attrs
        .get("audioTraits")
        .or_else(|| attrs.get("audioVariants"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let title = attrs
        .get("name")
        .or_else(|| attrs.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown Track")
        .to_string();
    let artist = attrs
        .get("artistName")
        .or_else(|| attrs.get("curatorName"))
        .and_then(|v| v.as_str())
        .unwrap_or("Apple Music")
        .to_string();
    let album = attrs
        .get("albumName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let artwork_url = format_artwork_url(
        attrs
            .get("artwork")
            .and_then(|a| a.get("url"))
            .and_then(|u| u.as_str()),
        600,
        600,
    );
    let duration_ms = attrs
        .get("durationInMillis")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let is_explicit = attrs
        .get("contentRating")
        .and_then(|v| v.as_str())
        == Some("explicit");
    let kind = play_params
        .as_ref()
        .map(|p| p.kind.clone())
        .or_else(|| Some(res.resource_type.clone()));

    QueueTrack {
        id: res.id.clone(),
        catalog_id,
        title,
        artist,
        album,
        album_id,
        artist_id,
        artwork_url,
        animated_video_url: extract_animated_video_url(res),
        duration_ms,
        is_explicit,
        audio_traits,
        play_params,
        kind,
    }
}

pub fn cached_track_to_queue_track(t: &CachedTrack) -> QueueTrack {
    let play_params: Option<PlayParams> = t
        .play_params_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok());
    QueueTrack {
        id: t.id.clone(),
        catalog_id: t.catalog_id.clone(),
        title: t.name.clone(),
        artist: t.artist_name.clone(),
        album: t.album_name.clone(),
        album_id: t.album_id.clone(),
        artist_id: t.artist_id.clone(),
        artwork_url: format_artwork_url(t.artwork_url.as_deref(), 600, 600),
        animated_video_url: None,
        duration_ms: t.duration_ms,
        is_explicit: t.is_explicit,
        audio_traits: t.audio_variants.clone(),
        play_params,
        kind: Some("song".into()),
    }
}

pub fn track_to_apple_ref(track: &QueueTrack) -> (String, String) {
    let is_video = matches!(
        track.kind.as_deref(),
        Some("music-videos" | "library-music-videos" | "musicVideo")
    );
    if let Some(ref cid) = track.catalog_id {
        let trimmed = cid.trim();
        if !trimmed.is_empty() {
            return (
                trimmed.to_string(),
                if is_video { "music-videos" } else { "songs" }.to_string(),
            );
        }
    }
    if track.id.starts_with("i.") {
        return (
            track.id.clone(),
            if is_video {
                "library-music-videos"
            } else {
                "library-songs"
            }
            .to_string(),
        );
    }
    if let Some(ref k) = track.kind {
        if k == "library-songs" || k == "library-music-videos" {
            return (track.id.clone(), k.clone());
        }
    }
    (
        track.id.clone(),
        if is_video { "music-videos" } else { "songs" }.to_string(),
    )
}

pub fn queue_track_to_apple_resource(track: &QueueTrack) -> Resource {
    let (_, ref_type) = track_to_apple_ref(track);
    let is_library = track.id.starts_with("i.") || ref_type.starts_with("library-");
    let is_video = ref_type.contains("video");
    let resource_type = match track.kind.as_deref() {
        Some(k @ ("library-songs" | "songs" | "music-videos" | "library-music-videos")) => {
            k.to_string()
        }
        _ if is_library => {
            if is_video {
                "library-music-videos".to_string()
            } else {
                "library-songs".to_string()
            }
        }
        _ => ref_type,
    };

    let mut attrs = HashMap::new();
    attrs.insert("name".into(), json!(track.title));
    attrs.insert("artistName".into(), json!(track.artist));
    attrs.insert("albumName".into(), json!(track.album));
    attrs.insert("durationInMillis".into(), json!(track.duration_ms));
    if !track.artwork_url.is_empty() {
        attrs.insert("artwork".into(), json!({ "url": track.artwork_url }));
    }
    if track.is_explicit {
        attrs.insert("contentRating".into(), json!("explicit"));
    }
    attrs.insert("audioTraits".into(), json!(track.audio_traits));
    if let Some(ref pp) = track.play_params {
        attrs.insert("playParams".into(), json!(pp));
    } else {
        let mut pp = serde_json::Map::new();
        pp.insert("id".into(), json!(track.id));
        pp.insert("kind".into(), json!(if is_video { "musicVideo" } else { "song" }));
        if let Some(ref cid) = track.catalog_id {
            pp.insert("catalogId".into(), json!(cid));
        }
        if is_library {
            pp.insert("isLibrary".into(), json!(true));
        }
        attrs.insert("playParams".into(), serde_json::Value::Object(pp));
    }

    let mut relationships = HashMap::new();
    if let Some(ref artist_id) = track.artist_id {
        let mut a_attrs = HashMap::new();
        a_attrs.insert("name".into(), json!(track.artist));
        relationships.insert(
            "artists".into(),
            Relationship {
                href: None,
                next: None,
                data: vec![Resource {
                    id: artist_id.clone(),
                    resource_type: if artist_id.starts_with("r.") {
                        "library-artists".into()
                    } else {
                        "artists".into()
                    },
                    href: None,
                    attributes: a_attrs,
                    relationships: HashMap::new(),
                    views: HashMap::new(),
                    meta: HashMap::new(),
                }],
                attributes: HashMap::new(),
                meta: HashMap::new(),
            },
        );
    }
    if let Some(ref album_id) = track.album_id {
        let mut al_attrs = HashMap::new();
        al_attrs.insert("name".into(), json!(track.album));
        relationships.insert(
            "albums".into(),
            Relationship {
                href: None,
                next: None,
                data: vec![Resource {
                    id: album_id.clone(),
                    resource_type: if album_id.starts_with("l.") {
                        "library-albums".into()
                    } else {
                        "albums".into()
                    },
                    href: None,
                    attributes: al_attrs,
                    relationships: HashMap::new(),
                    views: HashMap::new(),
                    meta: HashMap::new(),
                }],
                attributes: HashMap::new(),
                meta: HashMap::new(),
            },
        );
    }
    if let Some(ref cid) = track.catalog_id {
        if cid != &track.id {
            let mut c_attrs = HashMap::new();
            c_attrs.insert("name".into(), json!(track.title));
            c_attrs.insert("artistName".into(), json!(track.artist));
            c_attrs.insert("albumName".into(), json!(track.album));
            c_attrs.insert("durationInMillis".into(), json!(track.duration_ms));
            relationships.insert(
                "catalog".into(),
                Relationship {
                    href: None,
                    next: None,
                    data: vec![Resource {
                        id: cid.clone(),
                        resource_type: if is_video {
                            "music-videos".into()
                        } else {
                            "songs".into()
                        },
                        href: None,
                        attributes: c_attrs,
                        relationships: HashMap::new(),
                        views: HashMap::new(),
                        meta: HashMap::new(),
                    }],
                    attributes: HashMap::new(),
                    meta: HashMap::new(),
                },
            );
        }
    }

    Resource {
        id: track.id.clone(),
        resource_type,
        href: None,
        attributes: attrs,
        relationships,
        views: HashMap::new(),
        meta: HashMap::new(),
    }
}
