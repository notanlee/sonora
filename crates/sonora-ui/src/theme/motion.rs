use egui::{Color32, Context, Id};

#[inline]
fn clamp01_finite(t: f32) -> f32 {
    if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Standard Apple-style deceleration curve: fast initial response, gentle settle, zero overshoot.
#[inline]
pub fn ease_out_apple(t: f32) -> f32 {
    let t = clamp01_finite(t);
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

/// Smooth symmetric ease-in-out curve for state transitions.
#[inline]
pub fn ease_in_out_apple(t: f32) -> f32 {
    let t = clamp01_finite(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

/// Linearly interpolate between two `f32` values.
#[inline]
pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp01_finite(t)
}

/// Linearly interpolate between two `Color32` values in premultiplied sRGBA space.
#[inline]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = clamp01_finite(t);
    let inv = 1.0 - t;
    Color32::from_rgba_premultiplied(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
        (a.a() as f32 * inv + b.a() as f32 * t).round() as u8,
    )
}

/// Multiply a `Color32`'s alpha channel by `factor` in `0.0..=1.0` (preserving premultiplied alpha).
#[inline]
pub fn scale_alpha(c: Color32, factor: f32) -> Color32 {
    c.linear_multiply(clamp01_finite(factor))
}

/// Frame-rate-independent boolean animation using egui's per-ID animator + Apple ease-out curve.
/// Zero heap allocations and zero idle repaints once settled (`value == target`).
#[inline]
pub fn animate_bool(ctx: &Context, id: Id, active: bool, duration_secs: f32) -> f32 {
    let raw = ctx.animate_bool_with_time(id, active, duration_secs.max(0.01));
    ease_out_apple(raw)
}

/// Frame-rate-independent scalar animation using egui's per-ID animator.
#[inline]
pub fn animate_value(ctx: &Context, id: Id, target: f32, duration_secs: f32) -> f32 {
    ctx.animate_value_with_time(id, target, duration_secs.max(0.01))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_apple_is_bounded_and_monotonic() {
        assert_eq!(ease_out_apple(-0.5), 0.0);
        assert_eq!(ease_out_apple(0.0), 0.0);
        assert_eq!(ease_out_apple(1.0), 1.0);
        assert_eq!(ease_out_apple(1.5), 1.0);

        let mut prev = 0.0;
        for step in 1..=20 {
            let t = step as f32 / 20.0;
            let v = ease_out_apple(t);
            assert!(v >= prev && v <= 1.0);
            prev = v;
        }
        // Ease-out reaches > 85% halfway through
        assert!(ease_out_apple(0.5) > 0.85);
    }

    #[test]
    fn lerp_color_blends_channels_cleanly() {
        let a = Color32::from_rgb(0, 100, 200);
        let b = Color32::from_rgb(100, 200, 250);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        let mid = lerp_color(a, b, 0.5);
        assert_eq!(mid, Color32::from_rgb(50, 150, 225));
    }

    #[test]
    fn animate_bool_sleeps_when_settled() {
        let ctx = Context::default();
        let id = Id::new("motion_test_bool");
        let v0 = animate_bool(&ctx, id, false, 0.16);
        assert_eq!(v0, 0.0);
        let v1 = animate_bool(&ctx, id, true, 0.16);
        assert!((0.0..=1.0).contains(&v1));
    }

    #[test]
    fn non_finite_inputs_do_not_propagate_nan() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(ease_out_apple(bad), 0.0);
            assert_eq!(ease_in_out_apple(bad), 0.0);
            assert_eq!(lerp_f32(10.0, 20.0, bad), 10.0);
            assert_eq!(
                lerp_color(Color32::BLACK, Color32::WHITE, bad),
                Color32::BLACK
            );
            assert_eq!(scale_alpha(Color32::WHITE, bad), Color32::TRANSPARENT);
        }
    }
}
