use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::paint_artwork_image;
use egui::{vec2, FontFamily, FontId, Frame, Margin, RichText, Sense, Stroke, Ui};
use sonora_core::media::{format_artwork_url, resource_to_queue_track};

pub fn show_radio(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    ui.label(
        RichText::new("Radio")
            .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
            .color(tokens.ink_primary),
    );
    ui.add_space(16.0);

    if ctrl.radio_loading {
        ui.label(RichText::new("Loading live Apple Music Radio…").color(tokens.ink_muted));
        return;
    }

    if ctrl.radio_stations.is_empty() {
        Frame::NONE
            .fill(tokens.bg_secondary)
            .stroke(Stroke::new(1.0_f32, tokens.hairline))
            .corner_radius(tokens.radius_card)
            .inner_margin(Margin::same(28))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("No live radio stations returned for this storefront.")
                        .color(tokens.ink_muted),
                );
            });
        return;
    }

    let stations = ctrl.radio_stations.clone();
    let avail_w = ui.available_width().max(300.0);
    let cols = ((avail_w + 14.0) / 360.0).floor().clamp(1.0, 3.0) as usize;
    let card_w = (avail_w - 14.0 * (cols.saturating_sub(1) as f32)) / cols as f32;

    for row in stations.chunks(cols) {
        ui.horizontal(|ui| {
            for st in row {
                let name = st
                    .attributes
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Apple Music Radio");
                let notes = st
                    .attributes
                    .get("editorialNotes")
                    .and_then(|n| n.get("short").or_else(|| n.get("standard")))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let art_url = format_artwork_url(
                    st.attributes
                        .get("artwork")
                        .and_then(|a| a.get("url"))
                        .and_then(|u| u.as_str()),
                    400,
                    400,
                );
                fonts.ensure_glyphs_for_text(ctx, name);

                let frame_resp = Frame::NONE
                    .fill(tokens.bg_secondary)
                    .stroke(Stroke::new(1.0_f32, tokens.hairline))
                    .corner_radius(tokens.radius_card)
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 28.0).max(160.0));
                        ui.horizontal(|ui| {
                            let (art_rect, _) =
                                ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
                            paint_artwork_image(ui, art_rect, &art_url, 256, 10.0, textures, tokens);
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("LIVE")
                                        .font(FontId::new(
                                            10.0,
                                            FontFamily::Name(FONT_SEMIBOLD.into()),
                                        ))
                                        .color(tokens.accent),
                                );
                                ui.label(
                                    RichText::new(name)
                                        .font(FontId::new(
                                            15.0,
                                            FontFamily::Name(FONT_BOLD.into()),
                                        ))
                                        .color(tokens.ink_primary),
                                );
                                if !notes.is_empty() {
                                    ui.label(
                                        RichText::new(notes)
                                            .size(12.0)
                                            .color(tokens.ink_muted),
                                    );
                                }
                            });
                        });
                    })
                    .response;

                if frame_resp.interact(Sense::click()).clicked() {
                    ctrl.play_single(resource_to_queue_track(st));
                }
            }
        });
        ui.add_space(14.0);
    }
}
