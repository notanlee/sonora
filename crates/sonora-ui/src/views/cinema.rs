use crate::controller::AppController;
use crate::textures::{TextureCache, VideoTextureSlot};
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::tokens::{color32_with_alpha, rgb_to_color32};
use crate::theme::{
    animate_bool, lerp_f32, scale_alpha, FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD,
};
use crate::views::components::{format_clock_secs, paint_artwork_image};
use crate::views::lyrics_panel::{show_lyrics_body, LyricsPanelUiState};
use egui::{
    vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, ViewportCommand,
};
use sonora_platform::video_decoder::VideoTargetAspect;

#[allow(clippy::too_many_arguments)]
pub fn show_cinema_mode(
    parent_ui: &mut egui::Ui,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    cinema_video: &mut VideoTextureSlot,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
    lyrics_ui: &mut LyricsPanelUiState,
    show_lyrics: &mut bool,
) {
    let ctx = &parent_ui.ctx().clone();
    if !ctrl.is_cinema_open {
        cinema_video.release();
        return;
    }

    let Some(track) = ctrl.playback.current_track.clone() else {
        cinema_video.release();
        ctrl.is_cinema_open = false;
        return;
    };

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ctrl.is_cinema_open = false;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        cinema_video.release();
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
        let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!is_fs));
    }

    fonts.ensure_glyphs_for_text(ctx, &track.title);
    fonts.ensure_glyphs_for_text(ctx, &track.artist);

    if !track.artwork_url.is_empty() {
        if let Some((_, hue)) = textures.get_or_request(ctx, &track.artwork_url, 512) {
            ctrl.set_target_palette(
                format!("cinema:{}", track.id),
                hue.primary,
                hue.secondary,
                hue.temperature,
            );
        }
    }

    let is_dark = ctrl.is_dark_mode();
    let video_frame = cinema_video.update(
        ctx,
        track.animated_video_url.as_deref(),
        VideoTargetAspect::Square1x1,
        is_dark,
        is_dark,
        ctrl.settings.animated_artwork,
    );
    if let Some((_, Some(vpal))) = &video_frame {
        ctrl.set_target_palette(
            format!("cinema-vid:{}:{:.1}", track.id, vpal.temperature),
            vpal.primary,
            vpal.secondary,
            vpal.temperature,
        );
    }

    let pal = ctrl.palette_current;
    let bg_col = rgb_to_color32(pal.header_bg_top);
    let fg_primary = rgb_to_color32(pal.fg_primary);
    let fg_secondary = rgb_to_color32(pal.fg_secondary);
    let fg_muted = rgb_to_color32(pal.fg_muted);

    egui::CentralPanel::default()
        .frame(
            Frame::NONE
                .fill(bg_col)
                .inner_margin(Margin::symmetric(28, 18)),
        )
        .show_inside(parent_ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            // Top bar
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("NOW PLAYING")
                        .font(FontId::new(11.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (cr, cresp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                    ui.painter()
                        .circle_filled(cr.center(), 15.0, color32_with_alpha(fg_primary, 22));
                    draw_sf_icon(ui.painter(), cr.shrink(8.0), SfIcon::Close, fg_primary);
                    if cresp.on_hover_text("Exit Cinema Mode (Esc)").clicked() {
                        ctrl.is_cinema_open = false;
                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                    }

                    let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                    let fs_btn = egui::Button::new(
                        RichText::new(if is_fs { "Windowed" } else { "Fullscreen" })
                            .size(12.0)
                            .color(fg_primary),
                    )
                    .fill(color32_with_alpha(fg_primary, 22))
                    .corner_radius(999.0);
                    if ui.add(fs_btn).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!is_fs));
                    }

                    let lyr_btn = egui::Button::new(
                        RichText::new("Lyrics")
                            .size(12.0)
                            .color(if *show_lyrics { Color32::WHITE } else { fg_primary }),
                    )
                    .fill(if *show_lyrics {
                        tokens.accent
                    } else {
                        color32_with_alpha(fg_primary, 22)
                    })
                    .corner_radius(999.0);
                    if ui.add(lyr_btn).clicked() {
                        *show_lyrics = !*show_lyrics;
                    }
                });
            });

            ui.add_space(16.0);

            let avail = ui.available_size();
            let split = *show_lyrics && avail.x > 760.0;

            if split {
                ui.columns(2, |cols| {
                    cols[0].vertical_centered(|ui| {
                        let art_dim = (avail.y * 0.56).clamp(220.0, 420.0);
                        show_cinema_left_column(
                            ui,
                            ctx,
                            ctrl,
                            textures,
                            &video_frame,
                            &track,
                            art_dim,
                            fg_primary,
                            fg_secondary,
                            fg_muted,
                            tokens,
                        );
                    });

                    Frame::NONE
                        .fill(color32_with_alpha(fg_primary, 10))
                        .stroke(Stroke::new(1.0_f32, color32_with_alpha(fg_primary, 24)))
                        .corner_radius(14.0)
                        .inner_margin(Margin::same(18))
                        .show(&mut cols[1], |ui| {
                            ui.set_height((avail.y - 28.0).max(260.0));
                            show_lyrics_body(
                                ui,
                                ctx,
                                ctrl,
                                tokens,
                                fonts,
                                lyrics_ui,
                                true,
                                fg_primary,
                                fg_muted,
                            );
                        });
                });
            } else {
                ui.vertical_centered(|ui| {
                    let art_dim = (avail.y * 0.52).clamp(220.0, 440.0);
                    show_cinema_left_column(
                        ui,
                        ctx,
                        ctrl,
                        textures,
                        &video_frame,
                        &track,
                        art_dim,
                        fg_primary,
                        fg_secondary,
                        fg_muted,
                        tokens,
                    );
                });
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn show_cinema_left_column(
    ui: &mut egui::Ui,
    _ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    video_frame: &Option<(egui::TextureHandle, Option<sonora_platform::video_decoder::VideoPaletteSample>)>,
    track: &sonora_core::models::QueueTrack,
    art_dim: f32,
    fg_primary: Color32,
    fg_secondary: Color32,
    fg_muted: Color32,
    tokens: &ThemeTokens,
) {
    let (art_rect, _) = ui.allocate_exact_size(vec2(art_dim, art_dim), Sense::hover());
    if let Some((vtex, _)) = video_frame {
        ui.painter().image(
            vtex.id(),
            art_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        ui.painter().rect_stroke(
            art_rect,
            14.0,
            Stroke::new(1.0_f32, color32_with_alpha(fg_primary, 32)),
            egui::StrokeKind::Inside,
        );
    } else {
        paint_artwork_image(ui, art_rect, &track.artwork_url, 512, 14.0, textures, tokens);
    }

    ui.add_space(16.0);
    ui.set_max_width(art_dim.max(320.0));

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((art_dim - 40.0).max(220.0));
            ui.label(
                RichText::new(&track.title)
                    .font(FontId::new(24.0, FontFamily::Name(FONT_BOLD.into())))
                    .color(fg_primary),
            );
            let sub = if track.album.is_empty() {
                track.artist.clone()
            } else {
                format!("{} — {}", track.artist, track.album)
            };
            ui.label(
                RichText::new(sub)
                    .font(FontId::new(14.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                    .color(fg_secondary),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let is_fav = ctrl.favorites.contains(&track.id);
            let (fr, fresp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
            draw_sf_icon(
                ui.painter(),
                fr.shrink(5.0),
                if is_fav { SfIcon::HeartFilled } else { SfIcon::Heart },
                if is_fav { tokens.accent } else { fg_muted },
            );
            if fresp.clicked() {
                ctrl.toggle_favorite(track);
            }
        });
    });

    ui.add_space(12.0);
    let dur = ctrl.playback.duration_secs;
    let pos = ctrl.playback.position_secs;
    let pct = if dur > 0.0 {
        (pos / dur).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let (scrub_rect, scrub_resp) =
        ui.allocate_exact_size(vec2(art_dim, 14.0), Sense::click_and_drag());
    let scrub_t = animate_bool(
        ui.ctx(),
        ui.id().with("cinema_scrub_hov"),
        scrub_resp.hovered() || scrub_resp.dragged(),
        0.14,
    );
    let half_h = lerp_f32(2.0, 3.0, scrub_t);
    let bar_rect = Rect::from_min_max(
        Pos2::new(scrub_rect.min.x, scrub_rect.center().y - half_h),
        Pos2::new(scrub_rect.max.x, scrub_rect.center().y + half_h),
    );
    ui.painter()
        .rect_filled(bar_rect, half_h, color32_with_alpha(fg_primary, 40));
    let fill_w = bar_rect.width() * pct;
    ui.painter().rect_filled(
        Rect::from_min_size(bar_rect.min, vec2(fill_w, bar_rect.height())),
        half_h,
        fg_primary,
    );
    if scrub_t > 0.02 {
        ui.painter().circle_filled(
            Pos2::new(bar_rect.min.x + fill_w, bar_rect.center().y),
            6.0 * scrub_t,
            scale_alpha(fg_primary, scrub_t),
        );
    }
    if (scrub_resp.clicked() || scrub_resp.dragged()) && dur > 0.0 {
        if let Some(p) = scrub_resp.interact_pointer_pos() {
            let ratio = ((p.x - bar_rect.min.x) / bar_rect.width().max(1.0)).clamp(0.0, 1.0) as f64;
            ctrl.seek(ratio * dur);
        }
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format_clock_secs(pos))
                .font(FontId::new(11.0, FontFamily::Monospace))
                .color(fg_muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("-{}", format_clock_secs((dur - pos).max(0.0))))
                    .font(FontId::new(11.0, FontFamily::Monospace))
                    .color(fg_muted),
            );
        });
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let pad = ((art_dim - 160.0) * 0.5).max(0.0);
        ui.add_space(pad);

        let (pr, presp) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::click());
        draw_sf_icon(ui.painter(), pr.shrink(9.0), SfIcon::SkipBack, fg_primary);
        if presp.clicked() {
            ctrl.previous_track();
        }

        ui.add_space(18.0);
        let (pp_rect, pp_resp) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::click());
        let pp_hov = animate_bool(ui.ctx(), ui.id().with("cin_pp_hov"), pp_resp.hovered(), 0.14);
        let pp_prs = animate_bool(
            ui.ctx(),
            ui.id().with("cin_pp_prs"),
            pp_resp.is_pointer_button_down_on(),
            0.09,
        );
        let pp_scale = lerp_f32(1.0, 1.06, pp_hov) * lerp_f32(1.0, 0.93, pp_prs);
        ui.painter()
            .circle_filled(pp_rect.center(), 25.0 * pp_scale, fg_primary);
        draw_sf_icon(
            ui.painter(),
            Rect::from_center_size(
                pp_rect.center(),
                vec2(24.0 * pp_scale, 24.0 * pp_scale),
            ),
            if ctrl.playback.is_playing {
                SfIcon::Pause
            } else {
                SfIcon::Play
            },
            rgb_to_color32(ctrl.palette_current.header_bg_top),
        );
        if pp_resp.clicked() {
            ctrl.toggle_play_pause();
        }

        ui.add_space(18.0);
        let (nr, nresp) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::click());
        draw_sf_icon(ui.painter(), nr.shrink(9.0), SfIcon::SkipForward, fg_primary);
        if nresp.clicked() {
            ctrl.next_track();
        }
    });
}
