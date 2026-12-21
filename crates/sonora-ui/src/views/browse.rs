use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD};
use crate::views::components::{show_resource_grid, show_track_table, TrackTableOptions};
use egui::{FontFamily, FontId, Frame, Margin, RichText, Stroke, Ui};
use sonora_core::media::resource_to_queue_track;
use sonora_core::models::AppRoute;

pub fn show_browse(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    ui.label(
        RichText::new("Browse")
            .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
            .color(tokens.ink_primary),
    );
    ui.add_space(16.0);

    if ctrl.browse_loading {
        ui.label(RichText::new("Loading Apple Music charts…").color(tokens.ink_muted));
        return;
    }

    if !ctrl.browse_playlists.is_empty() {
        let items: Vec<_> = ctrl.browse_playlists.iter().take(12).cloned().collect();
        ui.label(
            RichText::new("Top Playlists")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        ui.add_space(tokens.section_gap);
    }

    if !ctrl.browse_albums.is_empty() {
        let items: Vec<_> = ctrl.browse_albums.iter().take(12).cloned().collect();
        ui.label(
            RichText::new("Top Albums")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        ui.add_space(tokens.section_gap);
    }

    if !ctrl.browse_songs.is_empty() {
        let tracks: Vec<_> = ctrl.browse_songs.iter().map(resource_to_queue_track).collect();
        ui.label(
            RichText::new("Top Songs")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        let opts = TrackTableOptions {
            show_artwork: true,
            show_album: true,
            max_height: Some(380.0),
            ..Default::default()
        };
        show_track_table(
            ui,
            ctx,
            "browse_songs",
            &tracks,
            &opts,
            ctrl,
            textures,
            tokens,
            fonts,
        );
        ui.add_space(tokens.section_gap);
    }

    if !ctrl.browse_videos.is_empty() {
        let items: Vec<_> = ctrl.browse_videos.iter().take(10).cloned().collect();
        ui.label(
            RichText::new("Top Music Videos")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        ui.add_space(tokens.section_gap);
    }

    if !ctrl.browse_genres.is_empty() {
        ui.label(
            RichText::new("Moods & Genres")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(10.0);
        let genre_names: Vec<String> = ctrl
            .browse_genres
            .iter()
            .take(28)
            .filter_map(|g| g.attributes.get("name").and_then(|v| v.as_str()).map(ToString::to_string))
            .collect();
        ui.horizontal_wrapped(|ui| {
            for name in genre_names {
                fonts.ensure_glyphs_for_text(ctx, &name);
                let resp = Frame::NONE
                    .fill(tokens.bg_secondary)
                    .stroke(Stroke::new(1.0_f32, tokens.hairline))
                    .corner_radius(999.0)
                    .inner_margin(Margin::symmetric(14, 6))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&name).size(12.0).color(tokens.ink_primary))
                    })
                    .response;
                if resp.interact(egui::Sense::click()).clicked() {
                    ctrl.search_query = name.clone();
                    ctrl.navigate(AppRoute::Search(name.clone()));
                    ctrl.execute_search(name);
                }
            }
        });
    }
}
