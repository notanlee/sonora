use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::{animate_bool, lerp_f32, scale_alpha, FontManager, ThemeTokens, FONT_SEMIBOLD};
use crate::views::components::{format_clock_secs, paint_artwork_image, segmented_pill};
use crate::views::lyrics_panel::{show_lyrics_body, LyricsPanelUiState};
use egui::{
    vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, ViewportCommand,
};

#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub enum MiniDrawerTab {
    #[default]
    None,
    Queue,
    Lyrics,
}

pub fn show_mini_player_contents(
    parent_ui: &mut egui::Ui,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
    drawer_tab: &mut MiniDrawerTab,
    lyrics_ui: &mut LyricsPanelUiState,
) {
    let vp_ctx = &parent_ui.ctx().clone();
    if vp_ctx.input(|i| i.viewport().close_requested()) {
        ctrl.is_mini_player_open = false;
        return;
    }

    egui::CentralPanel::default()
        .frame(
            Frame::NONE
                .fill(tokens.bg_primary)
                .stroke(Stroke::new(1.0_f32, tokens.hairline_strong))
                .inner_margin(Margin::same(12)),
        )
        .show_inside(parent_ui, |ui| {
            // Drag strip + Close
            let drag_rect = Rect::from_min_size(
                ui.cursor().min,
                vec2((ui.available_width() - 32.0).max(60.0), 20.0),
            );
            let drag_resp = ui.interact(drag_rect, ui.id().with("mini_drag"), Sense::click_and_drag());
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                vp_ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 20.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new("Sonora Mini")
                            .font(FontId::new(11.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                            .color(tokens.ink_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cr, cresp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                        if cresp.hovered() {
                            ui.painter()
                                .circle_filled(cr.center(), 10.0, tokens.bg_card_hover);
                        }
                        draw_sf_icon(ui.painter(), cr.shrink(5.0), SfIcon::Close, tokens.ink_muted);
                        if cresp.clicked() {
                            ctrl.is_mini_player_open = false;
                        }
                    });
                },
            );

            ui.add_space(6.0);

            // Track summary
            let cur = ctrl.playback.current_track.clone();
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 54.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let art_url = cur.as_ref().map(|t| t.artwork_url.as_str()).unwrap_or("");
                    let (ar, _) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::hover());
                    paint_artwork_image(ui, ar, art_url, 128, 8.0, textures, tokens);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        let title = cur.as_ref().map(|t| t.title.as_str()).unwrap_or("Nothing Playing");
                        let artist = cur
                            .as_ref()
                            .map(|t| t.artist.as_str())
                            .unwrap_or("Select a track in Sonora");
                        fonts.ensure_glyphs_for_text(vp_ctx, title);
                        fonts.ensure_glyphs_for_text(vp_ctx, artist);
                        ui.add(
                            egui::Label::new(
                                RichText::new(title)
                                    .font(FontId::new(13.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                                    .color(tokens.ink_primary),
                            )
                            .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(artist).size(11.5).color(tokens.ink_muted),
                            )
                            .truncate(),
                        );
                    });
                },
            );

            ui.add_space(8.0);
            let dur = ctrl.playback.duration_secs;
            let pos = ctrl.playback.position_secs;
            let pct = if dur > 0.0 {
                (pos / dur).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let (sr, sresp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::click_and_drag());
            let scrub_t = animate_bool(
                vp_ctx,
                ui.id().with("mini_scrub_hov"),
                sresp.hovered() || sresp.dragged(),
                0.14,
            );
            let half_h = lerp_f32(1.5, 2.5, scrub_t);
            let bar = Rect::from_min_max(
                Pos2::new(sr.min.x, sr.center().y - half_h),
                Pos2::new(sr.max.x, sr.center().y + half_h),
            );
            ui.painter().rect_filled(bar, half_h, tokens.hairline_strong);
            let fill_w = bar.width() * pct;
            ui.painter().rect_filled(
                Rect::from_min_size(bar.min, vec2(fill_w, bar.height())),
                half_h,
                tokens.accent,
            );
            if scrub_t > 0.02 {
                ui.painter().circle_filled(
                    Pos2::new(bar.min.x + fill_w, bar.center().y),
                    4.5 * scrub_t,
                    scale_alpha(tokens.accent, scrub_t),
                );
            }
            if (sresp.clicked() || sresp.dragged()) && dur > 0.0 {
                if let Some(p) = sresp.interact_pointer_pos() {
                    let ratio = ((p.x - bar.min.x) / bar.width().max(1.0)).clamp(0.0, 1.0) as f64;
                    ctrl.seek(ratio * dur);
                }
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format_clock_secs(pos))
                        .font(FontId::new(10.0, FontFamily::Monospace))
                        .color(tokens.ink_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("-{}", format_clock_secs((dur - pos).max(0.0))))
                            .font(FontId::new(10.0, FontFamily::Monospace))
                            .color(tokens.ink_muted),
                    );
                });
            });

            // Geometrically centered transport controls between Lyrics (left) and Queue (right)
            let row_w = ui.available_width().max(200.0);
            let (row_rect, _) = ui.allocate_exact_size(vec2(row_w, 36.0), Sense::hover());

            let left_rect = Rect::from_min_size(row_rect.min, vec2(84.0, 36.0));
            let right_rect = Rect::from_min_size(
                Pos2::new(row_rect.max.x - 84.0, row_rect.min.y),
                vec2(84.0, 36.0),
            );
            let center_w = (row_w - 168.0).max(104.0);
            let center_rect = Rect::from_center_size(row_rect.center(), vec2(center_w, 36.0));

            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(left_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    if segmented_pill(
                        ui,
                        "mini_tab_lyrics",
                        *drawer_tab == MiniDrawerTab::Lyrics,
                        "Lyrics",
                        tokens,
                    )
                    .clicked()
                    {
                        *drawer_tab = if *drawer_tab == MiniDrawerTab::Lyrics {
                            MiniDrawerTab::None
                        } else {
                            MiniDrawerTab::Lyrics
                        };
                        let next_h = if *drawer_tab == MiniDrawerTab::None {
                            208.0
                        } else {
                            432.0
                        };
                        vp_ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(360.0, next_h)));
                    }
                },
            );

            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(center_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let cluster_w = 28.0 + 34.0 + 28.0 + 12.0;
                    let lead = ((center_rect.width() - cluster_w) * 0.5).max(0.0);
                    if lead > 0.0 {
                        ui.add_space(lead);
                    }

                    let (pr, presp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    if presp.hovered() {
                        ui.painter()
                            .circle_filled(pr.center(), 14.0, tokens.bg_card_hover);
                    }
                    draw_sf_icon(ui.painter(), pr.shrink(7.0), SfIcon::SkipBack, tokens.ink_primary);
                    if presp.clicked() {
                        ctrl.previous_track();
                    }

                    let (ppr, ppresp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                    let pp_hov = animate_bool(
                        vp_ctx,
                        ui.id().with("mini_pp_hov"),
                        ppresp.hovered(),
                        0.14,
                    );
                    let pp_prs = animate_bool(
                        vp_ctx,
                        ui.id().with("mini_pp_prs"),
                        ppresp.is_pointer_button_down_on(),
                        0.09,
                    );
                    let pp_scale = lerp_f32(1.0, 1.06, pp_hov) * lerp_f32(1.0, 0.93, pp_prs);
                    ui.painter()
                        .circle_filled(ppr.center(), 16.0 * pp_scale, tokens.accent);
                    draw_sf_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            ppr.center(),
                            vec2(16.0 * pp_scale, 16.0 * pp_scale),
                        ),
                        if ctrl.playback.is_playing {
                            SfIcon::Pause
                        } else {
                            SfIcon::Play
                        },
                        Color32::WHITE,
                    );
                    if ppresp.clicked() {
                        ctrl.toggle_play_pause();
                    }

                    let (nr, nresp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    if nresp.hovered() {
                        ui.painter()
                            .circle_filled(nr.center(), 14.0, tokens.bg_card_hover);
                    }
                    draw_sf_icon(
                        ui.painter(),
                        nr.shrink(7.0),
                        SfIcon::SkipForward,
                        tokens.ink_primary,
                    );
                    if nresp.clicked() {
                        ctrl.next_track();
                    }
                },
            );

            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(right_rect)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    if segmented_pill(
                        ui,
                        "mini_tab_queue",
                        *drawer_tab == MiniDrawerTab::Queue,
                        "Queue",
                        tokens,
                    )
                    .clicked()
                    {
                        *drawer_tab = if *drawer_tab == MiniDrawerTab::Queue {
                            MiniDrawerTab::None
                        } else {
                            MiniDrawerTab::Queue
                        };
                        let next_h = if *drawer_tab == MiniDrawerTab::None {
                            208.0
                        } else {
                            432.0
                        };
                        vp_ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(360.0, next_h)));
                    }
                },
            );

            if *drawer_tab == MiniDrawerTab::Queue {
                ui.separator();
                let queue = ctrl.playback.queue.clone();
                ScrollArea::vertical().id_salt("mini_queue").show(ui, |ui| {
                    for (i, t) in queue.iter().enumerate() {
                        if ui.button(format!("{} — {}", t.title, t.artist)).clicked() {
                            ctrl.play_queue_index(i);
                        }
                    }
                });
            } else if *drawer_tab == MiniDrawerTab::Lyrics {
                ui.separator();
                show_lyrics_body(
                    ui,
                    vp_ctx,
                    ctrl,
                    tokens,
                    fonts,
                    lyrics_ui,
                    false,
                    tokens.ink_primary,
                    tokens.ink_muted,
                );
            }

            if ctrl.playback.is_playing {
                let delay_ms = if *drawer_tab == MiniDrawerTab::Lyrics {
                    16
                } else {
                    200
                };
                vp_ctx.request_repaint_after(std::time::Duration::from_millis(delay_ms));
            }
        });
}
