use crate::controller::{AppController, ContextMenuState};
use crate::textures::TextureCache;
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::{
    animate_bool, ease_out_apple, lerp_color, lerp_f32, scale_alpha, FontManager, ThemeTokens,
    FONT_BOLD, FONT_REGULAR, FONT_SEMIBOLD,
};
use base64::Engine;
use egui::{
    vec2, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, Ui,
};
use image::{imageops::FilterType, ImageFormat};
use sonora_core::media::{format_artwork_url, resource_to_queue_track};
use sonora_core::models::{QueueTrack, Resource};
use sonora_core::playback::ipc::DrmCommand;
use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const EQ_BANDS: [&str; 10] = ["32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];

pub const EQ_PRESETS: [(&str, [f32; 10]); 6] = [
    ("Flat", [0.0; 10]),
    ("Bass Boost", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Vocal", [-2.0, -2.0, -1.0, 1.0, 4.0, 5.0, 4.0, 2.0, 0.0, -1.0]),
    ("Acoustic", [4.0, 3.0, 2.0, 1.0, 2.0, 1.0, 2.0, 3.0, 4.0, 3.0]),
    ("Electronic", [5.0, 4.0, 2.0, 0.0, -2.0, 1.0, 2.0, 4.0, 5.0, 5.0]),
    ("Treble Boost", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 5.0, 6.0, 6.0]),
];

pub fn format_duration_ms(ms: u64) -> String {
    if ms == 0 {
        return "—".to_string();
    }
    let total = ms / 1000;
    format!("{}:{:02}", total / 60, total % 60)
}

pub fn format_clock_secs(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".to_string();
    }
    let total = secs.floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

pub fn layout_single_line_truncated(
    painter: &egui::Painter,
    text: &str,
    font_id: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

#[derive(Clone, Copy)]
pub struct StyledInputOptions {
    pub desired_width: f32,
    pub compact: bool,
    pub leading_search_icon: bool,
    pub show_clear_button: bool,
    pub password: bool,
}

impl Default for StyledInputOptions {
    fn default() -> Self {
        Self {
            desired_width: f32::INFINITY,
            compact: false,
            leading_search_icon: false,
            show_clear_button: false,
            password: false,
        }
    }
}

/// Standardized vertically centered text input (`32px` standard / `28px` compact) with
/// optional search icon, clear button, and animated `150ms` focus ring.
pub fn styled_text_input(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    text: &mut String,
    hint: &str,
    opts: StyledInputOptions,
    tokens: &ThemeTokens,
) -> egui::Response {
    let height = if opts.compact { 28.0 } else { 32.0 };
    let font_size = if opts.compact { 12.5 } else { 13.0 };
    let avail_w = ui.available_width().max(60.0);
    let target_w = if opts.desired_width.is_finite() {
        opts.desired_width.min(avail_w).max(60.0)
    } else {
        avail_w
    };

    let edit_id = ui.make_persistent_id(id_salt);
    let has_focus = ui.ctx().memory(|m| m.has_focus(edit_id));
    let focus_t = animate_bool(ui.ctx(), edit_id.with("focus_t"), has_focus, 0.15);

    let (outer_rect, hover_resp) = ui.allocate_exact_size(vec2(target_w, height), Sense::hover());
    let hover_t = animate_bool(
        ui.ctx(),
        edit_id.with("hover_t"),
        hover_resp.hovered() || has_focus,
        0.14,
    );

    let bg_fill = if tokens.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 8)
    };
    let idle_stroke = lerp_color(tokens.hairline, tokens.hairline_strong, hover_t);
    let border_col = lerp_color(idle_stroke, tokens.accent, focus_t);
    let border_w = 1.0 + 0.5 * focus_t;

    ui.painter()
        .rect_filled(outer_rect, tokens.radius_control, bg_fill);
    ui.painter().rect_stroke(
        outer_rect,
        tokens.radius_control,
        Stroke::new(border_w, border_col),
        egui::StrokeKind::Inside,
    );

    let inner_rect = outer_rect.shrink2(vec2(10.0, 0.0));
    let mut cleared = false;
    let mut edit_resp: Option<egui::Response> = None;

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if opts.leading_search_icon {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                let icon_col = lerp_color(tokens.ink_muted, tokens.accent, focus_t);
                draw_sf_icon(ui.painter(), icon_rect, SfIcon::Search, icon_col);
            }

            let show_clear = opts.show_clear_button && !text.is_empty();
            let clear_reserve = if show_clear { 24.0 } else { 0.0 };
            let edit_w = (ui.available_width() - clear_reserve).max(24.0);

            let edit = egui::TextEdit::singleline(text)
                .id(edit_id)
                .frame(Frame::NONE)
                .password(opts.password)
                .vertical_align(Align::Center)
                .hint_text(RichText::new(hint).color(tokens.ink_muted))
                .font(FontId::new(font_size, FontFamily::Name(FONT_REGULAR.into())))
                .desired_width(edit_w)
                .margin(Margin::ZERO);
            let resp = ui.add_sized(vec2(edit_w, height - 4.0), edit);
            edit_resp = Some(resp);

            if show_clear {
                let (clr_rect, clr_resp) =
                    ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                if clr_resp.hovered() {
                    ui.painter()
                        .circle_filled(clr_rect.center(), 9.0, tokens.bg_card_hover);
                }
                draw_sf_icon(
                    ui.painter(),
                    clr_rect.shrink(4.5),
                    SfIcon::Close,
                    if clr_resp.hovered() {
                        tokens.ink_primary
                    } else {
                        tokens.ink_muted
                    },
                );
                if clr_resp.on_hover_text("Clear").clicked() {
                    text.clear();
                    cleared = true;
                    ui.ctx().memory_mut(|m| m.request_focus(edit_id));
                }
            }
        },
    );

    let mut resp = edit_resp.unwrap_or(hover_resp);
    if cleared {
        resp.mark_changed();
    }
    resp
}

/// Smoothly animated Apple-style segmented pill button (`150ms` ease-out fill & text transition).
pub fn segmented_pill(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    selected: bool,
    label: &str,
    tokens: &ThemeTokens,
) -> egui::Response {
    let id = ui.id().with(("seg_pill", id_salt));
    let font_id = FontId::new(12.0, FontFamily::Name(FONT_SEMIBOLD.into()));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, tokens.ink_primary);
    let desired = vec2((galley.size().x + 22.0).max(46.0), 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    let sel_t = animate_bool(ui.ctx(), id.with("sel"), selected, 0.15);
    let hov_t = animate_bool(ui.ctx(), id.with("hov"), resp.hovered(), 0.12);
    let press_t = animate_bool(
        ui.ctx(),
        id.with("prs"),
        resp.is_pointer_button_down_on(),
        0.09,
    );

    let idle_fill = lerp_color(tokens.bg_secondary, tokens.bg_card_hover, hov_t);
    let fill = lerp_color(idle_fill, tokens.accent, sel_t);
    let stroke_col = lerp_color(tokens.hairline, tokens.accent, sel_t);
    let text_col = lerp_color(
        lerp_color(tokens.ink_secondary, tokens.ink_primary, hov_t),
        Color32::WHITE,
        sel_t,
    );

    let paint_rect = rect.shrink(press_t * 0.8);
    ui.painter().rect_filled(paint_rect, 999.0, fill);
    ui.painter().rect_stroke(
        paint_rect,
        999.0,
        Stroke::new(1.0_f32, stroke_col),
        egui::StrokeKind::Inside,
    );

    let text_g = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::new(12.0, FontFamily::Name(FONT_SEMIBOLD.into())),
        text_col,
    );
    ui.painter().galley(
        Pos2::new(
            paint_rect.center().x - text_g.size().x * 0.5,
            paint_rect.center().y - text_g.size().y * 0.5,
        ),
        text_g,
        text_col,
    );

    resp
}

pub fn paint_artwork_image(
    ui: &mut Ui,
    rect: Rect,
    url: &str,
    desired_dim: u32,
    rounding: f32,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
) {
    let trimmed = url.trim();
    let tex_opt = textures.get_or_request(ui.ctx(), trimmed, desired_dim);
    let has_tex = tex_opt.is_some();

    let alpha = if !trimmed.is_empty() {
        animate_bool(ui.ctx(), egui::Id::new(("art_fade", trimmed)), has_tex, 0.20)
    } else {
        0.0
    };

    if let Some((tex, _)) = tex_opt {
        if alpha < 0.99 {
            ui.painter()
                .rect_filled(rect, rounding, tokens.bg_secondary);
            draw_sf_icon(
                ui.painter(),
                rect.shrink(rect.width() * 0.28),
                SfIcon::MusicNote,
                tokens.ink_muted,
            );
        }
        let tint = Color32::from_rgba_unmultiplied(255, 255, 255, (alpha * 255.0).round() as u8);
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    } else {
        ui.painter()
            .rect_filled(rect, rounding, tokens.bg_secondary);
        draw_sf_icon(
            ui.painter(),
            rect.shrink(rect.width() * 0.28),
            SfIcon::MusicNote,
            tokens.ink_muted,
        );
    }
    ui.painter().rect_stroke(
        rect,
        rounding,
        Stroke::new(1.0_f32, tokens.hairline),
        egui::StrokeKind::Inside,
    );
}

/// Clean Apple HIG flat card (single 1px hairline surface, 12px radius, smooth hover/press motion).
#[allow(clippy::too_many_arguments)]
pub fn show_resource_card(
    ui: &mut Ui,
    ctx: &egui::Context,
    item: &Resource,
    card_width: f32,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    let attrs = &item.attributes;
    let title = attrs
        .get("name")
        .or_else(|| attrs.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled");
    let subtitle = attrs
        .get("artistName")
        .or_else(|| attrs.get("curatorName"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let raw_art = attrs
        .get("artwork")
        .and_then(|a| a.get("url"))
        .and_then(|u| u.as_str());
    let art_url = format_artwork_url(raw_art, 192, 192);

    fonts.ensure_glyphs_for_text(ctx, title);
    if !subtitle.is_empty() {
        fonts.ensure_glyphs_for_text(ctx, subtitle);
    }

    let is_artist = item.resource_type.contains("artist");
    let total_h = card_width + 48.0;

    let (card_rect, resp) = ui.allocate_exact_size(vec2(card_width, total_h), Sense::click());
    let card_anim_id = egui::Id::new(("res_card", &item.id));
    let hover_t = animate_bool(ctx, card_anim_id.with("hov"), resp.hovered(), 0.16);
    let press_t = animate_bool(
        ctx,
        card_anim_id.with("prs"),
        resp.is_pointer_button_down_on(),
        0.09,
    );

    if hover_t > 0.01 {
        ui.painter().rect_filled(
            card_rect.expand(lerp_f32(2.0, 4.0, hover_t)),
            tokens.radius_card,
            scale_alpha(tokens.bg_card_hover, hover_t),
        );
    }

    let base_art_rect = Rect::from_min_size(card_rect.min, vec2(card_width, card_width));
    let press_shrink = card_width * 0.01 * press_t; // ~0.98 scale on press
    let lift_y = -2.0 * hover_t + 1.0 * press_t;
    let art_rect = base_art_rect
        .shrink(press_shrink)
        .translate(vec2(0.0, lift_y));
    let rounding = if is_artist {
        art_rect.width() * 0.5
    } else {
        tokens.radius_card
    };
    paint_artwork_image(ui, art_rect, &art_url, 192, rounding, textures, tokens);

    // Animated play badge on hover (scale 0.82 -> 1.0, alpha 0 -> 1)
    if hover_t > 0.01 {
        let badge_scale = lerp_f32(0.82, 1.0, hover_t);
        let badge_size = 30.0 * badge_scale;
        let play_rect = Rect::from_center_size(
            Pos2::new(art_rect.max.x - 22.0, art_rect.max.y - 22.0),
            vec2(badge_size, badge_size),
        );
        ui.painter().circle_filled(
            play_rect.center(),
            badge_size * 0.5,
            scale_alpha(tokens.accent, hover_t),
        );
        draw_sf_icon(
            ui.painter(),
            play_rect.shrink(7.0 * badge_scale),
            SfIcon::Play,
            scale_alpha(Color32::WHITE, hover_t),
        );
    }

    let title_galley = layout_single_line_truncated(
        ui.painter(),
        title,
        FontId::new(12.5, FontFamily::Name(FONT_SEMIBOLD.into())),
        tokens.ink_primary,
        card_width,
    );
    ui.painter().galley(
        Pos2::new(card_rect.min.x, base_art_rect.max.y + 6.0),
        title_galley,
        tokens.ink_primary,
    );

    if !subtitle.is_empty() {
        let sub_galley = layout_single_line_truncated(
            ui.painter(),
            subtitle,
            FontId::new(11.5, FontFamily::Name(FONT_REGULAR.into())),
            tokens.ink_muted,
            card_width,
        );
        ui.painter().galley(
            Pos2::new(card_rect.min.x, base_art_rect.max.y + 24.0),
            sub_galley,
            tokens.ink_muted,
        );
    }

    if resp.clicked() {
        open_resource(ctrl, item);
    }
}

pub fn open_resource(ctrl: &mut AppController, item: &Resource) {
    let rt = item.resource_type.as_str();
    let is_lib = rt.starts_with("library-")
        || item.id.starts_with("i.")
        || item.id.starts_with("l.")
        || item.id.starts_with("p.")
        || item.id.starts_with("r.")
        || item.id.starts_with("local-pl-");

    if rt.contains("album") {
        ctrl.navigate(sonora_core::models::AppRoute::Album {
            id: item.id.clone(),
            is_library: is_lib,
        });
    } else if rt.contains("artist") {
        ctrl.navigate(sonora_core::models::AppRoute::Artist {
            id: item.id.clone(),
            is_library: is_lib,
        });
    } else if rt.contains("playlist") {
        ctrl.navigate(sonora_core::models::AppRoute::Playlist {
            id: item.id.clone(),
            is_library: is_lib,
        });
    } else {
        ctrl.play_single(resource_to_queue_track(item));
    }
}

/// Virtualized/culled resource grid: pre-allocates each row rect once and only renders cards
/// intersecting the expanded viewport clip rect so off-screen rows never decode or evict textures.
pub fn show_resource_grid(
    ui: &mut Ui,
    ctx: &egui::Context,
    items: &[Resource],
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    if items.is_empty() {
        return;
    }
    let avail_w = ui.available_width().max(120.0);
    let gap = tokens.card_gap;
    let cols = ((avail_w + gap) / (168.0 + gap)).floor().clamp(2.0, 6.0) as usize;
    let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / (cols as f32)).max(80.0);
    let row_h = card_w + 48.0;
    let cull_clip = ui.clip_rect().expand(row_h * 0.5);

    for row in items.chunks(cols) {
        let (row_rect, _) = ui.allocate_exact_size(vec2(avail_w, row_h), Sense::hover());
        if cull_clip.intersects(row_rect) {
            ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for item in row {
                        show_resource_card(ui, ctx, item, card_w, ctrl, textures, tokens, fonts);
                    }
                });
            });
        }
        ui.add_space(gap);
    }
}

#[derive(Default)]
pub struct TrackTableOptions {
    pub show_artwork: bool,
    pub show_album: bool,
    pub can_edit: bool,
    pub can_reorder: bool,
    pub max_height: Option<f32>,
}

pub enum TrackTableAction {
    Remove(usize),
    Reorder(usize, usize),
}

struct TrackTableCols {
    idx_center_x: f32,
    content_left_x: f32,
    title_w: f32,
    show_album: bool,
    album_x: f32,
    album_w: f32,
    dur_right_x: f32,
    fav_center_x: f32,
    more_right_x: f32,
    edit_right_x: f32,
    reorder_right_x: f32,
}

fn compute_track_table_cols(min_x: f32, max_x: f32, opts: &TrackTableOptions, compact: bool) -> TrackTableCols {
    let idx_x = min_x + 14.0;
    let idx_center_x = idx_x + 12.0;
    let art_dim = if compact { 28.0 } else { 38.0 };
    let content_left_x = idx_x + 34.0 + if opts.show_artwork { art_dim + 10.0 } else { 0.0 };

    let mut right_x = max_x - 14.0;
    let more_right_x = right_x;
    right_x -= 28.0;

    let edit_right_x = right_x;
    if opts.can_edit {
        right_x -= 24.0;
    }

    let reorder_right_x = right_x;
    if opts.can_reorder {
        right_x -= 42.0;
    }

    let dur_right_x = right_x;
    right_x -= 52.0;

    let fav_center_x = right_x - 10.0;
    right_x -= 28.0;

    let content_w = (right_x - content_left_x).max(60.0);
    let raw_title_w = (content_w * 0.58).max(90.0);
    let raw_album_x = content_left_x + raw_title_w;
    let raw_album_w = right_x - raw_album_x - 8.0;
    let show_album = opts.show_album && raw_album_w >= 56.0;
    let (title_w, album_x, album_w) = if show_album {
        (raw_title_w, raw_album_x, raw_album_w)
    } else {
        (content_w, right_x, 0.0)
    };

    TrackTableCols {
        idx_center_x,
        content_left_x,
        title_w,
        show_album,
        album_x,
        album_w,
        dur_right_x,
        fav_center_x,
        more_right_x,
        edit_right_x,
        reorder_right_x,
    }
}

/// Virtualized track list supporting 10,000+ rows at O(visible) cost via `show_rows`.
#[allow(clippy::too_many_arguments)]
pub fn show_track_table(
    ui: &mut Ui,
    ctx: &egui::Context,
    id_salt: &str,
    tracks: &[QueueTrack],
    opts: &TrackTableOptions,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) -> Option<TrackTableAction> {
    if tracks.is_empty() {
        Frame::NONE
            .fill(tokens.bg_secondary)
            .stroke(Stroke::new(1.0_f32, tokens.hairline))
            .corner_radius(tokens.radius_card)
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("No tracks found.").color(tokens.ink_muted));
                });
            });
        return None;
    }

    let mut action_out: Option<TrackTableAction> = None;
    let row_h = tokens.track_row_height;
    let compact = row_h <= 44.0;
    let current_id = ctrl.playback.current_track.as_ref().map(|t| t.id.clone());

    Frame::NONE
        .fill(tokens.bg_primary)
        .stroke(Stroke::new(1.0_f32, tokens.hairline))
        .corner_radius(tokens.radius_card)
        .show(ui, |ui| {
            // Sticky table header painted using shared column geometry
            let header_w = ui.available_width();
            let (header_rect, _) = ui.allocate_exact_size(vec2(header_w, 30.0), Sense::hover());
            ui.painter().rect_filled(
                header_rect,
                CornerRadius {
                    nw: 12,
                    ne: 12,
                    sw: 0,
                    se: 0,
                },
                tokens.bg_secondary,
            );
            ui.painter().line_segment(
                [
                    Pos2::new(header_rect.min.x, header_rect.max.y),
                    Pos2::new(header_rect.max.x, header_rect.max.y),
                ],
                Stroke::new(1.0_f32, tokens.hairline),
            );

            let hcols = compute_track_table_cols(header_rect.min.x, header_rect.max.x, opts, compact);
            let h_font = FontId::new(10.5, FontFamily::Name(FONT_SEMIBOLD.into()));
            let h_cy = header_rect.center().y;

            let hash_g = ui.painter().layout_no_wrap("#".into(), h_font.clone(), tokens.ink_muted);
            ui.painter().galley(
                Pos2::new(
                    hcols.idx_center_x - hash_g.size().x * 0.5,
                    h_cy - hash_g.size().y * 0.5,
                ),
                hash_g,
                tokens.ink_muted,
            );

            let song_g = ui.painter().layout_no_wrap("SONG".into(), h_font.clone(), tokens.ink_muted);
            ui.painter().galley(
                Pos2::new(hcols.content_left_x, h_cy - song_g.size().y * 0.5),
                song_g,
                tokens.ink_muted,
            );

            if hcols.show_album {
                let alb_g = ui
                    .painter()
                    .layout_no_wrap("ALBUM".into(), h_font.clone(), tokens.ink_muted);
                ui.painter().galley(
                    Pos2::new(hcols.album_x, h_cy - alb_g.size().y * 0.5),
                    alb_g,
                    tokens.ink_muted,
                );
            }

            let time_g = ui.painter().layout_no_wrap("TIME".into(), h_font, tokens.ink_muted);
            ui.painter().galley(
                Pos2::new(hcols.dur_right_x - time_g.size().x, h_cy - time_g.size().y * 0.5),
                time_g,
                tokens.ink_muted,
            );

            let mut scroll = ScrollArea::vertical().id_salt(id_salt).auto_shrink([false, false]);
            if let Some(mh) = opts.max_height {
                scroll = scroll.max_height(mh);
            }

            scroll.show_rows(ui, row_h, tracks.len(), |ui, row_range| {
                for idx in row_range {
                    let track = &tracks[idx];
                    fonts.ensure_glyphs_for_text(ctx, &track.title);
                    fonts.ensure_glyphs_for_text(ctx, &track.artist);
                    if opts.show_album && !track.album.is_empty() {
                        fonts.ensure_glyphs_for_text(ctx, &track.album);
                    }

                    let is_current = current_id.as_deref() == Some(track.id.as_str());
                    let is_fav = ctrl.favorites.contains(&track.id);
                    let row_w = ui.available_width();
                    let (row_rect, row_resp) =
                        ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());

                    let row_anim_id = ui.id().with((id_salt, "row_anim", idx));
                    let hover_t = animate_bool(ctx, row_anim_id.with("hov"), row_resp.hovered(), 0.14);

                    if is_current {
                        ui.painter().rect_filled(row_rect, 0.0, tokens.accent_soft);
                    } else if hover_t > 0.01 {
                        ui.painter().rect_filled(
                            row_rect,
                            0.0,
                            scale_alpha(tokens.bg_card_hover, hover_t),
                        );
                    }
                    ui.painter().line_segment(
                        [
                            Pos2::new(row_rect.min.x + 12.0, row_rect.max.y),
                            Pos2::new(row_rect.max.x - 12.0, row_rect.max.y),
                        ],
                        Stroke::new(1.0_f32, tokens.hairline),
                    );

                    // Double click to play
                    if row_resp.double_clicked() {
                        ctrl.play_tracks(tracks.to_vec(), idx);
                    }
                    if row_resp.secondary_clicked() {
                        if let Some(pos) = ctx.pointer_latest_pos() {
                            ctrl.context_menu = Some(ContextMenuState {
                                pos,
                                track: track.clone(),
                            });
                        }
                    }

                    let cols = compute_track_table_cols(row_rect.min.x, row_rect.max.x, opts, compact);
                    let cy = row_rect.center().y;

                    // Play button or index with smooth crossfade
                    let idx_rect =
                        Rect::from_center_size(Pos2::new(cols.idx_center_x, cy), vec2(24.0, 24.0));
                    let idx_resp = ui.interact(
                        idx_rect,
                        ui.id().with((id_salt, "play", idx)),
                        Sense::click(),
                    );
                    let play_t = animate_bool(
                        ctx,
                        row_anim_id.with("play"),
                        row_resp.hovered() || idx_resp.hovered(),
                        0.14,
                    );
                    if play_t < 0.98 {
                        let base_num = if is_current { tokens.accent } else { tokens.ink_muted };
                        let num_col = scale_alpha(base_num, 1.0 - play_t);
                        let g = ui.painter().layout_no_wrap(
                            format!("{}", idx + 1),
                            FontId::new(11.5, FontFamily::Monospace),
                            num_col,
                        );
                        ui.painter().galley(
                            Pos2::new(idx_rect.center().x - g.size().x * 0.5, cy - g.size().y * 0.5),
                            g,
                            num_col,
                        );
                    }
                    if play_t > 0.02 {
                        draw_sf_icon(
                            ui.painter(),
                            idx_rect.shrink(5.0),
                            SfIcon::Play,
                            scale_alpha(tokens.accent, play_t),
                        );
                    }
                    if idx_resp.clicked() {
                        ctrl.play_tracks(tracks.to_vec(), idx);
                    }

                    // Artwork
                    if opts.show_artwork {
                        let art_dim = if compact { 28.0 } else { 38.0 };
                        let art_x = row_rect.min.x + 14.0 + 34.0;
                        let art_rect = Rect::from_center_size(
                            Pos2::new(art_x + art_dim * 0.5, cy),
                            vec2(art_dim, art_dim),
                        );
                        paint_artwork_image(
                            ui,
                            art_rect,
                            &track.artwork_url,
                            128,
                            if compact { 5.0 } else { 7.0 },
                            textures,
                            tokens,
                        );
                    }

                    // More menu button
                    let more_rect = Rect::from_center_size(
                        Pos2::new(cols.more_right_x - 10.0, cy),
                        vec2(22.0, 22.0),
                    );
                    let more_resp = ui.interact(
                        more_rect,
                        ui.id().with((id_salt, "more", idx)),
                        Sense::click(),
                    );
                    let actions_alpha = hover_t.max(if more_resp.hovered() { 1.0 } else { 0.0 });
                    if actions_alpha > 0.02 {
                        ui.painter().text(
                            more_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "•••",
                            FontId::new(11.0, FontFamily::Name(FONT_BOLD.into())),
                            scale_alpha(tokens.ink_secondary, actions_alpha),
                        );
                    }
                    if more_resp.clicked() {
                        ctrl.context_menu = Some(ContextMenuState {
                            pos: Pos2::new(more_rect.min.x - 140.0, more_rect.max.y + 4.0),
                            track: track.clone(),
                        });
                    }

                    if opts.can_edit {
                        let del_rect = Rect::from_center_size(
                            Pos2::new(cols.edit_right_x - 10.0, cy),
                            vec2(20.0, 20.0),
                        );
                        let del_resp = ui.interact(
                            del_rect,
                            ui.id().with((id_salt, "rm", idx)),
                            Sense::click(),
                        );
                        let del_a = hover_t.max(if del_resp.hovered() { 1.0 } else { 0.0 });
                        if del_a > 0.02 {
                            draw_sf_icon(
                                ui.painter(),
                                del_rect.shrink(4.0),
                                SfIcon::Trash,
                                scale_alpha(tokens.danger, del_a),
                            );
                        }
                        if del_resp.on_hover_text("Remove from playlist").clicked() {
                            action_out = Some(TrackTableAction::Remove(idx));
                        }
                    }

                    if opts.can_reorder {
                        let down_rect = Rect::from_center_size(
                            Pos2::new(cols.reorder_right_x - 8.0, cy),
                            vec2(18.0, 18.0),
                        );
                        let up_rect = Rect::from_center_size(
                            Pos2::new(cols.reorder_right_x - 28.0, cy),
                            vec2(18.0, 18.0),
                        );
                        if idx + 1 < tracks.len() {
                            let dr = ui.interact(
                                down_rect,
                                ui.id().with((id_salt, "dn", idx)),
                                Sense::click(),
                            );
                            let a = hover_t.max(if dr.hovered() { 1.0 } else { 0.0 });
                            if a > 0.02 {
                                ui.painter().text(
                                    down_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "↓",
                                    FontId::new(11.5, FontFamily::Name(FONT_SEMIBOLD.into())),
                                    scale_alpha(tokens.ink_secondary, a),
                                );
                            }
                            if dr.clicked() {
                                action_out = Some(TrackTableAction::Reorder(idx, idx + 1));
                            }
                        }
                        if idx > 0 {
                            let ur = ui.interact(
                                up_rect,
                                ui.id().with((id_salt, "up", idx)),
                                Sense::click(),
                            );
                            let a = hover_t.max(if ur.hovered() { 1.0 } else { 0.0 });
                            if a > 0.02 {
                                ui.painter().text(
                                    up_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "↑",
                                    FontId::new(11.5, FontFamily::Name(FONT_SEMIBOLD.into())),
                                    scale_alpha(tokens.ink_secondary, a),
                                );
                            }
                            if ur.clicked() {
                                action_out = Some(TrackTableAction::Reorder(idx, idx - 1));
                            }
                        }
                    }

                    // Duration (aligned with TIME header!)
                    let dur_str = format_duration_ms(track.duration_ms);
                    let dur_g = ui.painter().layout_no_wrap(
                        dur_str,
                        FontId::new(11.5, FontFamily::Monospace),
                        tokens.ink_muted,
                    );
                    ui.painter().galley(
                        Pos2::new(cols.dur_right_x - dur_g.size().x, cy - dur_g.size().y * 0.5),
                        dur_g,
                        tokens.ink_muted,
                    );

                    // Heart button
                    let heart_rect =
                        Rect::from_center_size(Pos2::new(cols.fav_center_x, cy), vec2(20.0, 20.0));
                    let heart_resp = ui.interact(
                        heart_rect,
                        ui.id().with((id_salt, "fav", idx)),
                        Sense::click(),
                    );
                    let fav_a = if is_fav {
                        1.0
                    } else {
                        hover_t.max(if heart_resp.hovered() { 1.0 } else { 0.0 })
                    };
                    if fav_a > 0.02 {
                        draw_sf_icon(
                            ui.painter(),
                            heart_rect.shrink(3.5),
                            if is_fav { SfIcon::HeartFilled } else { SfIcon::Heart },
                            scale_alpha(
                                if is_fav { tokens.accent } else { tokens.ink_muted },
                                fav_a,
                            ),
                        );
                    }
                    if heart_resp.clicked() {
                        ctrl.toggle_favorite(track);
                    }

                    // Title + Artist (single-line truncated so titles never collide with artist)
                    let title_col = if is_current { tokens.accent } else { tokens.ink_primary };
                    let title_max_w = (cols.title_w - 8.0).max(20.0);
                    let title_g = layout_single_line_truncated(
                        ui.painter(),
                        &track.title,
                        FontId::new(13.0, FontFamily::Name(FONT_SEMIBOLD.into())),
                        title_col,
                        title_max_w,
                    );

                    if compact {
                        ui.painter().galley(
                            Pos2::new(cols.content_left_x, cy - title_g.size().y * 0.5),
                            title_g,
                            title_col,
                        );
                    } else {
                        ui.painter().galley(
                            Pos2::new(cols.content_left_x, cy - 16.0),
                            title_g,
                            title_col,
                        );
                        if !track.artist.is_empty() {
                            let art_rect = Rect::from_min_size(
                                Pos2::new(cols.content_left_x, cy + 2.0),
                                vec2(title_max_w, 16.0),
                            );
                            let art_resp = ui.interact(
                                art_rect,
                                ui.id().with((id_salt, "artist", idx)),
                                Sense::click(),
                            );
                            let acol = if art_resp.hovered() {
                                tokens.ink_primary
                            } else {
                                tokens.ink_muted
                            };
                            let ag = layout_single_line_truncated(
                                ui.painter(),
                                &track.artist,
                                FontId::new(11.5, FontFamily::Name(FONT_REGULAR.into())),
                                acol,
                                title_max_w,
                            );
                            ui.painter().galley(art_rect.min, ag, acol);
                            if art_resp.clicked() {
                                ctrl.open_artist_by_name_or_id(
                                    track.artist_id.as_deref(),
                                    &track.artist,
                                );
                            }
                        }
                    }

                    // Album column (exact X match with ALBUM header + single-line truncation)
                    if cols.show_album && !track.album.is_empty() {
                        let alb_rect = Rect::from_min_size(
                            Pos2::new(cols.album_x, cy - 8.0),
                            vec2(cols.album_w, 16.0),
                        );
                        let alb_resp = ui.interact(
                            alb_rect,
                            ui.id().with((id_salt, "album", idx)),
                            Sense::click(),
                        );
                        let al_col = if alb_resp.hovered() {
                            tokens.ink_primary
                        } else {
                            tokens.ink_muted
                        };
                        let al_g = layout_single_line_truncated(
                            ui.painter(),
                            &track.album,
                            FontId::new(12.0, FontFamily::Name(FONT_REGULAR.into())),
                            al_col,
                            cols.album_w,
                        );
                        ui.painter().galley(alb_rect.min, al_g, al_col);
                        if alb_resp.clicked() {
                            ctrl.open_album_by_name_or_id(
                                track.album_id.as_deref(),
                                &track.album,
                            );
                        }
                    }
                }
            });
        });

    action_out
}

pub fn show_context_menu(
    ctx: &egui::Context,
    ctrl: &mut AppController,
    tokens: &ThemeTokens,
) {
    let Some(menu) = ctrl.context_menu.clone() else {
        return;
    };

    let mut close = false;
    egui::Area::new(egui::Id::new("track_context_menu"))
        .fixed_pos(menu.pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(tokens.bg_elevated)
                .stroke(Stroke::new(1.0_f32, tokens.hairline_strong))
                .corner_radius(10.0)
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_width(190.0);
                    if ui.button("Play Now").clicked() {
                        ctrl.play_single(menu.track.clone());
                        close = true;
                    }
                    if ui.button("Play Next").clicked() {
                        ctrl.add_to_queue(menu.track.clone(), true);
                        close = true;
                    }
                    if ui.button("Add to Up Next").clicked() {
                        ctrl.add_to_queue(menu.track.clone(), false);
                        close = true;
                    }
                    ui.separator();
                    let fav_label = if ctrl.favorites.contains(&menu.track.id) {
                        "Remove Favorite"
                    } else {
                        "Favorite Track"
                    };
                    if ui.button(fav_label).clicked() {
                        ctrl.toggle_favorite(&menu.track);
                        close = true;
                    }
                    if !menu.track.artist.is_empty() && ui.button("Go to Artist").clicked() {
                        ctrl.open_artist_by_name_or_id(
                            menu.track.artist_id.as_deref(),
                            &menu.track.artist,
                        );
                        close = true;
                    }
                    if !menu.track.album.is_empty() && ui.button("Go to Album").clicked() {
                        ctrl.open_album_by_name_or_id(
                            menu.track.album_id.as_deref(),
                            &menu.track.album,
                        );
                        close = true;
                    }

                    // Add to Playlist quick list
                    if !ctrl.library_playlists.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new("Add to Playlist")
                                .size(11.0)
                                .color(tokens.ink_muted),
                        );
                        let pls: Vec<(String, String)> = ctrl
                            .library_playlists
                            .iter()
                            .take(6)
                            .map(|p| {
                                (
                                    p.id.clone(),
                                    p.attributes
                                        .get("name")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("Playlist")
                                        .to_string(),
                                )
                            })
                            .collect();
                        for (pid, pname) in pls {
                            if ui.button(format!("+ {pname}")).clicked() {
                                ctrl.add_track_to_playlist(pid, menu.track.clone());
                                close = true;
                            }
                        }
                    }
                });
        });

    if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ctrl.context_menu = None;
    }
}

pub fn show_playlist_modal(
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
) {
    let Some(mut modal) = ctrl.playlist_modal.take() else {
        return;
    };

    let mut submit = false;
    let mut cancel = false;

    egui::Window::new(if modal.is_edit {
        "Edit Playlist"
    } else {
        "New Playlist"
    })
    .collapsible(false)
    .resizable(false)
    .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
    .default_width(420.0)
    .max_width(420.0)
    .min_size(vec2(420.0, 260.0))
    .frame(
        Frame::NONE
            .fill(tokens.bg_elevated)
            .stroke(Stroke::new(1.0_f32, tokens.hairline_strong))
            .corner_radius(12.0)
            .inner_margin(Margin::same(20)),
    )
    .show(ctx, |ui| {
        ui.set_width(380.0);
        ui.horizontal(|ui| {
            // Cover preview
            let preview_url = modal
                .artwork_data_url
                .as_deref()
                .or(if !modal.remove_cover {
                    modal.existing_artwork_url.as_deref()
                } else {
                    None
                })
                .unwrap_or("")
                .to_string();
            let (art_rect, _) = ui.allocate_exact_size(vec2(80.0, 80.0), Sense::hover());
            paint_artwork_image(ui, art_rect, &preview_url, 256, 10.0, textures, tokens);

            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Cover Artwork")
                        .font(FontId::new(12.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(tokens.ink_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Choose Image…").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif"])
                            .pick_file()
                        {
                            match read_and_encode_cover_image(&path) {
                                Ok(data_url) => {
                                    modal.artwork_data_url = Some(data_url);
                                    modal.remove_cover = false;
                                    modal.error = None;
                                }
                                Err(err) => {
                                    modal.error = Some(err);
                                }
                            }
                        }
                    }
                    if !preview_url.is_empty() && ui.button("Remove").clicked() {
                        modal.artwork_data_url = None;
                        modal.remove_cover = true;
                    }
                });
            });
        });

        ui.add_space(12.0);
        ui.label(
            RichText::new("Name")
                .font(FontId::new(12.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                .color(tokens.ink_secondary),
        );
        ui.add_space(4.0);
        styled_text_input(
            ui,
            "playlist_modal_name",
            &mut modal.name,
            "Late Night Focus…",
            StyledInputOptions::default(),
            tokens,
        );

        ui.add_space(12.0);
        ui.label(
            RichText::new("Description")
                .font(FontId::new(12.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                .color(tokens.ink_secondary),
        );
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::multiline(&mut modal.description)
                .desired_rows(3)
                .hint_text("Optional playlist notes…")
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10, 8)),
        );

        if let Some(ref err) = modal.error {
            ui.add_space(8.0);
            ui.label(RichText::new(err).size(12.0).color(tokens.danger));
        }

        ui.add_space(14.0);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save_label = if modal.saving {
                    "Saving…"
                } else if modal.is_edit {
                    "Save Changes"
                } else {
                    "Create Playlist"
                };
                let btn = egui::Button::new(
                    RichText::new(save_label)
                        .font(FontId::new(13.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(Color32::WHITE),
                )
                .fill(tokens.accent)
                .corner_radius(8.0);
                if ui
                    .add_enabled(!modal.saving && !modal.name.trim().is_empty(), btn)
                    .clicked()
                {
                    submit = true;
                }
            });
        });
    });

    if cancel {
        ctrl.playlist_modal = None;
    } else {
        ctrl.playlist_modal = Some(modal);
        if submit {
            ctrl.submit_playlist_modal();
        }
    }
}

fn read_and_encode_cover_image(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed reading image: {e}"))?;
    let img = image::load_from_memory(&bytes).map_err(|e| format!("Unsupported image: {e}"))?;
    let resized = img.resize(512, 512, FilterType::Triangle);
    let mut out = Vec::new();
    resized
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
        .map_err(|e| format!("Failed encoding JPEG: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&out);
    Ok(format!("data:image/jpeg;base64,{b64}"))
}

pub fn show_equalizer_modal(
    ctx: &egui::Context,
    ctrl: &mut AppController,
    tokens: &ThemeTokens,
) {
    if !ctrl.is_eq_open {
        return;
    }
    let mut open = ctrl.is_eq_open;
    let drm_blocked = ctrl.eq_drm_status.as_ref().is_some_and(|(b, _)| *b);

    egui::Window::new("Audio & 10-Band Equalizer")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .default_width(560.0)
        .max_width(560.0)
        .min_size(vec2(560.0, 320.0))
        .frame(
            Frame::NONE
                .fill(tokens.bg_elevated)
                .stroke(Stroke::new(1.0_f32, tokens.hairline_strong))
                .corner_radius(12.0)
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.set_width(520.0);
            // Explicit Widevine EME / EqStatus notice
            if let Some((blocked, ref detail)) = ctrl.eq_drm_status {
                Frame::NONE
                    .fill(if blocked {
                        Color32::from_rgba_unmultiplied(245, 158, 11, 28)
                    } else {
                        tokens.bg_secondary
                    })
                    .stroke(Stroke::new(1.0_f32, tokens.hairline))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(detail).size(12.0).color(tokens.ink_secondary));
                    });
                ui.add_space(10.0);
            } else {
                Frame::NONE
                    .fill(tokens.bg_secondary)
                    .stroke(Stroke::new(1.0_f32, tokens.hairline))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "Widevine DRM streams bypass Web Audio DSP filters by CDM policy; output device routing remains active and EQ presets are saved.",
                            )
                            .size(12.0)
                            .color(tokens.ink_secondary),
                        );
                    });
                ui.add_space(10.0);
            }

            if ctrl.settings.eq_gains.len() != 10 {
                ctrl.settings.eq_gains = vec![0.0; 10];
            }

            // Presets row
            ui.horizontal_wrapped(|ui| {
                for (name, gains) in EQ_PRESETS {
                    let active = ctrl
                        .settings
                        .eq_gains
                        .iter()
                        .zip(gains.iter())
                        .all(|(a, b)| (a - b).abs() < 0.05);
                    let btn = egui::Button::new(
                        RichText::new(name)
                            .size(11.5)
                            .color(if active { Color32::WHITE } else { tokens.ink_primary }),
                    )
                    .fill(if active { tokens.accent } else { tokens.bg_secondary })
                    .corner_radius(999.0);
                    if ui.add_enabled(!drm_blocked, btn).clicked() {
                        let mut next = ctrl.settings.clone();
                        next.eq_gains = gains.to_vec();
                        ctrl.update_settings(next);
                    }
                }
            });

            ui.add_space(14.0);

            // 10-band vertical sliders
            let mut changed = false;
            ui.columns(10, |cols| {
                for (i, col) in cols.iter_mut().enumerate() {
                    col.vertical_centered(|ui| {
                        let val = &mut ctrl.settings.eq_gains[i];
                        ui.label(
                            RichText::new(format!("{:+.0}", *val))
                                .font(FontId::new(10.5, FontFamily::Monospace))
                                .color(tokens.ink_muted),
                        );
                        ui.add_enabled_ui(!drm_blocked, |ui| {
                            if ui
                                .add(
                                    egui::Slider::new(val, -12.0..=12.0)
                                        .vertical()
                                        .show_value(false),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        ui.label(
                            RichText::new(EQ_BANDS[i])
                                .font(FontId::new(10.5, FontFamily::Monospace))
                                .color(tokens.ink_muted),
                        );
                    });
                }
            });

            if changed {
                let next = ctrl.settings.clone();
                ctrl.update_settings(next);
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            // Output device selector (vertically centered)
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new("Output Device:")
                            .size(12.5)
                            .color(tokens.ink_secondary),
                    );
                    let selected_label = if ctrl.settings.audio_output_device_id.is_empty() {
                        "System Default Output".to_string()
                    } else {
                        ctrl.output_devices
                            .iter()
                            .find(|d| d.device_id == ctrl.settings.audio_output_device_id)
                            .map(|d| d.label.clone())
                            .unwrap_or_else(|| "Saved Output Device".into())
                    };

                    egui::ComboBox::from_id_salt("eq_output_device")
                        .selected_text(selected_label)
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut ctrl.settings.audio_output_device_id,
                                    String::new(),
                                    "System Default Output",
                                )
                                .clicked()
                            {
                                let next = ctrl.settings.clone();
                                ctrl.update_settings(next);
                            }
                            for dev in ctrl.output_devices.clone() {
                                if ui
                                    .selectable_value(
                                        &mut ctrl.settings.audio_output_device_id,
                                        dev.device_id.clone(),
                                        &dev.label,
                                    )
                                    .clicked()
                                {
                                    let next = ctrl.settings.clone();
                                    ctrl.update_settings(next);
                                }
                            }
                        });

                    if ui.button("Refresh").clicked() {
                        ctrl.dispatch_drm_commands(vec![DrmCommand::ListOutputDevices]);
                    }
                },
            );
        });

    ctrl.is_eq_open = open;
}

pub fn show_toasts(ctx: &egui::Context, ctrl: &AppController, tokens: &ThemeTokens) {
    if ctrl.toasts.is_empty() {
        return;
    }

    let now = Instant::now();
    let mut animating = false;
    let mut next_wake: Option<Duration> = None;

    for toast in &ctrl.toasts {
        let elapsed = now.duration_since(toast.created_at).as_secs_f32();
        if elapsed < 0.22 || elapsed >= 4.18 {
            animating = true;
        } else {
            let until_exit = Duration::from_secs_f32((4.20 - elapsed).max(0.05));
            next_wake = Some(match next_wake {
                Some(cur) => cur.min(until_exit),
                None => until_exit,
            });
        }
    }
    if animating {
        ctx.request_repaint_after(Duration::from_millis(16));
    } else if let Some(delay) = next_wake {
        ctx.request_repaint_after(delay);
    }

    egui::Area::new(egui::Id::new("sonora_toasts"))
        .anchor(egui::Align2::RIGHT_TOP, vec2(-18.0, 54.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_max_width(320.0);
            for toast in &ctrl.toasts {
                let elapsed = now.duration_since(toast.created_at).as_secs_f32();
                let enter_t = ease_out_apple((elapsed / 0.20).clamp(0.0, 1.0));
                let exit_t = if elapsed > 4.20 {
                    ease_out_apple(((4.50 - elapsed) / 0.30).clamp(0.0, 1.0))
                } else {
                    1.0
                };
                let alpha = (enter_t * exit_t).clamp(0.0, 1.0);
                let slide_y = (1.0 - enter_t) * 14.0;

                if slide_y > 0.1 {
                    ui.add_space(slide_y);
                }

                let border_col = if toast.is_error {
                    scale_alpha(tokens.danger, alpha)
                } else {
                    scale_alpha(tokens.hairline_strong, alpha)
                };
                Frame::NONE
                    .fill(scale_alpha(tokens.bg_elevated, alpha))
                    .stroke(Stroke::new(1.0_f32, border_col))
                    .corner_radius(10.0)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        let title_col = if toast.is_error {
                            scale_alpha(tokens.danger, alpha)
                        } else {
                            scale_alpha(tokens.ink_primary, alpha)
                        };
                        ui.label(
                            RichText::new(&toast.title)
                                .font(FontId::new(12.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                                .color(title_col),
                        );
                        if let Some(ref det) = toast.detail {
                            ui.label(
                                RichText::new(det)
                                    .size(11.5)
                                    .color(scale_alpha(tokens.ink_muted, alpha)),
                            );
                        }
                    });
                ui.add_space(6.0);
            }
        });
}
