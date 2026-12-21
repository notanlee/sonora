use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::{
    animate_bool, lerp_color, lerp_f32, scale_alpha, FontManager, ThemeTokens, FONT_REGULAR,
    FONT_SEMIBOLD,
};
use crate::views::components::{format_clock_secs, paint_artwork_image};
use egui::{
    vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke,
};
use sonora_core::models::RepeatMode;

#[derive(Debug, Clone, Copy)]
pub(crate) struct PlayerBarLayoutMetrics {
    pub left_w: f32,
    pub center_w: f32,
    pub right_w: f32,
    pub art_dim: f32,
    pub left_gap: f32,
    pub fav_size: f32,
    pub text_max_w: f32,
    pub center_sm: f32,
    pub center_md: f32,
    pub center_pp: f32,
    pub center_gap: f32,
    pub right_btn: f32,
    pub right_mute: f32,
    pub right_gap: f32,
    pub slider_w: f32,
}

pub(crate) fn compute_player_bar_layout(row_w: f32) -> PlayerBarLayoutMetrics {
    let row_w = row_w.max(1.0);
    if row_w < 700.0 {
        let center_sm: f32 = 24.0;
        let center_md: f32 = 26.0;
        let center_pp: f32 = 32.0;
        let center_gap: f32 = 2.0;
        let controls_w = center_sm * 3.0 + center_md * 2.0 + center_pp + 5.0 * center_gap; // 166.0
        let center_w = (controls_w + 6.0).min((row_w * 0.36).max(controls_w));

        let right_btn: f32 = 24.0;
        let right_mute: f32 = 24.0;
        let right_gap: f32 = 2.0;
        let slider_w = (row_w * 0.065).clamp(30.0, 44.0);
        let needed_right = right_btn * 5.0 + right_mute + 6.0 * right_gap + slider_w; // ~190.0
        let right_w = needed_right.min((row_w - center_w).max(0.0));
        let left_w = (row_w - center_w - right_w).max(0.0);

        let art_dim = 36.0;
        let left_gap = 5.0;
        let fav_size = 24.0;
        let text_max_w = (left_w - art_dim - fav_size - 2.0 * left_gap).max(28.0);

        PlayerBarLayoutMetrics {
            left_w,
            center_w,
            right_w,
            art_dim,
            left_gap,
            fav_size,
            text_max_w,
            center_sm,
            center_md,
            center_pp,
            center_gap,
            right_btn,
            right_mute,
            right_gap,
            slider_w,
        }
    } else {
        let left_w = (row_w * 0.32).floor();
        let center_w = (row_w * 0.36).floor();
        let right_w = (row_w - left_w - center_w).max(0.0);

        let art_dim = 40.0;
        let left_gap = 8.0;
        let fav_size = 26.0;
        let text_max_w = (left_w - art_dim - fav_size - 2.0 * left_gap).max(56.0);

        let right_btn = 28.0;
        let right_mute = 26.0;
        let right_gap = 4.0;
        let fixed_right = right_btn * 5.0 + right_mute + 6.0 * right_gap;
        let max_slider = (right_w - fixed_right).max(32.0);
        let slider_w = (right_w * 0.24).clamp(44.0, 76.0).min(max_slider);

        PlayerBarLayoutMetrics {
            left_w,
            center_w,
            right_w,
            art_dim,
            left_gap,
            fav_size,
            text_max_w,
            center_sm: 28.0,
            center_md: 30.0,
            center_pp: 36.0,
            center_gap: 6.0,
            right_btn,
            right_mute,
            right_gap,
            slider_w,
        }
    }
}

pub fn show_player_bar(
    parent_ui: &mut egui::Ui,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    let ctx = &parent_ui.ctx().clone();
    let is_docked = ctrl.settings.player_bar_layout == "docked";
    let bar_h = if is_docked { 76.0 } else { 88.0 };

    let outer_frame = Frame::NONE
        .fill(tokens.bg_primary)
        .inner_margin(if is_docked {
            Margin::ZERO
        } else {
            Margin::symmetric(18, 8)
        });

    egui::Panel::bottom("sonora_player_bar")
        .exact_size(bar_h)
        .show_separator_line(false)
        .frame(outer_frame)
        .show_inside(parent_ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
            let inner_frame = Frame::NONE
                .fill(tokens.bg_player_bar)
                .stroke(Stroke::new(1.0_f32, tokens.hairline_strong))
                .corner_radius(if is_docked { 0.0 } else { 14.0 })
                .inner_margin(Margin::symmetric(16, 6));

            inner_frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                // Scrub bar across top with animated track expansion (3px -> 5px) & thumb scale-in
                let dur = ctrl.playback.duration_secs;
                let pos = ctrl.playback.position_secs;
                let progress = if dur > 0.0 {
                    (pos / dur).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };

                let scrub_w = ui.available_width();
                let (scrub_rect, scrub_resp) =
                    ui.allocate_exact_size(vec2(scrub_w, 10.0), Sense::click_and_drag());
                let scrub_t = animate_bool(
                    ctx,
                    ui.id().with("pbar_scrub_hov"),
                    scrub_resp.hovered() || scrub_resp.dragged(),
                    0.14,
                );
                let half_h = lerp_f32(1.5, 2.5, scrub_t);
                let track_rect = Rect::from_min_max(
                    Pos2::new(scrub_rect.min.x, scrub_rect.center().y - half_h),
                    Pos2::new(scrub_rect.max.x, scrub_rect.center().y + half_h),
                );
                ui.painter()
                    .rect_filled(track_rect, half_h, tokens.hairline_strong);
                let fill_w = track_rect.width() * progress;
                let fill_rect =
                    Rect::from_min_size(track_rect.min, vec2(fill_w, track_rect.height()));
                ui.painter().rect_filled(fill_rect, half_h, tokens.accent);
                if scrub_t > 0.02 {
                    let thumb_x = track_rect.min.x + fill_w;
                    ui.painter().circle_filled(
                        Pos2::new(thumb_x, track_rect.center().y),
                        5.5 * scrub_t,
                        scale_alpha(tokens.accent, scrub_t),
                    );
                }
                if (scrub_resp.clicked() || scrub_resp.dragged()) && dur > 0.0 {
                    if let Some(pointer) = scrub_resp.interact_pointer_pos() {
                        let ratio = ((pointer.x - track_rect.min.x) / track_rect.width().max(1.0))
                            .clamp(0.0, 1.0) as f64;
                        ctrl.seek(ratio * dur);
                    }
                }

                ui.add_space(1.0);

                // Three strictly partitioned, non-overlapping columns adapted for compact zoom/window widths
                let row_w = ui.available_width().max(1.0);
                let row_h = 40.0;
                let (full_row_rect, _) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::hover());
                let m = compute_player_bar_layout(row_w);

                let left_rect = Rect::from_min_size(full_row_rect.min, vec2(m.left_w, row_h));
                let center_rect = Rect::from_min_size(
                    Pos2::new(left_rect.max.x, full_row_rect.min.y),
                    vec2(m.center_w, row_h),
                );
                let right_rect = Rect::from_min_size(
                    Pos2::new(center_rect.max.x, full_row_rect.min.y),
                    vec2(m.right_w, row_h),
                );

                // Left column: Artwork + Title/Artist/Clock + Favorite
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(left_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.set_clip_rect(left_rect);
                        ui.spacing_mut().item_spacing.x = m.left_gap;
                        let cur_track = ctrl.playback.current_track.clone();
                        let art_url = cur_track
                            .as_ref()
                            .map(|t| t.artwork_url.as_str())
                            .unwrap_or("");
                        let (art_rect, art_resp) =
                            ui.allocate_exact_size(vec2(m.art_dim, m.art_dim), Sense::click());
                        paint_artwork_image(ui, art_rect, art_url, 128, 8.0, textures, tokens);
                        if art_resp.on_hover_text("Open Cinema Mode").clicked()
                            && cur_track.is_some()
                        {
                            ctrl.is_cinema_open = true;
                        }

                        if let Some(ref track) = cur_track {
                            fonts.ensure_glyphs_for_text(ctx, &track.title);
                            fonts.ensure_glyphs_for_text(ctx, &track.artist);
                            ui.allocate_ui_with_layout(
                                vec2(m.text_max_w, row_h),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_max_width(m.text_max_w);
                                    let title_lbl = ui.add(
                                        egui::Label::new(
                                            RichText::new(&track.title)
                                                .font(FontId::new(
                                                    13.0,
                                                    FontFamily::Name(FONT_SEMIBOLD.into()),
                                                ))
                                                .color(tokens.ink_primary),
                                        )
                                        .truncate()
                                        .sense(Sense::click()),
                                    );
                                    if title_lbl.clicked() {
                                        ctrl.open_album_by_name_or_id(
                                            track.album_id.as_deref(),
                                            &track.album,
                                        );
                                    }

                                    // Reserve/right-align clock FIRST so long artist names truncate cleanly
                                    ui.allocate_ui_with_layout(
                                        vec2(m.text_max_w, 16.0),
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} / {}",
                                                    format_clock_secs(pos),
                                                    format_clock_secs(dur)
                                                ))
                                                .font(FontId::new(10.5, FontFamily::Monospace))
                                                .color(tokens.ink_muted),
                                            );
                                            ui.with_layout(
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    let art_lbl = ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&track.artist)
                                                                .font(FontId::new(
                                                                    11.5,
                                                                    FontFamily::Name(
                                                                        FONT_REGULAR.into(),
                                                                    ),
                                                                ))
                                                                .color(tokens.ink_muted),
                                                        )
                                                        .truncate()
                                                        .sense(Sense::click()),
                                                    );
                                                    if art_lbl.clicked() {
                                                        ctrl.open_artist_by_name_or_id(
                                                            track.artist_id.as_deref(),
                                                            &track.artist,
                                                        );
                                                    }
                                                },
                                            );
                                        },
                                    );
                                },
                            );

                            let is_fav = ctrl.favorites.contains(&track.id);
                            if player_icon_btn(
                                ui,
                                "pbar_fav",
                                if is_fav {
                                    SfIcon::HeartFilled
                                } else {
                                    SfIcon::Heart
                                },
                                if is_fav { "Unfavorite" } else { "Favorite" },
                                is_fav,
                                m.fav_size,
                                tokens,
                            ) {
                                ctrl.toggle_favorite(track);
                            }
                        } else {
                            ui.vertical(|ui| {
                                ui.set_max_width((m.left_w - m.art_dim - m.left_gap).max(40.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("Ready to Play")
                                            .font(FontId::new(
                                                13.0,
                                                FontFamily::Name(FONT_SEMIBOLD.into()),
                                            ))
                                            .color(tokens.ink_primary),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("Select a track from Apple Music")
                                            .size(11.5)
                                            .color(tokens.ink_muted),
                                    )
                                    .truncate(),
                                );
                            });
                        }
                    },
                );

                // Center column: Transport controls centered cleanly inside center_rect
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(center_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.set_clip_rect(center_rect);
                        ui.spacing_mut().item_spacing.x = m.center_gap;
                        let controls_w = m.center_sm * 3.0
                            + m.center_md * 2.0
                            + m.center_pp
                            + 5.0 * m.center_gap;
                        let lead = ((center_rect.width() - controls_w) * 0.5).max(0.0);
                        if lead > 0.0 {
                            ui.add_space(lead);
                        }

                        if player_icon_btn(
                            ui,
                            "pbar_shuffle",
                            SfIcon::Shuffle,
                            "Shuffle",
                            ctrl.playback.shuffle,
                            m.center_sm,
                            tokens,
                        ) {
                            ctrl.toggle_shuffle();
                        }
                        if player_icon_btn(
                            ui,
                            "pbar_prev",
                            SfIcon::SkipBack,
                            "Previous",
                            false,
                            m.center_md,
                            tokens,
                        ) {
                            ctrl.previous_track();
                        }

                        // Primary Play/Pause circle with hover (1.06) & press (0.93) scale feedback
                        let (pp_rect, pp_resp) =
                            ui.allocate_exact_size(vec2(m.center_pp, m.center_pp), Sense::click());
                        let pp_hov = animate_bool(
                            ctx,
                            ui.id().with("pbar_pp_hov"),
                            pp_resp.hovered(),
                            0.14,
                        );
                        let pp_prs = animate_bool(
                            ctx,
                            ui.id().with("pbar_pp_prs"),
                            pp_resp.is_pointer_button_down_on(),
                            0.09,
                        );
                        let pp_scale =
                            lerp_f32(1.0, 1.06, pp_hov) * lerp_f32(1.0, 0.93, pp_prs);
                        let pp_bg = if tokens.is_dark {
                            Color32::WHITE
                        } else {
                            tokens.ink_primary
                        };
                        let pp_fg = if tokens.is_dark {
                            Color32::from_rgb(20, 20, 22)
                        } else {
                            Color32::WHITE
                        };
                        let base_r = (m.center_pp * 0.5) - 0.5;
                        ui.painter()
                            .circle_filled(pp_rect.center(), base_r * pp_scale, pp_bg);
                        let icon_side = m.center_pp * 0.44 * pp_scale;
                        let icon_rect =
                            Rect::from_center_size(pp_rect.center(), vec2(icon_side, icon_side));
                        draw_sf_icon(
                            ui.painter(),
                            icon_rect,
                            if ctrl.playback.is_playing {
                                SfIcon::Pause
                            } else {
                                SfIcon::Play
                            },
                            pp_fg,
                        );
                        if pp_resp
                            .on_hover_text(if ctrl.playback.is_playing {
                                "Pause"
                            } else {
                                "Play"
                            })
                            .clicked()
                        {
                            ctrl.toggle_play_pause();
                        }

                        if player_icon_btn(
                            ui,
                            "pbar_next",
                            SfIcon::SkipForward,
                            "Next",
                            false,
                            m.center_md,
                            tokens,
                        ) {
                            ctrl.next_track();
                        }

                        let rep_icon = if ctrl.playback.repeat == RepeatMode::One {
                            SfIcon::RepeatOne
                        } else {
                            SfIcon::Repeat
                        };
                        if player_icon_btn(
                            ui,
                            "pbar_repeat",
                            rep_icon,
                            "Repeat",
                            ctrl.playback.repeat != RepeatMode::Off,
                            m.center_sm,
                            tokens,
                        ) {
                            ctrl.cycle_repeat();
                        }
                        if player_icon_btn(
                            ui,
                            "pbar_infinity",
                            SfIcon::Infinity,
                            "Autoplay",
                            ctrl.playback.autoplay,
                            m.center_sm,
                            tokens,
                        ) {
                            ctrl.toggle_autoplay();
                        }
                    },
                );

                // Right column: EQ, Lyrics, Queue, Cinema, Mini-Player, Volume
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(right_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                    |ui| {
                        ui.set_clip_rect(right_rect);
                        ui.spacing_mut().item_spacing.x = m.right_gap;
                        let mut vol = if ctrl.playback.is_muted {
                            0.0
                        } else {
                            ctrl.playback.volume
                        };
                        let mut vol_changed = false;
                        ui.allocate_ui(vec2(m.slider_w, 20.0), |ui| {
                            let slider = egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false);
                            if ui.add(slider).changed() {
                                vol_changed = true;
                            }
                        });
                        if vol_changed {
                            ctrl.set_volume(vol);
                        }
                        if player_icon_btn(
                            ui,
                            "pbar_mute",
                            if ctrl.playback.is_muted || ctrl.playback.volume <= 0.001 {
                                SfIcon::SpeakerMuted
                            } else {
                                SfIcon::Speaker
                            },
                            "Mute / Unmute",
                            false,
                            m.right_mute,
                            tokens,
                        ) {
                            ctrl.toggle_mute();
                        }

                        if player_icon_btn(
                            ui,
                            "pbar_mini",
                            SfIcon::MiniPlayer,
                            "Mini-Player",
                            ctrl.is_mini_player_open,
                            m.right_btn,
                            tokens,
                        ) {
                            ctrl.is_mini_player_open = !ctrl.is_mini_player_open;
                        }
                        if player_icon_btn(
                            ui,
                            "pbar_cinema",
                            SfIcon::Cinema,
                            "Cinema Mode",
                            ctrl.is_cinema_open,
                            m.right_btn,
                            tokens,
                        ) {
                            ctrl.is_cinema_open = !ctrl.is_cinema_open;
                        }
                        if player_icon_btn(
                            ui,
                            "pbar_queue",
                            SfIcon::Queue,
                            "Up Next Queue",
                            ctrl.is_queue_open,
                            m.right_btn,
                            tokens,
                        ) {
                            ctrl.is_queue_open = !ctrl.is_queue_open;
                            if ctrl.is_queue_open {
                                ctrl.is_lyrics_open = false;
                            }
                        }
                        if player_icon_btn(
                            ui,
                            "pbar_lyrics",
                            SfIcon::Lyrics,
                            "Synced Lyrics",
                            ctrl.is_lyrics_open,
                            m.right_btn,
                            tokens,
                        ) {
                            ctrl.is_lyrics_open = !ctrl.is_lyrics_open;
                            if ctrl.is_lyrics_open {
                                ctrl.is_queue_open = false;
                            }
                        }
                        if player_icon_btn(
                            ui,
                            "pbar_eq",
                            SfIcon::Equalizer,
                            "Audio & Equalizer",
                            ctrl.is_eq_open,
                            m.right_btn,
                            tokens,
                        ) {
                            ctrl.is_eq_open = !ctrl.is_eq_open;
                        }
                    },
                );
            });
        });
}

fn player_icon_btn(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: SfIcon,
    tooltip: &str,
    active: bool,
    size: f32,
    tokens: &ThemeTokens,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let id = ui.id().with(id_salt);
    let act_t = animate_bool(ui.ctx(), id.with("act"), active, 0.14);
    let hov_t = animate_bool(ui.ctx(), id.with("hov"), resp.hovered(), 0.12);
    let prs_t = animate_bool(
        ui.ctx(),
        id.with("prs"),
        resp.is_pointer_button_down_on(),
        0.09,
    );

    if hov_t > 0.01 && act_t < 0.99 {
        ui.painter().rect_filled(
            rect,
            7.0,
            scale_alpha(tokens.bg_card_hover, hov_t * (1.0 - act_t)),
        );
    }
    if act_t > 0.01 {
        ui.painter()
            .rect_filled(rect, 7.0, scale_alpha(tokens.accent_soft, act_t));
    }

    let idle_col = lerp_color(tokens.ink_secondary, tokens.ink_primary, hov_t);
    let color = lerp_color(idle_col, tokens.accent, act_t);
    let shrink = size * (0.25 + 0.03 * prs_t);
    draw_sf_icon(ui.painter(), rect.shrink(shrink), icon, color);
    resp.on_hover_text(tooltip).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_player_bar_fits_at_880px_150pct_zoom() {
        let m = compute_player_bar_layout(518.67);
        assert!((m.left_w + m.center_w + m.right_w - 518.67).abs() < 0.05);
        let left_used = m.art_dim + m.fav_size + 2.0 * m.left_gap + m.text_max_w;
        assert!(left_used <= m.left_w + 0.01);
        let center_used =
            m.center_sm * 3.0 + m.center_md * 2.0 + m.center_pp + 5.0 * m.center_gap;
        assert!(center_used <= m.center_w + 0.01);
        let right_used = m.right_btn * 5.0 + m.right_mute + 6.0 * m.right_gap + m.slider_w;
        assert!(right_used <= m.right_w + 0.01);
    }
}
