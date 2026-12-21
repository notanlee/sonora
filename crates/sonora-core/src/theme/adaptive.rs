#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const WHITE: Self = Self { r: 255, g: 255, b: 255 };
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const APPLE_DARK_INK: Self = Self { r: 29, g: 29, b: 31 };
    pub const APPLE_DARK_SURFACE: Self = Self { r: 20, g: 20, b: 22 };
    pub const APPLE_LIGHT_SURFACE: Self = Self { r: 255, g: 255, b: 255 };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdaptivePalette {
    pub primary: Rgb,
    pub secondary: Rgb,
    pub header_bg_top: Rgb,
    pub header_bg_bottom: Rgb,
    pub scrim_rgba: [u8; 4],
    pub fg_primary: Rgb,
    pub fg_secondary: Rgb,
    pub fg_muted: Rgb,
    pub accent: Rgb,
    pub temperature: f32,
    pub is_light_surface: bool,
}

fn srgb_channel_to_linear(c: u8) -> f64 {
    let v = c as f64 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_channel(lin: f64) -> u8 {
    let c = lin.clamp(0.0, 1.0);
    let srgb = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

pub fn relative_luminance(c: Rgb) -> f64 {
    let r = srgb_channel_to_linear(c.r);
    let g = srgb_channel_to_linear(c.g);
    let b = srgb_channel_to_linear(c.b);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let lighter = la.max(lb);
    let darker = la.min(lb);
    (lighter + 0.05) / (darker + 0.05)
}

fn blend_rgb(base: Rgb, tint: Rgb, amount: f32) -> Rgb {
    let t = amount.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Rgb {
        r: (base.r as f32 * inv + tint.r as f32 * t).round().clamp(0.0, 255.0) as u8,
        g: (base.g as f32 * inv + tint.g as f32 * t).round().clamp(0.0, 255.0) as u8,
        b: (base.b as f32 * inv + tint.b as f32 * t).round().clamp(0.0, 255.0) as u8,
    }
}

fn composite_over(fg_overlay: Rgb, alpha: u8, backdrop: Rgb) -> Rgb {
    let a = alpha as f32 / 255.0;
    blend_rgb(backdrop, fg_overlay, a)
}

fn rgb_to_hsl(c: Rgb) -> (f32, f32, f32) {
    let r = c.r as f32 / 255.0;
    let g = c.g as f32 / 255.0;
    let b = c.b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - r).abs() < 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h /= 6.0;
    (h * 360.0, s, l)
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> Rgb {
    let h = h_deg.rem_euclid(360.0) / 360.0;
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s <= 1e-6 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return Rgb::new(v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue_to_rgb = |t_in: f32| -> f32 {
        let t = t_in.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    Rgb {
        r: (hue_to_rgb(h + 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8,
        g: (hue_to_rgb(h) * 255.0).round().clamp(0.0, 255.0) as u8,
        b: (hue_to_rgb(h - 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8,
    }
}

fn clamp_chroma(c: Rgb) -> Rgb {
    let (h, s, l) = rgb_to_hsl(c);
    if s > 0.78 {
        hsl_to_rgb(h, 0.78, l)
    } else {
        c
    }
}

fn color_temperature(c: Rgb) -> f32 {
    let (h, s, _) = rgb_to_hsl(c);
    if s < 0.06 {
        return 0.0;
    }
    // Warm around 30 deg (red/orange/yellow), cool around 210 deg (cyan/blue)
    let rad = (h - 30.0).to_radians();
    (rad.cos() * s.min(1.0)).clamp(-1.0, 1.0)
}

fn hue_distance_deg(a: f32, b: f32) -> f32 {
    let diff = (a - b).abs();
    diff.min(360.0 - diff)
}

pub fn extract_palette_from_rgba(rgba: &[u8], width: u32, height: u32) -> (Rgb, Rgb, f32) {
    let default_primary = Rgb::new(250, 45, 72);
    let default_secondary = Rgb::new(99, 102, 241);
    let total_pixels = (width as usize).saturating_mul(height as usize);
    if total_pixels == 0 || rgba.len() < total_pixels * 4 {
        return (default_primary, default_secondary, 0.35);
    }

    let step = (total_pixels / 1800).max(1);
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut visible_count = 0u64;

    // 12-bit RGB histogram (4 bits per channel = 4096 buckets)
    #[derive(Default, Clone, Copy)]
    struct Bucket {
        weight: f32,
        r_sum: f64,
        g_sum: f64,
        b_sum: f64,
        count: f64,
    }
    let mut buckets = vec![Bucket::default(); 4096];

    let mut idx = 0usize;
    while idx < total_pixels {
        let base = idx * 4;
        let r = rgba[base];
        let g = rgba[base + 1];
        let b = rgba[base + 2];
        let a = rgba[base + 3];
        if a >= 128 {
            sum_r += r as u64;
            sum_g += g as u64;
            sum_b += b as u64;
            visible_count += 1;

            let (_, s, l) = rgb_to_hsl(Rgb::new(r, g, b));
            if s > 0.10 && l > 0.06 && l < 0.94 {
                let lum_pref = 1.0 - ((l - 0.48).abs() * 1.3).min(0.75);
                let w = (0.25 + s * 2.4) * lum_pref;
                let bi = (((r as usize) >> 4) << 8) | (((g as usize) >> 4) << 4) | ((b as usize) >> 4);
                let bkt = &mut buckets[bi];
                bkt.weight += w;
                bkt.r_sum += r as f64;
                bkt.g_sum += g as f64;
                bkt.b_sum += b as f64;
                bkt.count += 1.0;
            }
        }
        idx += step;
    }

    if visible_count == 0 {
        return (default_primary, default_secondary, 0.35);
    }

    let avg = Rgb::new(
        (sum_r / visible_count) as u8,
        (sum_g / visible_count) as u8,
        (sum_b / visible_count) as u8,
    );

    let mut ranked: Vec<(f32, Rgb)> = buckets
        .into_iter()
        .filter(|b| b.count >= 1.0)
        .map(|b| {
            let c = Rgb::new(
                (b.r_sum / b.count).round().clamp(0.0, 255.0) as u8,
                (b.g_sum / b.count).round().clamp(0.0, 255.0) as u8,
                (b.b_sum / b.count).round().clamp(0.0, 255.0) as u8,
            );
            (b.weight, c)
        })
        .collect();

    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

    if ranked.is_empty() {
        let secondary = blend_rgb(avg, Rgb::new(128, 128, 134), 0.25);
        let temp = color_temperature(avg);
        return (avg, secondary, temp);
    }

    let primary = clamp_chroma(ranked[0].1);
    let (p_h, _, _) = rgb_to_hsl(primary);

    let secondary = ranked
        .iter()
        .skip(1)
        .find(|(_, c)| {
            let (h, s, _) = rgb_to_hsl(*c);
            s > 0.12 && hue_distance_deg(p_h, h) >= 32.0
        })
        .map(|(_, c)| clamp_chroma(*c))
        .unwrap_or_else(|| {
            let (h, s, l) = rgb_to_hsl(primary);
            hsl_to_rgb((h + 38.0).rem_euclid(360.0), (s * 0.85).clamp(0.15, 0.72), l)
        });

    let temp = color_temperature(primary);
    (primary, secondary, temp)
}

fn ensure_contrast(fg: Rgb, bg_a: Rgb, bg_b: Rgb, target_lighter: bool, min_ratio: f64) -> Rgb {
    if contrast_ratio(fg, bg_a) >= min_ratio && contrast_ratio(fg, bg_b) >= min_ratio {
        return fg;
    }

    let goal = if target_lighter {
        Rgb::WHITE
    } else {
        Rgb::APPLE_DARK_INK
    };

    for step in 1..=32 {
        let t = step as f32 / 32.0;
        let cand = blend_rgb(fg, goal, t);
        if contrast_ratio(cand, bg_a) >= min_ratio && contrast_ratio(cand, bg_b) >= min_ratio {
            return cand;
        }
    }

    if target_lighter {
        Rgb::WHITE
    } else {
        Rgb::BLACK
    }
}

fn harmonize_accent(user_accent: Rgb, temperature: f32) -> Rgb {
    let (h, s, l) = rgb_to_hsl(user_accent);
    let shift = temperature.clamp(-1.0, 1.0) * 6.0;
    hsl_to_rgb(h + shift, s.clamp(0.45, 0.90), l.clamp(0.32, 0.65))
}

fn damp_for_dark_bg(c: Rgb, max_l: f64) -> Rgb {
    let l = relative_luminance(c);
    if l <= max_l {
        return c;
    }
    let mut best = Rgb::APPLE_DARK_SURFACE;
    for step in 1..=24 {
        let t = step as f32 / 24.0;
        let cand = blend_rgb(c, Rgb::APPLE_DARK_SURFACE, t);
        if relative_luminance(cand) <= max_l {
            best = cand;
            break;
        }
    }
    best
}

pub fn compute_adaptive_palette(
    primary: Rgb,
    secondary: Rgb,
    temperature: f32,
    is_dark_mode: bool,
    high_contrast: bool,
    user_accent: Rgb,
) -> AdaptivePalette {
    let clamped_primary = clamp_chroma(primary);
    let clamped_secondary = clamp_chroma(secondary);
    let temp = temperature.clamp(-1.0, 1.0);
    let harmonized_accent = harmonize_accent(user_accent, temp);

    if !is_dark_mode {
        // Light Mode: bright, soft surface (L >= 0.65) with <= 10% temperature-tinted wash
        let temp_tint = if temp > 0.15 {
            Rgb::new(255, 244, 232)
        } else if temp < -0.15 {
            Rgb::new(236, 244, 255)
        } else {
            Rgb::APPLE_LIGHT_SURFACE
        };
        let wash_base = blend_rgb(Rgb::APPLE_LIGHT_SURFACE, temp_tint, 0.5);
        let top_mix = if high_contrast { 0.05 } else { 0.09 };
        let bot_mix = if high_contrast { 0.02 } else { 0.04 };

        let mut header_bg_top = blend_rgb(wash_base, clamped_primary, top_mix);
        let mut header_bg_bottom = blend_rgb(Rgb::APPLE_LIGHT_SURFACE, clamped_secondary, bot_mix);

        if relative_luminance(header_bg_top) < 0.65 {
            header_bg_top = blend_rgb(header_bg_top, Rgb::WHITE, 0.5);
        }
        if relative_luminance(header_bg_bottom) < 0.65 {
            header_bg_bottom = blend_rgb(header_bg_bottom, Rgb::WHITE, 0.6);
        }

        let body_min = if high_contrast { 7.0 } else { 4.5 };
        let muted_min = if high_contrast { 4.5 } else { 3.0 };

        let fg_primary = ensure_contrast(
            Rgb::APPLE_DARK_INK,
            header_bg_top,
            header_bg_bottom,
            false,
            body_min,
        );
        let fg_secondary = ensure_contrast(
            Rgb::new(72, 72, 77),
            header_bg_top,
            header_bg_bottom,
            false,
            body_min,
        );
        let fg_muted = ensure_contrast(
            Rgb::new(99, 99, 102),
            header_bg_top,
            header_bg_bottom,
            false,
            muted_min,
        );
        let accent = ensure_contrast(
            harmonized_accent,
            header_bg_top,
            header_bg_bottom,
            false,
            4.5,
        );

        AdaptivePalette {
            primary: clamped_primary,
            secondary: clamped_secondary,
            header_bg_top,
            header_bg_bottom,
            scrim_rgba: [248, 248, 250, if high_contrast { 232 } else { 205 }],
            fg_primary,
            fg_secondary,
            fg_muted,
            accent,
            temperature: temp,
            is_light_surface: true,
        }
    } else {
        // Dark Mode: damp bright artwork (L > 0.45) so header wash stays <= 0.18 luminance
        let source_l = relative_luminance(clamped_primary);
        let damped_primary = if source_l > 0.45 {
            damp_for_dark_bg(clamped_primary, 0.24)
        } else {
            damp_for_dark_bg(clamped_primary, 0.30)
        };
        let damped_secondary = damp_for_dark_bg(clamped_secondary, 0.24);

        let top_mix = if high_contrast { 0.16 } else { 0.26 };
        let bot_mix = if high_contrast { 0.06 } else { 0.10 };
        let mut header_bg_top = blend_rgb(Rgb::APPLE_DARK_SURFACE, damped_primary, top_mix);
        let mut header_bg_bottom = blend_rgb(Rgb::APPLE_DARK_SURFACE, damped_secondary, bot_mix);

        if relative_luminance(header_bg_top) > 0.18 {
            header_bg_top = damp_for_dark_bg(header_bg_top, 0.16);
        }
        if relative_luminance(header_bg_bottom) > 0.18 {
            header_bg_bottom = damp_for_dark_bg(header_bg_bottom, 0.16);
        }

        let body_min = if high_contrast { 7.0 } else { 4.5 };
        let muted_min = if high_contrast { 4.5 } else { 3.0 };

        let fg_primary = ensure_contrast(
            Rgb::WHITE,
            header_bg_top,
            header_bg_bottom,
            true,
            body_min,
        );
        let fg_secondary = ensure_contrast(
            Rgb::new(209, 209, 214),
            header_bg_top,
            header_bg_bottom,
            true,
            body_min,
        );
        let fg_muted = ensure_contrast(
            Rgb::new(152, 152, 159),
            header_bg_top,
            header_bg_bottom,
            true,
            muted_min,
        );
        let accent = ensure_contrast(
            harmonized_accent,
            header_bg_top,
            header_bg_bottom,
            true,
            4.5,
        );

        AdaptivePalette {
            primary: clamped_primary,
            secondary: clamped_secondary,
            header_bg_top,
            header_bg_bottom,
            scrim_rgba: [12, 12, 16, if high_contrast { 215 } else { 175 }],
            fg_primary,
            fg_secondary,
            fg_muted,
            accent,
            temperature: temp,
            is_light_surface: false,
        }
    }
}

pub fn resolve_scrimmed_foreground(
    backdrop_sample: Rgb,
    _is_dark_mode: bool,
    prefer_light_text: bool,
    min_ratio: f64,
) -> (Rgb, [u8; 4]) {
    let fg = if prefer_light_text {
        Rgb::WHITE
    } else {
        Rgb::APPLE_DARK_INK
    };
    let scrim_rgb = if prefer_light_text {
        Rgb::new(16, 16, 20)
    } else {
        Rgb::new(248, 248, 250)
    };

    for alpha in (0..=255u16).step_by(4) {
        let a = alpha.min(255) as u8;
        let composited = composite_over(scrim_rgb, a, backdrop_sample);
        if contrast_ratio(fg, composited) >= min_ratio {
            return (fg, [scrim_rgb.r, scrim_rgb.g, scrim_rgb.b, a]);
        }
    }

    // Fallback at full opacity
    let composited = composite_over(scrim_rgb, 255, backdrop_sample);
    if contrast_ratio(fg, composited) >= min_ratio {
        (fg, [scrim_rgb.r, scrim_rgb.g, scrim_rgb.b, 255])
    } else if prefer_light_text {
        (Rgb::WHITE, [0, 0, 0, 255])
    } else {
        (Rgb::BLACK, [255, 255, 255, 255])
    }
}

// OKLab conversion for perceptually smooth palette interpolation
fn linear_rgb_to_oklab(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    (
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    )
}

fn oklab_to_linear_rgb(l_ok: f64, a: f64, b: f64) -> (f64, f64, f64) {
    let l_ = l_ok + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l_ok - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l_ok - 0.0894841775 * a - 1.2914855480 * b;
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    (
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )
}

fn lerp_rgb_oklab(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0) as f64;
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let (la_r, la_g, la_b) = (
        srgb_channel_to_linear(a.r),
        srgb_channel_to_linear(a.g),
        srgb_channel_to_linear(a.b),
    );
    let (lb_r, lb_g, lb_b) = (
        srgb_channel_to_linear(b.r),
        srgb_channel_to_linear(b.g),
        srgb_channel_to_linear(b.b),
    );
    let (l1, a1, b1) = linear_rgb_to_oklab(la_r, la_g, la_b);
    let (l2, a2, b2) = linear_rgb_to_oklab(lb_r, lb_g, lb_b);
    let (lr, lg, lb) = oklab_to_linear_rgb(
        l1 + (l2 - l1) * t,
        a1 + (a2 - a1) * t,
        b1 + (b2 - b1) * t,
    );
    Rgb {
        r: linear_to_srgb_channel(lr),
        g: linear_to_srgb_channel(lg),
        b: linear_to_srgb_channel(lb),
    }
}

pub fn lerp_palette(from: AdaptivePalette, to: AdaptivePalette, t: f32) -> AdaptivePalette {
    let t = t.clamp(0.0, 1.0);
    let lerp_u8 = |x: u8, y: u8| -> u8 {
        (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8
    };
    AdaptivePalette {
        primary: lerp_rgb_oklab(from.primary, to.primary, t),
        secondary: lerp_rgb_oklab(from.secondary, to.secondary, t),
        header_bg_top: lerp_rgb_oklab(from.header_bg_top, to.header_bg_top, t),
        header_bg_bottom: lerp_rgb_oklab(from.header_bg_bottom, to.header_bg_bottom, t),
        scrim_rgba: [
            lerp_u8(from.scrim_rgba[0], to.scrim_rgba[0]),
            lerp_u8(from.scrim_rgba[1], to.scrim_rgba[1]),
            lerp_u8(from.scrim_rgba[2], to.scrim_rgba[2]),
            lerp_u8(from.scrim_rgba[3], to.scrim_rgba[3]),
        ],
        fg_primary: lerp_rgb_oklab(from.fg_primary, to.fg_primary, t),
        fg_secondary: lerp_rgb_oklab(from.fg_secondary, to.fg_secondary, t),
        fg_muted: lerp_rgb_oklab(from.fg_muted, to.fg_muted, t),
        accent: lerp_rgb_oklab(from.accent, to.accent, t),
        temperature: from.temperature + (to.temperature - from.temperature) * t,
        is_light_surface: if t < 0.5 {
            from.is_light_surface
        } else {
            to.is_light_surface
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_solid_rgba(c: Rgb, w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            out.extend_from_slice(&[c.r, c.g, c.b, 255]);
        }
        out
    }

    #[test]
    fn wcag_luminance_and_contrast_basics() {
        assert!((relative_luminance(Rgb::BLACK) - 0.0).abs() < 1e-6);
        assert!((relative_luminance(Rgb::WHITE) - 1.0).abs() < 1e-6);
        assert!((contrast_ratio(Rgb::WHITE, Rgb::BLACK) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(Rgb::BLACK, Rgb::WHITE) - 21.0).abs() < 0.01);
    }

    #[test]
    fn adaptive_palette_passes_wcag_for_all_adversarial_artworks_light_and_dark() {
        let test_colors = [
            ("pure_white", Rgb::new(255, 255, 255)),
            ("cream", Rgb::new(248, 244, 230)),
            ("bright_yellow", Rgb::new(255, 230, 0)),
            ("neon_yellow", Rgb::new(255, 245, 0)),
            ("pastel_pink", Rgb::new(251, 207, 232)),
            ("mid_gray", Rgb::new(128, 128, 128)),
            ("deep_navy", Rgb::new(11, 16, 33)),
            ("pure_black", Rgb::new(0, 0, 0)),
        ];
        let user_accent = Rgb::new(250, 45, 72);

        for (name, color) in test_colors {
            let rgba = make_solid_rgba(color, 32, 32);
            let (primary, secondary, temp) = extract_palette_from_rgba(&rgba, 32, 32);

            for is_dark in [false, true] {
                for high_contrast in [false, true] {
                    let pal = compute_adaptive_palette(
                        primary,
                        secondary,
                        temp,
                        is_dark,
                        high_contrast,
                        user_accent,
                    );

                    for bg in [pal.header_bg_top, pal.header_bg_bottom] {
                        assert!(
                            contrast_ratio(pal.fg_primary, bg) >= 4.5,
                            "{name} (dark={is_dark}, hc={high_contrast}) fg_primary CR < 4.5"
                        );
                        assert!(
                            contrast_ratio(pal.fg_secondary, bg) >= 4.5,
                            "{name} (dark={is_dark}, hc={high_contrast}) fg_secondary CR < 4.5"
                        );
                        assert!(
                            contrast_ratio(pal.fg_muted, bg) >= 3.0,
                            "{name} (dark={is_dark}, hc={high_contrast}) fg_muted CR < 3.0"
                        );
                        assert!(
                            contrast_ratio(pal.accent, bg) >= 4.5,
                            "{name} (dark={is_dark}, hc={high_contrast}) accent CR < 4.5"
                        );
                    }

                    if !is_dark {
                        assert!(pal.is_light_surface);
                        assert!(
                            relative_luminance(pal.header_bg_top) >= 0.65,
                            "{name} Light Mode header_bg_top luminance < 0.65"
                        );
                        assert!(
                            relative_luminance(pal.header_bg_bottom) >= 0.65,
                            "{name} Light Mode header_bg_bottom luminance < 0.65"
                        );
                        assert_eq!(
                            pal.fg_primary,
                            Rgb::APPLE_DARK_INK,
                            "{name} Light Mode must use dark ink, never white-on-light"
                        );
                    } else {
                        assert!(!pal.is_light_surface);
                        assert!(
                            relative_luminance(pal.header_bg_top) <= 0.18,
                            "{name} Dark Mode header_bg_top luminance > 0.18"
                        );
                        assert!(
                            relative_luminance(pal.header_bg_bottom) <= 0.18,
                            "{name} Dark Mode header_bg_bottom luminance > 0.18"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn resolve_scrimmed_foreground_guarantees_wcag_over_extremes() {
        for backdrop in [
            Rgb::WHITE,
            Rgb::BLACK,
            Rgb::new(128, 128, 128),
            Rgb::new(255, 245, 0),
        ] {
            for is_dark in [false, true] {
                for prefer_light in [false, true] {
                    let (fg, scrim) =
                        resolve_scrimmed_foreground(backdrop, is_dark, prefer_light, 4.5);
                    let composited =
                        composite_over(Rgb::new(scrim[0], scrim[1], scrim[2]), scrim[3], backdrop);
                    assert!(
                        contrast_ratio(fg, composited) >= 4.5,
                        "scrim failed 4.5:1 on backdrop {backdrop:?} prefer_light={prefer_light}"
                    );
                }
            }
        }
    }

    #[test]
    fn lerp_palette_interpolates_smoothly_in_oklab() {
        let warm = compute_adaptive_palette(
            Rgb::new(240, 80, 40),
            Rgb::new(250, 180, 50),
            0.8,
            true,
            false,
            Rgb::new(250, 45, 72),
        );
        let cool = compute_adaptive_palette(
            Rgb::new(30, 120, 220),
            Rgb::new(90, 200, 240),
            -0.8,
            true,
            false,
            Rgb::new(250, 45, 72),
        );
        let start = lerp_palette(warm, cool, 0.0);
        assert_eq!(start.primary, warm.primary);
        let end = lerp_palette(warm, cool, 1.0);
        assert_eq!(end.primary, cool.primary);
        let mid = lerp_palette(warm, cool, 0.5);
        assert_ne!(mid.primary, warm.primary);
        assert_ne!(mid.primary, cool.primary);
        assert!((mid.temperature - 0.0).abs() < 1e-5);
    }
}
