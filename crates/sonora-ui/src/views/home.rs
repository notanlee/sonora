use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::show_resource_grid;
use egui::{vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, RichText, Stroke, Ui};

pub fn show_home(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    ui.label(
        RichText::new("Home")
            .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
            .color(tokens.ink_primary),
    );
    ui.add_space(16.0);

    if !ctrl.auth_status.is_signed_in {
        Frame::NONE
            .fill(tokens.bg_secondary)
            .stroke(Stroke::new(1.0_f32, tokens.hairline))
            .corner_radius(tokens.radius_card)
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                let left_max_w = (ui.available_width() - 134.0).max(160.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_max_width(left_max_w);
                        ui.label(
                            RichText::new("Connect Your Apple Music Subscription")
                                .font(FontId::new(16.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                                .color(tokens.ink_primary),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Sign in with your Apple ID to unlock personal Made For You mixes, Heavy Rotation, Recently Played, full-track Widevine playback, and Library sync.",
                            )
                            .size(12.5)
                            .color(tokens.ink_secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn = egui::Button::new(
                            RichText::new(if ctrl.login_in_flight {
                                "Signing In…"
                            } else {
                                "Sign In Now"
                            })
                            .font(FontId::new(12.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                            .color(Color32::WHITE),
                        )
                        .fill(tokens.accent)
                        .corner_radius(999.0)
                        .min_size(vec2(116.0, 34.0));
                        if ui.add_enabled(!ctrl.login_in_flight, btn).clicked() {
                            ctrl.start_apple_sign_in();
                        }
                    });
                });
            });
        ui.add_space(tokens.section_gap);
    }

    if ctrl.home_loading {
        ui.label(RichText::new("Loading your personalized mixes…").color(tokens.ink_muted));
        return;
    }

    let recs = ctrl.home_recommendations.clone();
    for group in recs {
        let title = group
            .attributes
            .get("title")
            .and_then(|v| {
                v.as_str().or_else(|| {
                    v.get("stringForDisplay").and_then(|s| s.as_str())
                })
            })
            .unwrap_or("Made For You")
            .to_string();
        let items: Vec<_> = group
            .relationships
            .get("contents")
            .map(|r| r.data.iter().take(12).cloned().collect())
            .unwrap_or_default();
        if items.is_empty() {
            continue;
        }
        fonts.ensure_glyphs_for_text(ctx, &title);
        ui.label(
            RichText::new(title)
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        ui.add_space(tokens.section_gap);
    }

    if !ctrl.home_recently_played.is_empty() {
        let items: Vec<_> = ctrl.home_recently_played.iter().take(12).cloned().collect();
        ui.label(
            RichText::new("Recently Played")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        ui.add_space(tokens.section_gap);
    }

    if !ctrl.home_heavy_rotation.is_empty() {
        let items: Vec<_> = ctrl.home_heavy_rotation.iter().take(12).cloned().collect();
        ui.label(
            RichText::new("Heavy Rotation")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        ui.add_space(tokens.section_gap);
    }

    if !ctrl.home_charts_fallback.is_empty()
        && (ctrl.home_recommendations.is_empty() || !ctrl.auth_status.is_signed_in)
    {
        let items = ctrl.home_charts_fallback.clone();
        ui.label(
            RichText::new(format!(
                "Featured Charts ({})",
                ctrl.auth_status.storefront.to_uppercase()
            ))
            .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
            .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        ui.add_space(tokens.section_gap);
    }

    if ctrl.home_recommendations.is_empty()
        && ctrl.home_recently_played.is_empty()
        && ctrl.home_heavy_rotation.is_empty()
        && ctrl.home_charts_fallback.is_empty()
    {
        if !ctrl.library_playlists.is_empty() {
            let items: Vec<_> = ctrl.library_playlists.iter().take(12).cloned().collect();
            ui.label(
                RichText::new("Your Library Playlists")
                    .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                    .color(tokens.ink_primary),
            );
            ui.add_space(10.0);
            show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        } else {
            Frame::NONE
                .fill(tokens.bg_secondary)
                .stroke(Stroke::new(1.0_f32, tokens.hairline))
                .corner_radius(tokens.radius_card)
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 28.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new("Recommendations are unavailable right now.")
                                    .size(13.0)
                                    .color(tokens.ink_secondary),
                            );
                            if ui.button("Refresh Home").clicked() {
                                ctrl.fetch_home_feed();
                            }
                        },
                    );
                });
        }
    }
}
