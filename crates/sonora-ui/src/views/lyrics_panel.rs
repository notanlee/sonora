use crate::controller::AppController;
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::tokens::color32_with_alpha;
use crate::theme::{
    animate_bool, lerp_f32, FontManager, ThemeTokens, FONT_BOLD, FONT_REGULAR, FONT_SEMIBOLD,
};
use egui::{vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui};

#[derive(Default)]
pub struct LyricsPanelUiState {
    pub last_reset_seq: u64,
    pub last_scrolled_line: Option<usize>,
}

pub fn show_lyrics_drawer(
    parent_ui: &mut egui::Ui,
    ctrl: &mut AppController,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
    ui_state: &mut LyricsPanelUiState,
) {
    let ctx = &parent_ui.ctx().clone();
    let is_open = ctrl.is_lyrics_open && !ctrl.is_cinema_open;
    let open_t = animate_bool(ctx, egui::Id::new("lyrics_drawer_reveal"), is_open, 0.20);
    if !is_open {
        return;
    }

    let max_drawer_h = parent_ui.available_rect_before_wrap().height().max(80.0);
    let drawer_w = lerp_f32(310.0, 360.0, open_t);
    let frame = Frame::NONE
        .fill(tokens.bg_elevated)
        .stroke(Stroke::new(1.0_f32, tokens.hairline_strong))
        .inner_margin(Margin::same(14));

    egui::Panel::right("sonora_lyrics_drawer")
        .exact_size(drawer_w)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame)
        .show_inside(parent_ui, |ui| {
            ui.set_max_height((max_drawer_h - 28.0).max(60.0));
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 26.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new("Synced Lyrics")
                            .font(FontId::new(14.5, FontFamily::Name(FONT_BOLD.into())))
                            .color(tokens.ink_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cr, cresp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                        if cresp.hovered() {
                            ui.painter()
                                .circle_filled(cr.center(), 12.0, tokens.bg_card_hover);
                        }
                        draw_sf_icon(ui.painter(), cr.shrink(6.0), SfIcon::Close, tokens.ink_muted);
                        if cresp.clicked() {
                            ctrl.is_lyrics_open = false;
                        }
                    });
                },
            );
            ui.separator();
            show_lyrics_body(
                ui,
                ctx,
                ctrl,
                tokens,
                fonts,
                ui_state,
                false,
                tokens.ink_primary,
                tokens.ink_muted,
            );
        });
}

#[allow(clippy::too_many_arguments)]
pub fn show_lyrics_body(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
    ui_state: &mut LyricsPanelUiState,
    cinema: bool,
    fg_active: Color32,
    fg_muted: Color32,
) {
    if ctrl.playback.current_track.is_none() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Start playing a track to view synchronized lyrics.")
                    .color(fg_muted),
            );
        });
        return;
    }

    if ctrl.playback.lyrics.loading {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Loading lyrics…").color(fg_muted));
        });
        return;
    }

    let Some(lyrics) = ctrl.playback.lyrics.lyrics.clone() else {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("No lyrics available for this track.").color(fg_muted));
        });
        return;
    };

    if lyrics.lines.is_empty() && lyrics.plain_text.as_deref().unwrap_or("").is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("No lyrics available for this track.").color(fg_muted));
        });
        return;
    }

    // Header bar Row 1: source label + Resume Sync pill (never overflows 360px drawer)
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 22.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            let src_label = match lyrics.source.as_str() {
                "apple_syllable" => "APPLE MUSIC • SYLLABLE",
                "apple_line" => "APPLE MUSIC • SYNCED",
                "lrclib_synced" => "LRCLIB • SYNCED",
                _ => "LYRICS • PLAIN",
            };
            ui.label(
                RichText::new(src_label)
                    .font(FontId::new(10.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                    .color(fg_muted),
            );

            if lyrics.is_synced && ctrl.playback.lyrics.user_scrolling {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let res_btn = egui::Button::new(
                        RichText::new("Resume Sync").size(11.0).color(tokens.accent),
                    )
                    .fill(tokens.accent_soft)
                    .corner_radius(999.0);
                    if ui.add(res_btn).clicked() {
                        ctrl.playback.lyrics.user_scrolling = false;
                        ui_state.last_scrolled_line = None;
                    }
                });
            }
        },
    );

    // Header bar Row 2: Smooth/Normal toggle + ±offset controls
    if lyrics.is_synced {
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let normal_btn = ui.selectable_label(!ctrl.playback.lyrics.smooth_mode, "Normal");
                if normal_btn.clicked() {
                    ctrl.playback.lyrics.smooth_mode = false;
                }
                let smooth_btn = ui.selectable_label(ctrl.playback.lyrics.smooth_mode, "Smooth");
                if smooth_btn.clicked() {
                    ctrl.playback.lyrics.smooth_mode = true;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("+").clicked() {
                        ctrl.playback.lyrics.adjust_offset_ms(100);
                    }
                    let off = ctrl.playback.lyrics.offset_ms;
                    let off_label = if off >= 0 {
                        format!("+{off}ms")
                    } else {
                        format!("{off}ms")
                    };
                    if ui
                        .small_button(off_label)
                        .on_hover_text("Click to reset offset")
                        .clicked()
                    {
                        ctrl.playback.lyrics.set_offset_ms(0);
                    }
                    if ui.small_button("−").clicked() {
                        ctrl.playback.lyrics.adjust_offset_ms(-100);
                    }
                });
            },
        );
    }

    ui.add_space(6.0);

    let effective_ms =
        (ctrl.playback.live_pos_ms as i64 + ctrl.playback.lyrics.offset_ms).max(0) as u64;
    let active_idx = ctrl.playback.lyrics.active_line_index;
    let smooth_mode = ctrl.playback.lyrics.smooth_mode;
    let offset_ms = ctrl.playback.lyrics.offset_ms;

    // Detect guaranteed scroll-back trigger (`reset_scroll_seq` incremented on Previous/track switch/seek < 500ms)
    let must_reset_to_top = ui_state.last_reset_seq != ctrl.playback.lyrics.reset_scroll_seq
        || (!ctrl.playback.lyrics.user_scrolling
            && active_idx.is_none()
            && ui_state.last_scrolled_line.is_some());

    if must_reset_to_top {
        ui_state.last_reset_seq = ctrl.playback.lyrics.reset_scroll_seq;
        ui_state.last_scrolled_line = None;
        ctrl.playback.lyrics.scroll_offset_y = 0.0;
    }

    let scroll_id = ui.id().with(if cinema { "cinema_lyrics_scroll" } else { "panel_lyrics_scroll" });
    let avail_h = ui.available_height().max(60.0);
    let mut scroll = ScrollArea::vertical()
        .id_salt(scroll_id)
        .max_height(avail_h)
        .auto_shrink([false, false]);
    if must_reset_to_top {
        scroll = scroll.vertical_scroll_offset(0.0);
    }

    let out = scroll.show(ui, |ui| {
        let content_top = ui.cursor().min;

        if must_reset_to_top {
            ui.scroll_to_rect(Rect::from_min_size(content_top, vec2(1.0, 1.0)), Some(Align::TOP));
        }

        // Intro dots before line 0
        if lyrics.is_synced {
            if let Some(first) = lyrics.lines.first() {
                if first.start_ms > 3500 && effective_ms < first.start_ms {
                    paint_instrumental_dots(
                        ui,
                        effective_ms as f32 / first.start_ms as f32,
                        fg_active,
                    );
                    ui.add_space(12.0);
                }
            }
        }

        let base_sz = if cinema {
            (tokens.base_text_px * 1.45).clamp(20.0, 30.0)
        } else {
            (tokens.base_text_px * 1.15).clamp(16.0, 24.0)
        };
        let max_w = (ui.available_width() - 12.0).max(160.0);

        for (i, line) in lyrics.lines.iter().enumerate() {
            fonts.ensure_glyphs_for_text(ctx, &line.text);
            if let Some(ref tr) = line.translation {
                fonts.ensure_glyphs_for_text(ctx, tr);
            }

            let is_active = active_idx == Some(i);
            let is_past = active_idx.is_some_and(|a| i < a);
            let font_size = if line.is_background {
                base_sz * 0.78
            } else if is_active {
                base_sz * 1.06
            } else {
                base_sz
            };

            let line_col = if is_active {
                fg_active
            } else if is_past {
                color32_with_alpha(fg_active, 95)
            } else {
                color32_with_alpha(fg_active, 130)
            };

            let indent = if line.is_background { 18.0 } else { 0.0 };

            let mut clicked_line = false;
            let mut line_rect = Rect::NOTHING;

            ui.horizontal(|ui| {
                if indent > 0.0 {
                    ui.add_space(indent);
                }
                ui.vertical(|ui| {
                    ui.set_max_width(max_w - indent);

                    if lyrics.is_syllable_synced && !line.words.is_empty() && is_active {
                        // Syllable-level progressive karaoke sweep
                        let mut job = egui::text::LayoutJob::default();
                        job.wrap.max_width = max_w - indent;
                        for w in &line.words {
                            let dur = (w.end_ms.saturating_sub(w.start_ms)).max(1) as f32;
                            let pct = if effective_ms <= w.start_ms {
                                0.0
                            } else if effective_ms >= w.end_ms {
                                1.0
                            } else {
                                (effective_ms - w.start_ms) as f32 / dur
                            };
                            let alpha = if smooth_mode {
                                (90.0 + pct * 165.0).round() as u8
                            } else if pct > 0.05 {
                                255
                            } else {
                                110
                            };
                            let w_col = color32_with_alpha(fg_active, alpha);
                            job.append(
                                &w.text,
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::new(
                                        font_size,
                                        FontFamily::Name(FONT_BOLD.into()),
                                    ),
                                    color: w_col,
                                    ..Default::default()
                                },
                            );
                        }
                        let resp = ui.add(egui::Label::new(job).sense(Sense::click()));
                        line_rect = resp.rect;
                        clicked_line = resp.clicked();
                    } else {
                        let fam = if is_active { FONT_BOLD } else { FONT_SEMIBOLD };
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(&line.text)
                                    .font(FontId::new(font_size, FontFamily::Name(fam.into())))
                                    .color(line_col),
                            )
                            .wrap()
                            .sense(Sense::click()),
                        );
                        line_rect = resp.rect;
                        clicked_line = resp.clicked();
                    }

                    if let Some(ref tr) = line.translation {
                        ui.label(
                            RichText::new(tr)
                                .font(FontId::new(12.5, FontFamily::Name(FONT_REGULAR.into())))
                                .color(color32_with_alpha(fg_muted, 185)),
                        );
                    }
                });
            });

            if clicked_line && lyrics.is_synced {
                ui_state.last_scrolled_line = None;
                ctrl.playback.lyrics.user_scrolling = false;
                let target = ((line.start_ms as i64 - offset_ms).max(0) as f64) / 1000.0;
                ctrl.seek(target);
            }

            // Smooth auto-scroll to active line when not user-scrolling
            if is_active
                && !ctrl.playback.lyrics.user_scrolling
                && ui_state.last_scrolled_line != Some(i)
                && line_rect != Rect::NOTHING
            {
                ui_state.last_scrolled_line = Some(i);
                ui.scroll_to_rect(line_rect, Some(Align::Center));
            }

            // Interlude dots between widely spaced lines
            if let Some(next_line) = lyrics.lines.get(i + 1) {
                let gap = next_line.start_ms.saturating_sub(line.end_ms);
                if lyrics.is_synced
                    && gap > 4000
                    && effective_ms > line.end_ms
                    && effective_ms < next_line.start_ms
                {
                    ui.add_space(6.0);
                    paint_instrumental_dots(
                        ui,
                        (effective_ms - line.end_ms) as f32 / gap as f32,
                        fg_active,
                    );
                }
            }

            ui.add_space(if cinema { 18.0 } else { 13.0 });
        }
    });

    ctrl.playback.lyrics.scroll_offset_y = out.state.offset.y;

    // Detect manual wheel scrolling inside lyrics viewport
    let scroll_delta = ctx.input(|i| i.smooth_scroll_delta.y);
    if out.inner_rect.contains(ctx.pointer_latest_pos().unwrap_or_default())
        && scroll_delta.abs() > 1.5
    {
        ctrl.playback.lyrics.user_scrolling = true;
    }
}

fn paint_instrumental_dots(ui: &mut Ui, progress: f32, fg: Color32) {
    let clamped = progress.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(54.0, 18.0), Sense::hover());
    for idx in 0..3 {
        let start = idx as f32 / 3.0;
        let end = (idx + 1) as f32 / 3.0;
        let local = ((clamped - start) / (end - start)).clamp(0.0, 1.0);
        let alpha = (64.0 + local * 191.0).round() as u8;
        let radius = 3.8 + local * 1.4;
        let x = rect.min.x + 8.0 + (idx as f32) * 16.0;
        ui.painter()
            .circle_filled(Pos2::new(x, rect.center().y), radius, color32_with_alpha(fg, alpha));
    }
}
