use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::tokens::rgb_to_color32;
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::{
    paint_artwork_image, show_resource_grid, show_track_table, TrackTableOptions,
};
use egui::{vec2, Color32, FontFamily, FontId, Frame, Margin, RichText, Sense, Stroke, Ui};
use sonora_core::api::library;
use sonora_core::media::{format_artwork_url, resource_to_queue_track};

pub fn show_album(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    if ctrl.album_loading {
        ui.label(RichText::new("Loading album…").color(tokens.ink_muted));
        return;
    }

    let Some(album) = ctrl.active_album.clone() else {
        ui.label(RichText::new("Album not found.").color(tokens.ink_muted));
        return;
    };

    let attrs = &album.attributes;
    let title = attrs.get("name").and_then(|v| v.as_str()).unwrap_or("Album");
    let artist_name = attrs
        .get("artistName")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let release_date = attrs
        .get("releaseDate")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let copyright = attrs
        .get("copyright")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let art_url = format_artwork_url(
        attrs
            .get("artwork")
            .and_then(|a| a.get("url"))
            .and_then(|u| u.as_str()),
        512,
        512,
    );

    fonts.ensure_glyphs_for_text(ctx, title);
    fonts.ensure_glyphs_for_text(ctx, artist_name);

    if !art_url.is_empty() {
        if let Some((_, hue)) = textures.get_or_request(ctx, &art_url, 512) {
            ctrl.set_target_palette(
                format!("album:{}", album.id),
                hue.primary,
                hue.secondary,
                hue.temperature,
            );
        }
    }

    let pal = ctrl.palette_current;
    let header_bg = rgb_to_color32(pal.header_bg_top);
    let fg_primary = rgb_to_color32(pal.fg_primary);
    let fg_secondary = rgb_to_color32(pal.fg_secondary);
    let fg_muted = rgb_to_color32(pal.fg_muted);

    let tracks: Vec<_> = album
        .relationships
        .get("tracks")
        .map(|r| r.data.iter().map(resource_to_queue_track).collect())
        .unwrap_or_default();
    let artist_id = album
        .relationships
        .get("artists")
        .and_then(|r| r.data.first())
        .map(|a| a.id.clone());

    Frame::NONE
        .fill(header_bg)
        .stroke(Stroke::new(1.0_f32, tokens.hairline))
        .corner_radius(tokens.radius_card)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (art_rect, _) = ui.allocate_exact_size(vec2(190.0, 190.0), Sense::hover());
                paint_artwork_image(ui, art_rect, &art_url, 512, 12.0, textures, tokens);

                ui.add_space(20.0);
                ui.vertical(|ui| {
                    if !release_date.is_empty() {
                        ui.label(RichText::new(release_date).size(11.5).color(fg_muted));
                    }
                    ui.label(
                        RichText::new(title)
                            .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
                            .color(fg_primary),
                    );
                    if !artist_name.is_empty() {
                        let art_btn = ui.add(
                            egui::Button::new(
                                RichText::new(artist_name)
                                    .font(FontId::new(
                                        15.0,
                                        FontFamily::Name(FONT_SEMIBOLD.into()),
                                    ))
                                    .color(rgb_to_color32(pal.accent)),
                            )
                            .frame(false),
                        );
                        if art_btn.clicked() {
                            ctrl.open_artist_by_name_or_id(artist_id.as_deref(), artist_name);
                        }
                    }

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let play_btn = egui::Button::new(
                            RichText::new("▶  Play").color(Color32::WHITE),
                        )
                        .fill(tokens.accent)
                        .corner_radius(999.0)
                        .min_size(vec2(96.0, 34.0));
                        if ui.add_enabled(!tracks.is_empty(), play_btn).clicked() {
                            ctrl.play_tracks(tracks.clone(), 0);
                        }

                        if ui
                            .add_enabled(
                                !tracks.is_empty(),
                                egui::Button::new(RichText::new("Shuffle").color(fg_primary))
                                    .corner_radius(999.0)
                                    .min_size(vec2(90.0, 34.0)),
                            )
                            .clicked()
                        {
                            ctrl.play_shuffled(tracks.clone());
                        }

                        if ui
                            .add(
                                egui::Button::new(RichText::new("+ Add").color(fg_primary))
                                    .corner_radius(999.0)
                                    .min_size(vec2(76.0, 34.0)),
                            )
                            .clicked()
                        {
                            let api = ctrl.api.clone();
                            let alb_id = album.id.clone();
                            ctrl.tokio.spawn(async move {
                                let _ = library::add_to_library(&api, "albums", &alb_id).await;
                            });
                            ctrl.push_toast("Album added to Library", None, false);
                        }
                    });
                    let _ = fg_secondary;
                });
            });
        });

    ui.add_space(16.0);
    let opts = TrackTableOptions {
        show_artwork: false,
        show_album: false,
        max_height: Some(420.0),
        ..Default::default()
    };
    show_track_table(
        ui,
        ctx,
        "album_tracks",
        &tracks,
        &opts,
        ctrl,
        textures,
        tokens,
        fonts,
    );

    if !copyright.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new(copyright).size(11.0).color(tokens.ink_muted));
    }

    for (key, label) in [
        ("other-versions", "Other Versions"),
        ("related-albums", "More Like This"),
    ] {
        if let Some(rel) = album.views.get(key) {
            if !rel.data.is_empty() {
                ui.add_space(18.0);
                ui.label(
                    RichText::new(label)
                        .font(FontId::new(17.0, FontFamily::Name(FONT_BOLD.into())))
                        .color(tokens.ink_primary),
                );
                ui.add_space(8.0);
                let items: Vec<_> = rel.data.iter().take(6).cloned().collect();
                show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
            }
        }
    }
}
