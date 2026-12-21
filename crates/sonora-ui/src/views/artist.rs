use crate::controller::AppController;
use crate::textures::{TextureCache, VideoTextureSlot};
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::tokens::{color32_with_alpha, rgb_to_color32, rgba_to_color32};
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::{
    paint_artwork_image, show_resource_grid, show_track_table, TrackTableOptions,
};
use egui::{vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui};
use sonora_core::media::{extract_artist_hero_media, resource_to_queue_track};
use sonora_core::theme::adaptive::resolve_scrimmed_foreground;
use sonora_platform::video_decoder::VideoTargetAspect;

pub fn show_artist(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    artist_video: &mut VideoTextureSlot,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    if ctrl.artist_loading {
        artist_video.release();
        ui.label(RichText::new("Loading artist…").color(tokens.ink_muted));
        return;
    }

    let Some(artist) = ctrl.active_artist.clone() else {
        artist_video.release();
        ui.label(RichText::new("Artist not found.").color(tokens.ink_muted));
        return;
    };

    let attrs = &artist.attributes;
    let name = attrs
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Artist");
    fonts.ensure_glyphs_for_text(ctx, name);

    let hero = extract_artist_hero_media(&artist);
    let genres_text = attrs
        .get("genreNames")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|g| g.as_str())
                .take(2)
                .collect::<Vec<_>>()
                .join(" • ")
        })
        .unwrap_or_default();

    let top_songs: Vec<_> = artist
        .views
        .get("top-songs")
        .map(|v| v.data.iter().map(resource_to_queue_track).collect())
        .unwrap_or_default();
    let albums = artist
        .views
        .get("full-albums")
        .or_else(|| artist.relationships.get("albums"))
        .map(|r| r.data.clone())
        .unwrap_or_default();
    let singles = artist
        .views
        .get("singles")
        .map(|r| r.data.clone())
        .unwrap_or_default();
    let playlists = artist
        .views
        .get("playlists")
        .map(|r| r.data.clone())
        .unwrap_or_default();
    let similar = artist
        .views
        .get("similar-artists")
        .map(|r| r.data.clone())
        .unwrap_or_default();

    // Update adaptive palette from static artwork hue if available
    if !hero.image_url.is_empty() {
        if let Some((_, hue)) = textures.get_or_request(ctx, &hero.image_url, 512) {
            ctrl.set_target_palette(
                format!("artist:{}", artist.id),
                hue.primary,
                hue.secondary,
                hue.temperature,
            );
        }
    }

    // Active motion video slot (only when animated_artwork is enabled and URL exists)
    let is_dark = ctrl.is_dark_mode();
    let video_frame = artist_video.update(
        ctx,
        hero.video_url.as_deref(),
        if hero.is_wide_banner {
            VideoTargetAspect::Wide16x9
        } else {
            VideoTargetAspect::Square1x1
        },
        is_dark,
        true,
        ctrl.settings.animated_artwork,
    );

    if let Some((_, Some(vpal))) = &video_frame {
        ctrl.set_target_palette(
            format!("artist-vid:{}:{:.1}", artist.id, vpal.temperature),
            vpal.primary,
            vpal.secondary,
            vpal.temperature,
        );
    }

    let pal = ctrl.palette_current;
    let has_banner = hero.video_url.is_some() || hero.is_wide_banner;

    if has_banner && (!hero.image_url.is_empty() || video_frame.is_some()) {
        // Wide editorial / motion banner with WCAG-verified lower-third scrim
        let banner_h = 340.0;
        let banner_w = ui.available_width();
        let (banner_rect, _) = ui.allocate_exact_size(vec2(banner_w, banner_h), Sense::hover());

        let mut static_lower_third = None;
        if let Some((vtex, _)) = &video_frame {
            ui.painter().image(
                vtex.id(),
                banner_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else if let Some((art_tex, hue)) = textures.get_or_request(ctx, &hero.image_url, 512) {
            static_lower_third = Some(hue.lower_third);
            ui.painter().image(
                art_tex.id(),
                banner_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.painter().rect_filled(banner_rect, tokens.radius_card, rgb_to_color32(pal.header_bg_top));
        }

        let (fg_rgb, scrim_rgba) = if let Some((_, Some(vpal))) = &video_frame {
            (vpal.foreground, vpal.scrim_rgba)
        } else {
            let sample_rgb = static_lower_third.unwrap_or(pal.header_bg_top);
            resolve_scrimmed_foreground(sample_rgb, is_dark, true, 4.5)
        };
        let scrim_col = rgba_to_color32(scrim_rgba);
        let lower_third = Rect::from_min_max(
            Pos2::new(banner_rect.min.x, banner_rect.max.y - banner_h * 0.48),
            banner_rect.max,
        );
        ui.painter().rect_filled(lower_third, 0.0, scrim_col);
        ui.painter().rect_stroke(
            banner_rect,
            tokens.radius_card,
            Stroke::new(1.0_f32, tokens.hairline),
            egui::StrokeKind::Inside,
        );

        let fg_col = rgb_to_color32(fg_rgb);
        let title_pos = Pos2::new(banner_rect.min.x + 26.0, banner_rect.max.y - 78.0);
        let title_galley = ui.painter().layout(
            name.to_string(),
            FontId::new(36.0, FontFamily::Name(FONT_BOLD.into())),
            fg_col,
            banner_w - 130.0,
        );
        ui.painter().galley(title_pos, title_galley, fg_col);
        if !genres_text.is_empty() {
            let gen_g = ui.painter().layout_no_wrap(
                genres_text.to_uppercase(),
                FontId::new(11.5, FontFamily::Name(FONT_SEMIBOLD.into())),
                color32_with_alpha(fg_col, 215),
            );
            ui.painter().galley(
                Pos2::new(banner_rect.min.x + 26.0, banner_rect.max.y - 34.0),
                gen_g,
                fg_col,
            );
        }

        if !top_songs.is_empty() {
            let play_rect = Rect::from_center_size(
                Pos2::new(banner_rect.max.x - 44.0, banner_rect.max.y - 44.0),
                vec2(48.0, 48.0),
            );
            let play_resp = ui.interact(play_rect, ui.id().with("artist_hero_play"), Sense::click());
            ui.painter().circle_filled(play_rect.center(), 24.0, tokens.accent);
            draw_sf_icon(ui.painter(), play_rect.shrink(14.0), SfIcon::Play, Color32::WHITE);
            if play_resp.clicked() {
                ctrl.play_tracks(top_songs.clone(), 0);
            }
        }
    } else {
        // Bannerless adaptive Apple HIG header (Light Mode: L >= 0.65 soft wash + #1D1D1F ink; Dark Mode: L <= 0.18)
        let header_bg = rgb_to_color32(pal.header_bg_top);
        let fg_primary = rgb_to_color32(pal.fg_primary);
        let fg_secondary = rgb_to_color32(pal.fg_secondary);

        Frame::NONE
            .fill(header_bg)
            .stroke(Stroke::new(1.0_f32, tokens.hairline))
            .corner_radius(tokens.radius_card)
            .inner_margin(Margin::same(22))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let avatar_src = if !hero.avatar_url.is_empty() {
                        &hero.avatar_url
                    } else {
                        &hero.image_url
                    };
                    let (av_rect, _) = ui.allocate_exact_size(vec2(108.0, 108.0), Sense::hover());
                    paint_artwork_image(ui, av_rect, avatar_src, 256, 54.0, textures, tokens);

                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        // Optional artist logo (tinted to fg_primary if white logo on light surface!)
                        let mut rendered_logo = false;
                        if let Some(ref logo_url) = hero.logo_url {
                            if let Some((logo_tex, _)) = textures.get_or_request(ctx, logo_url, 512) {
                                let tint = if !is_dark && hero.is_white_logo {
                                    fg_primary
                                } else {
                                    Color32::WHITE
                                };
                                let aspect = logo_tex.aspect_ratio().clamp(1.2, 6.0);
                                let h = 52.0;
                                let w = (h * aspect).min(340.0);
                                let (lrect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                                ui.painter().image(
                                    logo_tex.id(),
                                    lrect,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    tint,
                                );
                                rendered_logo = true;
                            }
                        }

                        if !rendered_logo {
                            ui.label(
                                RichText::new(name)
                                    .font(FontId::new(32.0, FontFamily::Name(FONT_BOLD.into())))
                                    .color(fg_primary),
                            );
                        }

                        if !genres_text.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(genres_text)
                                    .font(FontId::new(13.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                                    .color(fg_secondary),
                            );
                        }
                    });

                    if !top_songs.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (pr, presp) =
                                ui.allocate_exact_size(vec2(46.0, 46.0), Sense::click());
                            ui.painter().circle_filled(pr.center(), 23.0, tokens.accent);
                            draw_sf_icon(ui.painter(), pr.shrink(13.0), SfIcon::Play, Color32::WHITE);
                            if presp.on_hover_text("Play Top Songs").clicked() {
                                ctrl.play_tracks(top_songs.clone(), 0);
                            }
                        });
                    }
                });
            });
    }

    ui.add_space(tokens.section_gap);

    if !top_songs.is_empty() {
        ui.label(
            RichText::new("Top Songs")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(8.0);
        let slice: Vec<_> = top_songs.into_iter().take(15).collect();
        let opts = TrackTableOptions {
            show_artwork: true,
            show_album: true,
            max_height: Some(320.0),
            ..Default::default()
        };
        show_track_table(
            ui,
            ctx,
            "artist_top_songs",
            &slice,
            &opts,
            ctrl,
            textures,
            tokens,
            fonts,
        );
        ui.add_space(tokens.section_gap);
    }

    for (title, items, cap) in [
        ("Albums", albums, 12usize),
        ("Singles & EPs", singles, 12),
        ("Playlists", playlists, 6),
        ("Similar Artists", similar, 6),
    ] {
        if !items.is_empty() {
            ui.label(
                RichText::new(title)
                    .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                    .color(tokens.ink_primary),
            );
            ui.add_space(8.0);
            let slice: Vec<_> = items.into_iter().take(cap).collect();
            show_resource_grid(ui, ctx, &slice, ctrl, textures, tokens, fonts);
            ui.add_space(tokens.section_gap);
        }
    }
}
