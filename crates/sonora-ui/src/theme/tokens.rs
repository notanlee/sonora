use egui::{Color32, Context, CornerRadius, Margin, Stroke, Style, Visuals};
use sonora_core::models::{AppSettings, ThemeMode};
use sonora_core::theme::adaptive::{compute_adaptive_palette, AdaptivePalette, Rgb};

pub const DEFAULT_APPLE_RED: Rgb = Rgb::new(250, 36, 60); // #FA243C

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeTokens {
    pub is_dark: bool,
    pub high_contrast: bool,
    pub vibrancy_active: bool,
    pub bg_primary: Color32,
    pub bg_secondary: Color32,
    pub bg_elevated: Color32,
    pub bg_sidebar: Color32,
    pub bg_player_bar: Color32,
    pub bg_card_hover: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    pub ink_primary: Color32,
    pub ink_secondary: Color32,
    pub ink_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_ink: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub radius_card: f32,
    pub radius_control: f32,
    pub base_text_px: f32,
    pub sidebar_width: f32,
    pub page_pad_x: f32,
    pub section_gap: f32,
    pub card_gap: f32,
    pub track_row_height: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct AppleTheme {
    pub tokens: ThemeTokens,
    pub adaptive: AdaptivePalette,
}

pub fn rgb_to_color32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

pub fn rgba_to_color32(rgba: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}

pub fn color32_with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub fn parse_hex_color(hex: &str) -> Rgb {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return Rgb::new(r, g, b);
        }
    }
    DEFAULT_APPLE_RED
}

pub fn apply_saturation(rgb: Rgb, pct: u32) -> Rgb {
    if pct >= 100 {
        return rgb;
    }
    let factor = (pct as f32 / 100.0).clamp(0.0, 1.0);
    let gray = (0.299 * rgb.r as f32 + 0.587 * rgb.g as f32 + 0.114 * rgb.b as f32).round();
    Rgb::new(
        (gray + (rgb.r as f32 - gray) * factor).round().clamp(0.0, 255.0) as u8,
        (gray + (rgb.g as f32 - gray) * factor).round().clamp(0.0, 255.0) as u8,
        (gray + (rgb.b as f32 - gray) * factor).round().clamp(0.0, 255.0) as u8,
    )
}

pub fn resolve_is_dark(theme_setting: &str, system_dark: bool) -> bool {
    match ThemeMode::from_setting(theme_setting) {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_dark,
    }
}

pub fn build_tokens(settings: &AppSettings, is_dark: bool, vibrancy_active: bool) -> ThemeTokens {
    let raw_accent = parse_hex_color(&settings.accent_color);
    let modulated_accent = if settings.saturation_custom_colors || settings.saturation < 100 {
        apply_saturation(raw_accent, settings.saturation)
    } else {
        raw_accent
    };
    let accent = rgb_to_color32(modulated_accent);
    let hc = settings.high_contrast;

    let (sidebar_width, page_pad_x, section_gap, card_gap) = match settings.ui_density.as_str() {
        "compact" => (208.0, 20.0, 18.0, 12.0),
        "spacious" => (256.0, 34.0, 28.0, 18.0),
        _ => (232.0, 28.0, 22.0, 14.0),
    };

    let track_row_height = if settings.track_display == "compact" {
        42.0
    } else {
        56.0
    };

    let base_text_px = (settings.text_size_px.clamp(12, 24)) as f32;

    if is_dark {
        let bg_primary = Color32::from_rgb(28, 28, 30); // #1C1C1E
        let bg_secondary = Color32::from_rgb(44, 44, 46); // #2C2C2E
        let bg_elevated = Color32::from_rgb(44, 44, 46);
        let bg_sidebar = Color32::from_rgb(22, 22, 24);
        let bg_player_bar = Color32::from_rgb(36, 36, 39);

        ThemeTokens {
            is_dark: true,
            high_contrast: hc,
            vibrancy_active,
            bg_primary,
            bg_secondary,
            bg_elevated,
            bg_sidebar,
            bg_player_bar,
            bg_card_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            hairline: Color32::from_rgba_unmultiplied(255, 255, 255, if hc { 56 } else { 22 }),
            hairline_strong: Color32::from_rgba_unmultiplied(255, 255, 255, if hc { 96 } else { 40 }),
            ink_primary: Color32::from_rgb(245, 245, 247),
            ink_secondary: Color32::from_rgb(209, 209, 214),
            ink_muted: Color32::from_rgb(152, 152, 159),
            accent,
            accent_soft: Color32::from_rgba_unmultiplied(
                modulated_accent.r,
                modulated_accent.g,
                modulated_accent.b,
                38,
            ),
            accent_ink: Color32::WHITE,
            success: Color32::from_rgb(48, 209, 88),
            warning: Color32::from_rgb(255, 214, 10),
            danger: Color32::from_rgb(255, 69, 58),
            radius_card: 12.0,
            radius_control: 8.0,
            base_text_px,
            sidebar_width,
            page_pad_x,
            section_gap,
            card_gap,
            track_row_height,
        }
    } else {
        let bg_primary = Color32::from_rgb(255, 255, 255); // #FFFFFF
        let bg_secondary = Color32::from_rgb(245, 245, 247); // #F5F5F7
        let bg_elevated = Color32::from_rgb(255, 255, 255);
        let bg_sidebar = Color32::from_rgb(245, 245, 247);
        let bg_player_bar = Color32::from_rgb(249, 249, 251);

        ThemeTokens {
            is_dark: false,
            high_contrast: hc,
            vibrancy_active,
            bg_primary,
            bg_secondary,
            bg_elevated,
            bg_sidebar,
            bg_player_bar,
            bg_card_hover: Color32::from_rgba_unmultiplied(0, 0, 0, 12),
            hairline: Color32::from_rgba_unmultiplied(0, 0, 0, if hc { 48 } else { 20 }),
            hairline_strong: Color32::from_rgba_unmultiplied(0, 0, 0, if hc { 84 } else { 36 }),
            ink_primary: Color32::from_rgb(29, 29, 31), // #1D1D1F
            ink_secondary: Color32::from_rgb(72, 72, 77),
            ink_muted: Color32::from_rgb(99, 99, 102),
            accent,
            accent_soft: Color32::from_rgba_unmultiplied(
                modulated_accent.r,
                modulated_accent.g,
                modulated_accent.b,
                28,
            ),
            accent_ink: Color32::WHITE,
            success: Color32::from_rgb(36, 138, 61),
            warning: Color32::from_rgb(178, 106, 0),
            danger: Color32::from_rgb(215, 0, 21),
            radius_card: 12.0,
            radius_control: 8.0,
            base_text_px,
            sidebar_width,
            page_pad_x,
            section_gap,
            card_gap,
            track_row_height,
        }
    }
}

pub fn default_adaptive_palette(settings: &AppSettings, is_dark: bool) -> AdaptivePalette {
    let accent = parse_hex_color(&settings.accent_color);
    compute_adaptive_palette(
        accent,
        Rgb::new(99, 102, 241),
        0.2,
        is_dark,
        settings.high_contrast,
        accent,
    )
}

#[derive(Clone, PartialEq)]
struct AppliedThemeKey {
    tokens: ThemeTokens,
    zoom_level: u32,
    native_ppp_bits: u32,
}

pub fn apply_theme_to_ctx(ctx: &Context, tokens: &ThemeTokens, zoom_level: u32) {
    let zoom = (zoom_level.clamp(75, 150) as f32) / 100.0;
    let native_ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
    let next_key = AppliedThemeKey {
        tokens: *tokens,
        zoom_level,
        native_ppp_bits: native_ppp.to_bits(),
    };
    let cache_id = egui::Id::new("sonora_applied_theme_key");
    let already_applied = ctx.data(|d| d.get_temp::<AppliedThemeKey>(cache_id).as_ref() == Some(&next_key));
    if already_applied {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(cache_id, next_key));

    ctx.set_pixels_per_point(native_ppp * zoom);

    let mut visuals = if tokens.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.window_fill = tokens.bg_primary;
    visuals.panel_fill = tokens.bg_primary;
    visuals.faint_bg_color = tokens.bg_secondary;
    visuals.extreme_bg_color = if tokens.is_dark {
        Color32::from_rgb(18, 18, 20)
    } else {
        Color32::from_rgb(240, 240, 243)
    };
    visuals.window_stroke = Stroke::new(1.0_f32, tokens.hairline);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.selection.bg_fill = tokens.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, tokens.accent);
    visuals.override_text_color = Some(tokens.ink_primary);

    visuals.widgets.noninteractive.bg_fill = tokens.bg_secondary;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, tokens.hairline);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, tokens.ink_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = if tokens.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 12)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 10)
    };
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, tokens.hairline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, tokens.ink_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = if tokens.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 24)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 18)
    };
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, tokens.hairline_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, tokens.ink_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = tokens.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, tokens.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, tokens.ink_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    let mut style = Style {
        visuals,
        ..Style::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;

    ctx.set_global_style(style);
}
