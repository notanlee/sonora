use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfIcon {
    Play,
    Pause,
    SkipBack,
    SkipForward,
    Shuffle,
    Repeat,
    RepeatOne,
    Infinity,
    Heart,
    HeartFilled,
    Speaker,
    SpeakerMuted,
    Queue,
    Lyrics,
    Cinema,
    MiniPlayer,
    Equalizer,
    Back,
    Forward,
    Minimize,
    Maximize,
    Close,
    Search,
    Pin,
    Plus,
    Edit,
    Trash,
    Sync,
    Home,
    Browse,
    Radio,
    Settings,
    MusicNote,
}

/// Renders crisp Apple SF-style vector transport and UI glyphs directly using `egui::Painter`.
pub fn draw_sf_icon(painter: &Painter, rect: Rect, icon: SfIcon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new((s * 0.16).clamp(1.2, 2.2), color);

    match icon {
        SfIcon::Play => {
            let pts = vec![
                pos2(c.x - s * 0.42, c.y - s * 0.62),
                pos2(c.x + s * 0.62, c.y),
                pos2(c.x - s * 0.42, c.y + s * 0.62),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        SfIcon::Pause => {
            let w = (s * 0.28).max(2.0);
            let h = s * 1.16;
            let gap = s * 0.22;
            painter.rect_filled(
                Rect::from_center_size(pos2(c.x - gap - w * 0.5, c.y), vec2(w, h)),
                1.5,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(pos2(c.x + gap + w * 0.5, c.y), vec2(w, h)),
                1.5,
                color,
            );
        }
        SfIcon::SkipBack => {
            let bar_x = c.x - s * 0.55;
            painter.line_segment(
                [pos2(bar_x, c.y - s * 0.55), pos2(bar_x, c.y + s * 0.55)],
                Stroke::new((s * 0.22).max(1.8), color),
            );
            let pts = vec![
                pos2(c.x + s * 0.55, c.y - s * 0.55),
                pos2(c.x - s * 0.35, c.y),
                pos2(c.x + s * 0.55, c.y + s * 0.55),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        SfIcon::SkipForward => {
            let bar_x = c.x + s * 0.55;
            painter.line_segment(
                [pos2(bar_x, c.y - s * 0.55), pos2(bar_x, c.y + s * 0.55)],
                Stroke::new((s * 0.22).max(1.8), color),
            );
            let pts = vec![
                pos2(c.x - s * 0.55, c.y - s * 0.55),
                pos2(c.x + s * 0.35, c.y),
                pos2(c.x - s * 0.55, c.y + s * 0.55),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        SfIcon::Shuffle => {
            painter.line_segment(
                [pos2(c.x - s * 0.68, c.y - s * 0.38), pos2(c.x + s * 0.65, c.y + s * 0.38)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.68, c.y + s * 0.38), pos2(c.x + s * 0.65, c.y - s * 0.38)],
                stroke,
            );
            // Arrowheads
            painter.line_segment(
                [pos2(c.x + s * 0.35, c.y - s * 0.58), pos2(c.x + s * 0.68, c.y - s * 0.38)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x + s * 0.35, c.y + s * 0.58), pos2(c.x + s * 0.68, c.y + s * 0.38)],
                stroke,
            );
        }
        SfIcon::Repeat | SfIcon::RepeatOne => {
            let r = Rect::from_center_size(c, vec2(s * 1.35, s * 0.95));
            painter.rect_stroke(r, 4.0, stroke, egui::StrokeKind::Middle);
            if icon == SfIcon::RepeatOne {
                painter.line_segment([pos2(c.x, c.y - s * 0.28), pos2(c.x, c.y + s * 0.28)], stroke);
            }
        }
        SfIcon::Infinity => {
            let r = s * 0.38;
            painter.circle_stroke(pos2(c.x - s * 0.36, c.y), r, stroke);
            painter.circle_stroke(pos2(c.x + s * 0.36, c.y), r, stroke);
        }
        SfIcon::Heart | SfIcon::HeartFilled => {
            let filled = icon == SfIcon::HeartFilled;
            let pts = heart_polygon(c, s * 0.72);
            if filled {
                painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            } else {
                painter.add(Shape::closed_line(pts, stroke));
            }
        }
        SfIcon::Speaker | SfIcon::SpeakerMuted => {
            let body = vec![
                pos2(c.x - s * 0.65, c.y - s * 0.26),
                pos2(c.x - s * 0.26, c.y - s * 0.26),
                pos2(c.x + s * 0.14, c.y - s * 0.62),
                pos2(c.x + s * 0.14, c.y + s * 0.62),
                pos2(c.x - s * 0.26, c.y + s * 0.26),
                pos2(c.x - s * 0.65, c.y + s * 0.26),
            ];
            painter.add(Shape::convex_polygon(body, color, Stroke::NONE));
            if icon == SfIcon::Speaker {
                painter.line_segment(
                    [pos2(c.x + s * 0.40, c.y - s * 0.35), pos2(c.x + s * 0.46, c.y + s * 0.35)],
                    stroke,
                );
                painter.line_segment(
                    [pos2(c.x + s * 0.68, c.y - s * 0.55), pos2(c.x + s * 0.74, c.y + s * 0.55)],
                    stroke,
                );
            } else {
                painter.line_segment(
                    [pos2(c.x + s * 0.32, c.y - s * 0.32), pos2(c.x + s * 0.78, c.y + s * 0.32)],
                    stroke,
                );
                painter.line_segment(
                    [pos2(c.x + s * 0.78, c.y - s * 0.32), pos2(c.x + s * 0.32, c.y + s * 0.32)],
                    stroke,
                );
            }
        }
        SfIcon::Queue => {
            for dy in [-0.45f32, 0.0, 0.45] {
                painter.line_segment(
                    [pos2(c.x - s * 0.62, c.y + s * dy), pos2(c.x + s * 0.62, c.y + s * dy)],
                    stroke,
                );
            }
        }
        SfIcon::Lyrics => {
            painter.circle_stroke(pos2(c.x, c.y - s * 0.12), s * 0.48, stroke);
            painter.line_segment(
                [pos2(c.x - s * 0.2, c.y + s * 0.42), pos2(c.x + s * 0.2, c.y + s * 0.72)],
                stroke,
            );
        }
        SfIcon::Cinema => {
            let r = Rect::from_center_size(c, vec2(s * 1.45, s * 1.1));
            painter.rect_stroke(r, 3.0, stroke, egui::StrokeKind::Middle);
            let pts = vec![
                pos2(c.x - s * 0.18, c.y - s * 0.28),
                pos2(c.x + s * 0.30, c.y),
                pos2(c.x - s * 0.18, c.y + s * 0.28),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        SfIcon::MiniPlayer => {
            let outer = Rect::from_center_size(c, vec2(s * 1.45, s * 1.1));
            painter.rect_stroke(outer, 3.0, stroke, egui::StrokeKind::Middle);
            let inner = Rect::from_min_max(
                pos2(c.x + s * 0.05, c.y + s * 0.02),
                pos2(c.x + s * 0.56, c.y + s * 0.40),
            );
            painter.rect_filled(inner, 2.0, color);
        }
        SfIcon::Equalizer => {
            for (dx, h) in [(-0.45f32, 0.55f32), (0.0, 0.95), (0.45, 0.7)] {
                painter.line_segment(
                    [pos2(c.x + s * dx, c.y + s * 0.55), pos2(c.x + s * dx, c.y - s * h * 0.65)],
                    Stroke::new((s * 0.22).max(1.8), color),
                );
            }
        }
        SfIcon::Back => {
            painter.line_segment(
                [pos2(c.x + s * 0.30, c.y - s * 0.55), pos2(c.x - s * 0.32, c.y)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.32, c.y), pos2(c.x + s * 0.30, c.y + s * 0.55)],
                stroke,
            );
        }
        SfIcon::Forward => {
            painter.line_segment(
                [pos2(c.x - s * 0.30, c.y - s * 0.55), pos2(c.x + s * 0.32, c.y)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x + s * 0.32, c.y), pos2(c.x - s * 0.30, c.y + s * 0.55)],
                stroke,
            );
        }
        SfIcon::Minimize => {
            painter.line_segment(
                [pos2(c.x - s * 0.55, c.y), pos2(c.x + s * 0.55, c.y)],
                stroke,
            );
        }
        SfIcon::Maximize => {
            let r = Rect::from_center_size(c, vec2(s * 1.05, s * 1.05));
            painter.rect_stroke(r, 1.5, stroke, egui::StrokeKind::Middle);
        }
        SfIcon::Close => {
            painter.line_segment(
                [pos2(c.x - s * 0.48, c.y - s * 0.48), pos2(c.x + s * 0.48, c.y + s * 0.48)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x + s * 0.48, c.y - s * 0.48), pos2(c.x - s * 0.48, c.y + s * 0.48)],
                stroke,
            );
        }
        SfIcon::Search => {
            let lens_center = pos2(c.x - s * 0.14, c.y - s * 0.14);
            painter.circle_stroke(lens_center, s * 0.46, stroke);
            painter.line_segment(
                [pos2(c.x + s * 0.20, c.y + s * 0.20), pos2(c.x + s * 0.62, c.y + s * 0.62)],
                stroke,
            );
        }
        SfIcon::Pin => {
            painter.circle_filled(pos2(c.x, c.y - s * 0.2), s * 0.32, color);
            painter.line_segment([pos2(c.x, c.y + s * 0.1), pos2(c.x, c.y + s * 0.65)], stroke);
        }
        SfIcon::Plus => {
            painter.line_segment([pos2(c.x - s * 0.55, c.y), pos2(c.x + s * 0.55, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - s * 0.55), pos2(c.x, c.y + s * 0.55)], stroke);
        }
        SfIcon::Edit => {
            painter.line_segment(
                [pos2(c.x - s * 0.48, c.y + s * 0.48), pos2(c.x + s * 0.48, c.y - s * 0.48)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.55, c.y + s * 0.55), pos2(c.x - s * 0.20, c.y + s * 0.55)],
                stroke,
            );
        }
        SfIcon::Trash => {
            painter.line_segment([pos2(c.x - s * 0.52, c.y - s * 0.42), pos2(c.x + s * 0.52, c.y - s * 0.42)], stroke);
            let r = Rect::from_min_max(pos2(c.x - s * 0.38, c.y - s * 0.38), pos2(c.x + s * 0.38, c.y + s * 0.56));
            painter.rect_stroke(r, 2.0, stroke, egui::StrokeKind::Middle);
        }
        SfIcon::Sync => {
            painter.circle_stroke(c, s * 0.52, stroke);
            painter.line_segment([pos2(c.x + s * 0.3, c.y - s * 0.55), pos2(c.x + s * 0.65, c.y - s * 0.25)], stroke);
        }
        SfIcon::Home => {
            let roof = vec![
                pos2(c.x - s * 0.64, c.y - s * 0.05),
                pos2(c.x, c.y - s * 0.62),
                pos2(c.x + s * 0.64, c.y - s * 0.05),
            ];
            painter.add(Shape::line(roof, stroke));
            let base = Rect::from_min_max(pos2(c.x - s * 0.46, c.y - s * 0.08), pos2(c.x + s * 0.46, c.y + s * 0.58));
            painter.rect_stroke(base, 1.5, stroke, egui::StrokeKind::Middle);
        }
        SfIcon::Browse => {
            let d = s * 0.32;
            for (dx, dy) in [(-0.34, -0.34), (0.34, -0.34), (-0.34, 0.34), (0.34, 0.34)] {
                painter.rect_stroke(
                    Rect::from_center_size(pos2(c.x + s * dx, c.y + s * dy), vec2(d * 1.6, d * 1.6)),
                    2.0,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }
        SfIcon::Radio => {
            painter.circle_filled(c, s * 0.22, color);
            painter.circle_stroke(c, s * 0.52, stroke);
            painter.circle_stroke(c, s * 0.82, Stroke::new(stroke.width * 0.85, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 150)));
        }
        SfIcon::Settings => {
            painter.circle_stroke(c, s * 0.56, stroke);
            painter.circle_filled(c, s * 0.20, color);
        }
        SfIcon::MusicNote => {
            draw_single_music_note(painter, c, s, color);
        }
    }
}

fn heart_polygon(center: Pos2, r: f32) -> Vec<Pos2> {
    vec![
        pos2(center.x, center.y + r * 0.85),
        pos2(center.x - r * 0.88, center.y + r * 0.08),
        pos2(center.x - r * 0.88, center.y - r * 0.42),
        pos2(center.x - r * 0.42, center.y - r * 0.78),
        pos2(center.x, center.y - r * 0.34),
        pos2(center.x + r * 0.42, center.y - r * 0.78),
        pos2(center.x + r * 0.88, center.y - r * 0.42),
        pos2(center.x + r * 0.88, center.y + r * 0.08),
    ]
}

fn eval_cubic(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0_f32 - t;
    let uu = u * u;
    let tt = t * t;
    let uuu = uu * u;
    let ttt = tt * t;
    pos2(
        uuu * p0.x + 3.0_f32 * uu * t * p1.x + 3.0_f32 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0_f32 * uu * t * p1.y + 3.0_f32 * u * tt * p2.y + ttt * p3.y,
    )
}

fn push_cubic(out: &mut Vec<Pos2>, p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, steps: usize) {
    for i in 1..=steps {
        out.push(eval_cubic(p0, p1, p2, p3, (i as f32) / (steps as f32)));
    }
}

/// Renders the exact canonical single eighth musical note (`site/logo.svg` geometry)
/// with seamless rounded shoulder, tapered pennant flag, and sub-pixel AA fringe.
fn draw_single_music_note(painter: &Painter, c: Pos2, s: f32, color: Color32) {
    let map = |x: f32, y: f32| -> Pos2 {
        pos2(
            c.x + (x - 255.0_f32) * (s / 160.0_f32),
            c.y + (y - 254.0_f32) * (s / 160.0_f32),
        )
    };

    // 1. Tilted oval notehead (strictly convex -> epaint built-in AA).
    let head_center = map(208.5_f32, 350.0_f32);
    let rx = 62.0_f32 * (s / 160.0_f32);
    let ry = 44.0_f32 * (s / 160.0_f32);
    let (sin_t, cos_t) = (-23.0_f32).to_radians().sin_cos();
    let head_pts: Vec<Pos2> = (0..28)
        .map(|i| {
            let th = std::f32::consts::TAU * (i as f32) / 28.0_f32;
            let lx = rx * th.cos();
            let ly = ry * th.sin();
            pos2(
                head_center.x + lx * cos_t - ly * sin_t,
                head_center.y + lx * sin_t + ly * cos_t,
            )
        })
        .collect();
    painter.add(Shape::convex_polygon(head_pts, color, Stroke::NONE));

    // 2. Seamless stem + rounded shoulder + tapered curved flag as a non-overlapping quad strip.
    let mut outer = Vec::with_capacity(28);
    outer.push(map(232.0_f32, 342.0_f32));
    outer.push(map(232.0_f32, 134.0_f32));
    push_cubic(
        &mut outer,
        map(232.0_f32, 134.0_f32),
        map(232.0_f32, 114.0_f32),
        map(246.0_f32, 108.0_f32),
        map(264.0_f32, 117.0_f32),
        8,
    );
    push_cubic(
        &mut outer,
        map(264.0_f32, 117.0_f32),
        map(302.0_f32, 136.0_f32),
        map(362.0_f32, 166.0_f32),
        map(362.0_f32, 224.0_f32),
        12,
    );
    push_cubic(
        &mut outer,
        map(362.0_f32, 224.0_f32),
        map(362.0_f32, 232.0_f32),
        map(357.0_f32, 237.0_f32),
        map(350.0_f32, 237.0_f32),
        5,
    );

    let mut inner = Vec::with_capacity(28);
    inner.push(map(268.0_f32, 342.0_f32));
    inner.push(map(268.0_f32, 198.0_f32));
    push_cubic(
        &mut inner,
        map(268.0_f32, 198.0_f32),
        map(268.0_f32, 186.0_f32),
        map(270.0_f32, 179.0_f32),
        map(278.0_f32, 180.0_f32),
        8,
    );
    push_cubic(
        &mut inner,
        map(278.0_f32, 180.0_f32),
        map(300.0_f32, 182.0_f32),
        map(328.0_f32, 200.0_f32),
        map(340.0_f32, 230.0_f32),
        12,
    );
    push_cubic(
        &mut inner,
        map(340.0_f32, 230.0_f32),
        map(343.0_f32, 235.0_f32),
        map(346.0_f32, 237.0_f32),
        map(350.0_f32, 237.0_f32),
        5,
    );

    let mut mesh = egui::Mesh::default();
    let n = outer.len();
    for &p in &outer {
        mesh.colored_vertex(p, color);
    }
    for &p in &inner {
        mesh.colored_vertex(p, color);
    }
    for i in 0..(n - 1) {
        let o0 = i as u32;
        let o1 = (i + 1) as u32;
        let i0 = (n + i) as u32;
        let i1 = (n + i + 1) as u32;
        mesh.add_triangle(o0, o1, i1);
        if i + 2 < n {
            mesh.add_triangle(o0, i1, i0);
        }
    }

    // 3. 0.65px sub-pixel anti-aliasing fringe around the closed clockwise boundary.
    let mut ring: Vec<Pos2> = Vec::with_capacity(n * 2 - 1);
    ring.extend_from_slice(&outer);
    for i in (0..(n - 1)).rev() {
        ring.push(inner[i]);
    }
    let m = ring.len();
    let aa_radius = 0.65_f32;
    let ring_base = mesh.vertices.len() as u32;
    for k in 0..m {
        let prev = ring[(k + m - 1) % m];
        let curr = ring[k];
        let next = ring[(k + 1) % m];
        let e1 = (curr - prev).normalized();
        let e2 = (next - curr).normalized();
        // Clockwise edge (dx, dy) -> outward normal in screen (+Y down) is (dy, -dx).
        let n1 = vec2(e1.y, -e1.x);
        let n2 = vec2(e2.y, -e2.x);
        let avg = n1 + n2;
        let len = avg.length();
        let miter = if len > 1e-4_f32 {
            avg / len
        } else {
            n1
        };
        let scale = (1.0_f32 / (miter.dot(n1).max(0.5_f32))).min(1.6_f32);
        mesh.colored_vertex(curr, color);
        mesh.colored_vertex(curr + miter * (aa_radius * scale), Color32::TRANSPARENT);
    }
    for k in 0..m {
        let k_next = (k + 1) % m;
        let in0 = ring_base + (k as u32) * 2;
        let out0 = in0 + 1;
        let in1 = ring_base + (k_next as u32) * 2;
        let out1 = in1 + 1;
        mesh.add_triangle(in0, in1, out1);
        mesh.add_triangle(in0, out1, out0);
    }

    painter.add(Shape::mesh(mesh));
}

/// Draws the clean Apple HIG Sonora squircle emblem with a single musical note.
pub fn draw_sonora_logo(painter: &Painter, rect: Rect, accent: Color32) {
    let rounding = rect.width() * 0.234_f32;
    painter.rect_filled(rect, rounding, accent);
    painter.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 48)),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(rect.width() * 0.17_f32);
    draw_sf_icon(painter, inner, SfIcon::MusicNote, Color32::WHITE);
}
