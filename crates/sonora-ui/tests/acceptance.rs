use egui::{Color32, Context};
use image::image_dimensions;
use serde_json::json;
use sonora_core::api::client::AppleMusicClient;
use sonora_core::auth::jwt_extractor::TokenManager;
use sonora_core::cache::db::CacheDb;
use sonora_core::models::{AppRoute, Resource};
use sonora_core::theme::adaptive::Rgb;
use sonora_platform::{DiscordRpcClient, SmtcController};
use sonora_ui::textures::{
    ExtractedHue, TextureCache, MAX_ACTIVE_TEXTURES, MAX_TEXTURE_CACHE_BYTES,
};
use sonora_ui::theme::{ease_in_out_apple, ease_out_apple, lerp_color, scale_alpha};
use sonora_ui::{AppController, AppControllerDeps};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/sonora-ui should live two levels under workspace root")
        .to_path_buf()
}

struct TestControllerGuard {
    ctrl: AppController,
    db_path: PathBuf,
    _rt: tokio::runtime::Runtime,
}

impl Drop for TestControllerGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.db_path);
    }
}

fn new_test_controller() -> TestControllerGuard {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let http = reqwest::Client::new();
    let tokens = TokenManager::new(http.clone());
    let api = AppleMusicClient::new(http.clone(), tokens.clone());
    let db_path = std::env::temp_dir().join(format!(
        "sonora_acceptance_{}.db",
        uuid::Uuid::new_v4()
    ));
    let db = Arc::new(CacheDb::open_path(&db_path).expect("open temp cache db"));
    let ctrl = AppController::new(AppControllerDeps {
        http,
        tokens,
        api,
        db,
        tokio: rt.handle().clone(),
        drm: None,
        smtc: SmtcController::noop(),
        smtc_rx: None,
        discord: DiscordRpcClient::spawn(),
    });
    TestControllerGuard {
        ctrl,
        db_path,
        _rt: rt,
    }
}

fn resource_attr(res: &Resource, key: &str) -> String {
    res.attributes
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn resource_artwork_url(res: &Resource) -> String {
    res.attributes
        .get("artwork")
        .and_then(|a| a.get("url"))
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string()
}

fn make_album(id: &str, name: &str, artist: &str) -> Resource {
    let mut attrs = HashMap::new();
    attrs.insert("name".into(), json!(name));
    attrs.insert("artistName".into(), json!(artist));
    Resource {
        id: id.into(),
        resource_type: "library-albums".into(),
        href: None,
        attributes: attrs,
        relationships: HashMap::new(),
        views: HashMap::new(),
        meta: HashMap::new(),
    }
}

// ============================================================================
// R1a: TextureCache & library-albums non-thrashing acceptance tests
// ============================================================================

#[test]
fn r1a_texture_cache_holds_28_plus_192px_cards_with_zero_eviction_churn() {
    assert_eq!(MAX_ACTIVE_TEXTURES, 64);
    assert_eq!(MAX_TEXTURE_CACHE_BYTES, 10 * 1024 * 1024);

    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let ctx = Context::default();
    let mut cache = TextureCache::new(reqwest::Client::new(), rt.handle().clone(), 512);

    let hue = ExtractedHue {
        primary: Rgb::new(250, 45, 72),
        secondary: Rgb::new(40, 40, 48),
        lower_third: Rgb::new(24, 24, 28),
        temperature: 0.25,
    };
    let card_count = 32usize; // >= 28 visible album cards
    let rgba_192 = vec![200u8; 192 * 192 * 4];
    let keys: Vec<String> = (0..card_count)
        .map(|i| format!("data:image/png;base64,card-{i:02}"))
        .collect();

    for key in &keys {
        cache.insert_rgba_texture(&ctx, key.clone(), 192, 192, &rgba_192, hue);
    }

    assert_eq!(cache.active_count(), card_count);
    assert!(cache.active_count() <= MAX_ACTIVE_TEXTURES);
    assert_eq!(cache.total_bytes(), card_count * 192 * 192 * 4);
    assert!(cache.total_bytes() <= MAX_TEXTURE_CACHE_BYTES);

    // Re-requesting all 32 cards across repeated frames must hit cache immediately with zero evictions.
    for _frame in 0..5 {
        for key in &keys {
            assert!(
                cache.get_or_request(&ctx, key, 192).is_some(),
                "expected cache hit without eviction for {key}"
            );
        }
        assert_eq!(cache.active_count(), card_count);
    }
}

#[test]
fn r1a_showcase_library_albums_decodes_all_cards_and_sorts_deterministically() {
    let mut guard = new_test_controller();
    let ctrl = &mut guard.ctrl;

    ctrl.apply_showcase_scene("library-albums");
    assert!(ctrl.showcase_mode);
    assert_eq!(ctrl.route, AppRoute::LibraryAlbums);
    assert!(
        ctrl.library_albums.len() >= 24,
        "expected >= 24 showcase albums, got {}",
        ctrl.library_albums.len()
    );

    let urls: Vec<String> = ctrl
        .library_albums
        .iter()
        .map(resource_artwork_url)
        .collect();
    let unique_urls: HashSet<&str> = urls.iter().map(String::as_str).collect();
    assert_eq!(
        unique_urls.len(),
        urls.len(),
        "every showcase album must have a distinct artwork URL"
    );
    for url in &urls {
        assert!(
            url.starts_with("data:image/png;base64,"),
            "expected embedded PNG data URL, got {url}"
        );
    }

    // Decode every showcase album card asynchronously via TextureCache::get_or_request + poll_uploads
    // and verify zero eviction churn across subsequent frames.
    let ctx = Context::default();
    let mut cache = TextureCache::new(ctrl.http.clone(), ctrl.tokio.clone(), 512);
    for url in &urls {
        assert!(cache.get_or_request(&ctx, url, 192).is_none());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while cache.active_count() < urls.len() && Instant::now() < deadline {
        let _ = cache.poll_uploads(&ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        cache.active_count(),
        urls.len(),
        "all showcase album artworks should decode and stay resident without eviction"
    );
    assert!(cache.total_bytes() <= MAX_TEXTURE_CACHE_BYTES);
    for url in &urls {
        assert!(cache.get_or_request(&ctx, url, 192).is_some());
    }
    assert_eq!(cache.active_count(), urls.len());

    // Repeated get_sorted_library_albums() calls must produce identical ordering.
    ctrl.library_album_sort_artist = false;
    let first_title_ids: Vec<String> = ctrl
        .get_sorted_library_albums()
        .iter()
        .map(|a| a.id.clone())
        .collect();
    let second_title_ids: Vec<String> = ctrl
        .get_sorted_library_albums()
        .iter()
        .map(|a| a.id.clone())
        .collect();
    assert_eq!(first_title_ids, second_title_ids);
    assert_eq!(first_title_ids.len(), urls.len());

    // Verify artist sort toggle produces deterministic ordering as well.
    ctrl.library_album_sort_artist = true;
    let first_artist_ids: Vec<String> = ctrl
        .get_sorted_library_albums()
        .iter()
        .map(|a| a.id.clone())
        .collect();
    let second_artist_ids: Vec<String> = ctrl
        .get_sorted_library_albums()
        .iter()
        .map(|a| a.id.clone())
        .collect();
    assert_eq!(first_artist_ids, second_artist_ids);
    assert_eq!(first_artist_ids.len(), urls.len());

    // ensure_route_data() in showcase mode must not panic or lose seeded albums across route transitions.
    let expected_len = ctrl.library_albums.len();
    for route in [
        AppRoute::Home,
        AppRoute::LibraryRecent,
        AppRoute::LibraryAlbums,
    ] {
        ctrl.route = route;
        ctrl.ensure_route_data();
        assert_eq!(ctrl.library_albums.len(), expected_len);
    }

    // Explicit case-insensitive + ID tie-breaker check.
    ctrl.library_album_sort_artist = false;
    ctrl.library_albums = vec![
        make_album("id-b", "alpha", "Artist Z"),
        make_album("id-a", "Alpha", "Artist A"),
        make_album("id-c", "beta", "Artist B"),
    ];
    ctrl.mark_library_albums_dirty();
    let sorted_ids: Vec<String> = ctrl
        .get_sorted_library_albums()
        .iter()
        .map(|a| format!("{}:{}", resource_attr(a, "name"), a.id))
        .collect();
    assert_eq!(
        sorted_ids,
        vec!["Alpha:id-a", "alpha:id-b", "beta:id-c"]
    );
}

// ============================================================================
// R2: Apple-style motion primitives acceptance tests
// ============================================================================

#[test]
fn r2_apple_easing_curves_are_monotonic_and_clamped() {
    for (name, curve) in [
        ("ease_out_apple", ease_out_apple as fn(f32) -> f32),
        ("ease_in_out_apple", ease_in_out_apple as fn(f32) -> f32),
    ] {
        assert_eq!(curve(-1.0), 0.0, "{name} should clamp < 0 to 0.0");
        assert_eq!(curve(0.0), 0.0, "{name} should map 0.0 -> 0.0");
        assert_eq!(curve(1.0), 1.0, "{name} should map 1.0 -> 1.0");
        assert_eq!(curve(2.5), 1.0, "{name} should clamp > 1 to 1.0");

        let mut prev = 0.0f32;
        for step in 0..=100 {
            let t = step as f32 / 100.0;
            let val = curve(t);
            assert!(
                (0.0..=1.0).contains(&val),
                "{name}({t}) = {val} out of [0, 1]"
            );
            assert!(
                val >= prev,
                "{name} must be monotonic: {name}({t}) = {val} < prev {prev}"
            );
            prev = val;
        }
    }
}

#[test]
fn r2_lerp_color_and_scale_alpha_clamp_without_overflow_or_underflow() {
    let black_transparent = Color32::from_rgba_premultiplied(0, 0, 0, 0);
    let bright = Color32::from_rgba_premultiplied(255, 255, 255, 255);

    assert_eq!(lerp_color(black_transparent, bright, -0.5), black_transparent);
    assert_eq!(lerp_color(black_transparent, bright, 0.0), black_transparent);
    assert_eq!(lerp_color(black_transparent, bright, 1.0), bright);
    assert_eq!(lerp_color(black_transparent, bright, 3.0), bright);

    let mid = lerp_color(
        Color32::from_rgba_premultiplied(10, 20, 30, 40),
        Color32::from_rgba_premultiplied(110, 220, 230, 240),
        0.5,
    );
    assert_eq!(mid, Color32::from_rgba_premultiplied(60, 120, 130, 140));

    assert_eq!(scale_alpha(bright, -1.0), black_transparent);
    assert_eq!(scale_alpha(bright, 0.0), black_transparent);
    assert_eq!(scale_alpha(bright, 1.0), bright);
    assert_eq!(scale_alpha(bright, 2.5), bright);

    let half = scale_alpha(Color32::from_rgba_premultiplied(200, 100, 50, 255), 0.5);
    assert!(half.a() > 0 && half.a() < 255);
}

// ============================================================================
// R3: Single-note logo & icon asset acceptance tests
// ============================================================================

#[test]
fn r3_single_note_logo_and_icon_assets_are_valid_and_clean() {
    let root = workspace_root();

    let png_expectations = [
        ("site/logo.png", (256u32, 256u32)),
        ("public/favicon.png", (64u32, 64u32)),
        ("src-tauri/icons/32x32.png", (32u32, 32u32)),
        ("src-tauri/icons/128x128.png", (128u32, 128u32)),
        ("src-tauri/icons/128x128@2x.png", (256u32, 256u32)),
        ("src-tauri/icons/icon.png", (512u32, 512u32)),
    ];

    for (rel, expected_dims) in png_expectations {
        let path = root.join(rel);
        assert!(path.exists(), "missing PNG asset: {}", path.display());
        let bytes = fs::read(&path).expect("read png bytes");
        assert!(
            bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            "{rel} does not have a valid PNG signature"
        );
        let dims = image_dimensions(&path).expect("decode png dimensions");
        assert_eq!(dims, expected_dims, "{rel} dimensions mismatch");
    }

    // Validate Windows multi-resolution ICO header and entries
    let ico_path = root.join("src-tauri/icons/icon.ico");
    assert!(ico_path.exists(), "missing icon.ico");
    let ico_bytes = fs::read(&ico_path).expect("read icon.ico");
    assert!(ico_bytes.len() >= 22, "icon.ico too small");
    let reserved = u16::from_le_bytes([ico_bytes[0], ico_bytes[1]]);
    let ico_type = u16::from_le_bytes([ico_bytes[2], ico_bytes[3]]);
    let frame_count = u16::from_le_bytes([ico_bytes[4], ico_bytes[5]]);
    assert_eq!(reserved, 0, "icon.ico reserved field must be 0");
    assert_eq!(ico_type, 1, "icon.ico type must be 1 (ICON)");
    assert!(frame_count >= 5, "icon.ico should pack multiple icon sizes");
    assert!(
        ico_bytes.len() >= 6 + (frame_count as usize) * 16,
        "icon.ico directory truncated"
    );

    // Validate SVG and TSX single-note vector geometry with zero legacy S-wave remnants
    let vector_files = [
        "public/sonora-logo.svg",
        "site/logo.svg",
        "src/components/SonoraLogo.tsx",
    ];
    for rel in vector_files {
        let path = root.join(rel);
        assert!(path.exists(), "missing vector logo file: {}", path.display());
        let text = fs::read_to_string(&path).expect("read vector logo file");
        assert!(
            text.contains("viewBox=\"0 0 512 512\""),
            "{rel} must preserve 512x512 viewBox"
        );
        assert_eq!(
            text.matches("<ellipse").count(),
            1,
            "{rel} must contain exactly one <ellipse notehead"
        );
        assert_eq!(
            text.matches("<path").count(),
            1,
            "{rel} must contain exactly one <path stem+flag"
        );
        for forbidden in ["stroke-linecap", "resonance", "M 206", "M206", "M242", "M 242"] {
            assert!(
                !text.contains(forbidden),
                "{rel} contains legacy S-wave SVG remnant: {forbidden}"
            );
        }
    }
}

// ============================================================================
// R4: Website & privacy policy consistency acceptance tests
// ============================================================================

#[test]
fn r4_website_and_privacy_are_updated_and_free_of_em_dashes_or_legacy_claims() {
    let root = workspace_root();

    let preview_path = root.join("site/preview.png");
    assert!(preview_path.exists(), "missing site/preview.png");
    let preview_dims = image_dimensions(&preview_path).expect("site/preview.png dimensions");
    assert!(
        preview_dims.0 >= 1000 && preview_dims.1 >= 600,
        "site/preview.png unexpectedly small: {preview_dims:?}"
    );

    let site_text_files = [
        "site/index.html",
        "site/style.css",
        "site/site.js",
        "site/privacy/index.html",
    ];

    let forbidden_substrings = [
        "\u{2014}", // em-dash
        "&mdash;",
        "&#8212;",
        "&#x2014;",
        "Tauri",
        "React",
        "v0.1.1",
        "Copy Log",
        "Report Bug",
        "Auto-check for updates",
        "Install Update",
    ];

    for rel in site_text_files {
        let path = root.join(rel);
        assert!(path.exists(), "missing site file: {}", path.display());
        let content = fs::read_to_string(&path).expect("read site file");
        assert!(!content.trim().is_empty(), "{rel} must not be empty");
        for needle in forbidden_substrings {
            assert!(
                !content.contains(needle),
                "{rel} contains forbidden legacy/em-dash string: {needle:?}"
            );
        }
    }

    for html_rel in ["site/index.html", "site/privacy/index.html"] {
        let html = fs::read_to_string(root.join(html_rel)).expect("read html");
        assert!(
            html.contains("logo.png?v=5") && html.contains("logo.svg?v=5"),
            "{html_rel} must reference logo.png?v=5 and logo.svg?v=5"
        );
    }
}
