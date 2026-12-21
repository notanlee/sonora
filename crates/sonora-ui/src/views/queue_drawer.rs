use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::{
    animate_bool, lerp_f32, FontManager, ThemeTokens, FONT_REGULAR, FONT_SEMIBOLD,
};
use crate::views::components::{paint_artwork_image, segmented_pill};
use egui::{
    vec2, Align, FontFamily, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
};

pub fn show_queue_drawer(
    parent_ui: &mut egui::Ui,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
    show_history: &mut bool,
) {
    let ctx = &parent_ui.ctx().clone();
    let is_open = ctrl.is_queue_open && !ctrl.is_cinema_open;
    let open_t = animate_bool(ctx, egui::Id::new("queue_drawer_reveal"), is_open, 0.20);
    if !is_open {
        return;
    }

    let max_drawer_h = parent_ui.available_rect_before_wrap().height().max(80.0);
    let drawer_w = lerp_f32(280.0, 330.0, open_t);
    let frame = Frame::NONE
        .fill(tokens.bg_elevated)
        .stroke(Stroke::new(1.0_f32, tokens.hairline_strong))
        .inner_margin(Margin::same(14));

    egui::Panel::right("sonora_queue_drawer")
        .exact_size(drawer_w)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame)
        .show_inside(parent_ui, |ui| {
            ui.set_max_height((max_drawer_h - 28.0).max(60.0));
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if segmented_pill(
                        ui,
                        "queue_tab_upnext",
                        !*show_history,
                        &format!("Up Next ({})", ctrl.playback.queue.len()),
                        tokens,
                    )
                    .clicked()
                    {
                        *show_history = false;
                    }
                    if segmented_pill(
                        ui,
                        "queue_tab_hist",
                        *show_history,
                        &format!("History ({})", ctrl.playback.history.len()),
                        tokens,
                    )
                    .clicked()
                    {
                        *show_history = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cr, cresp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                        if cresp.hovered() {
                            ui.painter()
                                .circle_filled(cr.center(), 12.0, tokens.bg_card_hover);
                        }
                        draw_sf_icon(ui.painter(), cr.shrink(6.0), SfIcon::Close, tokens.ink_muted);
                        if cresp.clicked() {
                            ctrl.is_queue_open = false;
                        }
                        if !*show_history
                            && !ctrl.playback.queue.is_empty()
                            && ui.small_button("Clear").clicked()
                        {
                            ctrl.clear_queue();
                        }
                    });
                },
            );

            ui.separator();
            ui.add_space(6.0);

            if !*show_history {
                if let Some(ref cur) = ctrl.playback.current_track {
                    fonts.ensure_glyphs_for_text(ctx, &cur.title);
                    ui.label(
                        RichText::new("NOW PLAYING")
                            .font(FontId::new(10.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                            .color(tokens.ink_muted),
                    );
                    ui.add_space(4.0);
                    Frame::NONE
                        .fill(tokens.accent_soft)
                        .corner_radius(10.0)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), 38.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    let (ar, _) =
                                        ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                                    paint_artwork_image(
                                        ui,
                                        ar,
                                        &cur.artwork_url,
                                        128,
                                        7.0,
                                        textures,
                                        tokens,
                                    );
                                    ui.vertical(|ui| {
                                        ui.set_max_width(ui.available_width());
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&cur.title)
                                                    .font(FontId::new(
                                                        12.5,
                                                        FontFamily::Name(FONT_SEMIBOLD.into()),
                                                    ))
                                                    .color(tokens.accent),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&cur.artist)
                                                    .font(FontId::new(
                                                        11.5,
                                                        FontFamily::Name(FONT_REGULAR.into()),
                                                    ))
                                                    .color(tokens.ink_secondary),
                                            )
                                            .truncate(),
                                        );
                                    });
                                },
                            );
                        });
                    ui.add_space(10.0);
                }

                let queue = ctrl.playback.queue.clone();
                if queue.is_empty() {
                    ui.label(RichText::new("Your Up Next queue is empty.").color(tokens.ink_muted));
                } else {
                    let list_h = ui.available_height().max(40.0);
                    ScrollArea::vertical()
                        .id_salt("queue_upnext_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            for (i, t) in queue.iter().enumerate() {
                                fonts.ensure_glyphs_for_text(ctx, &t.title);
                                fonts.ensure_glyphs_for_text(ctx, &t.artist);
                                let row_w = ui.available_width();
                                // Reserve right-side × remove button first so long titles never clip ×
                                ui.allocate_ui_with_layout(
                                    vec2(row_w, 38.0),
                                    Layout::right_to_left(Align::Center),
                                    |ui| {
                                        let (rm_rect, rm_resp) =
                                            ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                                        if rm_resp.hovered() {
                                            ui.painter().circle_filled(
                                                rm_rect.center(),
                                                11.0,
                                                tokens.bg_card_hover,
                                            );
                                        }
                                        draw_sf_icon(
                                            ui.painter(),
                                            rm_rect.shrink(6.0),
                                            SfIcon::Close,
                                            if rm_resp.hovered() {
                                                tokens.ink_primary
                                            } else {
                                                tokens.ink_muted
                                            },
                                        );
                                        if rm_resp.on_hover_text("Remove").clicked() {
                                            ctrl.remove_from_queue(i);
                                        }

                                        ui.with_layout(
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                let (ar, _) = ui.allocate_exact_size(
                                                    vec2(34.0, 34.0),
                                                    Sense::hover(),
                                                );
                                                paint_artwork_image(
                                                    ui,
                                                    ar,
                                                    &t.artwork_url,
                                                    128,
                                                    6.0,
                                                    textures,
                                                    tokens,
                                                );
                                                let text_w = ui.available_width().max(40.0);
                                                let click_resp = ui.allocate_ui_with_layout(
                                                    vec2(text_w, 34.0),
                                                    Layout::top_down(Align::Min),
                                                    |ui| {
                                                        ui.set_max_width(text_w);
                                                        let r1 = ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&t.title)
                                                                    .font(FontId::new(
                                                                        12.0,
                                                                        FontFamily::Name(
                                                                            FONT_SEMIBOLD.into(),
                                                                        ),
                                                                    ))
                                                                    .color(tokens.ink_primary),
                                                            )
                                                            .truncate()
                                                            .sense(Sense::click()),
                                                        );
                                                        let r2 = ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&t.artist)
                                                                    .size(11.0)
                                                                    .color(tokens.ink_muted),
                                                            )
                                                            .truncate()
                                                            .sense(Sense::click()),
                                                        );
                                                        if r1.clicked() || r2.clicked() {
                                                            ctrl.play_queue_index(i);
                                                        }
                                                    },
                                                )
                                                .response;
                                                if click_resp.clicked() {
                                                    ctrl.play_queue_index(i);
                                                }
                                            },
                                        );
                                    },
                                );
                                ui.add_space(4.0);
                            }
                        });
                }
            } else {
                let hist = ctrl.playback.history.clone();
                if hist.is_empty() {
                    ui.label(RichText::new("No playback history yet.").color(tokens.ink_muted));
                } else {
                    let list_h = ui.available_height().max(40.0);
                    ScrollArea::vertical()
                        .id_salt("queue_history_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            for t in hist {
                                fonts.ensure_glyphs_for_text(ctx, &t.title);
                                fonts.ensure_glyphs_for_text(ctx, &t.artist);
                                let row_w = ui.available_width();
                                ui.allocate_ui_with_layout(
                                    vec2(row_w, 38.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        let (ar, _) = ui.allocate_exact_size(
                                            vec2(34.0, 34.0),
                                            Sense::hover(),
                                        );
                                        paint_artwork_image(
                                            ui,
                                            ar,
                                            &t.artwork_url,
                                            128,
                                            6.0,
                                            textures,
                                            tokens,
                                        );
                                        let text_w = ui.available_width().max(40.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(text_w, 34.0),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                ui.set_max_width(text_w);
                                                let r1 = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&t.title)
                                                            .font(FontId::new(
                                                                12.0,
                                                                FontFamily::Name(
                                                                    FONT_SEMIBOLD.into(),
                                                                ),
                                                            ))
                                                            .color(tokens.ink_primary),
                                                    )
                                                    .truncate()
                                                    .sense(Sense::click()),
                                                );
                                                let r2 = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&t.artist)
                                                            .size(11.0)
                                                            .color(tokens.ink_muted),
                                                    )
                                                    .truncate()
                                                    .sense(Sense::click()),
                                                );
                                                if r1.clicked() || r2.clicked() {
                                                    ctrl.play_single(t.clone());
                                                }
                                            },
                                        );
                                    },
                                );
                                ui.add_space(4.0);
                            }
                        });
                }
            }
        });
}
