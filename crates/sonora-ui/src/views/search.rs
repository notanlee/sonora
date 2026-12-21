use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::{
    segmented_pill, show_resource_grid, show_track_table, styled_text_input, StyledInputOptions,
    TrackTableOptions,
};
use egui::{vec2, Align, FontFamily, FontId, Layout, RichText, Ui};
use sonora_core::media::resource_to_queue_track;

const BROWSE_CATEGORIES: [&str; 10] = [
    "Pop",
    "Hip-Hop / Rap",
    "V-Pop",
    "R&B / Soul",
    "Indie",
    "Electronic",
    "Chill",
    "K-Pop",
    "Lo-Fi",
    "Rock",
];

pub fn show_search(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 36.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(
                RichText::new("Search")
                    .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
                    .color(tokens.ink_primary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if segmented_pill(
                    ui,
                    "search_scope_lib",
                    ctrl.search_scope_library,
                    "Your Library",
                    tokens,
                )
                .clicked()
                {
                    ctrl.search_scope_library = true;
                    if !ctrl.search_query.trim().is_empty() {
                        let q = ctrl.search_query.clone();
                        ctrl.execute_search(q);
                    }
                }
                if segmented_pill(
                    ui,
                    "search_scope_apple",
                    !ctrl.search_scope_library,
                    "Apple Music",
                    tokens,
                )
                .clicked()
                {
                    ctrl.search_scope_library = false;
                    if !ctrl.search_query.trim().is_empty() {
                        let q = ctrl.search_query.clone();
                        ctrl.execute_search(q);
                    }
                }
            });
        },
    );

    ui.add_space(12.0);

    let edit_resp = styled_text_input(
        ui,
        "main_search_input",
        &mut ctrl.search_query,
        "Artists, songs, albums, playlists…",
        StyledInputOptions {
            desired_width: f32::INFINITY,
            compact: false,
            leading_search_icon: true,
            show_clear_button: true,
            password: false,
        },
        tokens,
    );
    if edit_resp.changed() {
        let q = ctrl.search_query.clone();
        ctrl.request_search_hints(&q);
    }
    if edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let q = ctrl.search_query.clone();
        ctrl.execute_search(q);
    }

    if !ctrl.search_hints.is_empty() {
        ui.add_space(8.0);
        let hints = ctrl.search_hints.clone();
        ui.horizontal_wrapped(|ui| {
            for h in hints {
                fonts.ensure_glyphs_for_text(ctx, &h);
                if ui.button(&h).clicked() {
                    ctrl.search_query = h.clone();
                    ctrl.execute_search(h);
                }
            }
        });
    }

    ui.add_space(16.0);

    if ctrl.search_results.is_empty() && !ctrl.search_loading {
        if !ctrl.recent_searches.is_empty() {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 22.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new("RECENT SEARCHES")
                            .font(FontId::new(11.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                            .color(tokens.ink_muted),
                    );
                    if ui.small_button("Clear").clicked() {
                        let _ = ctrl.db.clear_recent_searches();
                        ctrl.recent_searches.clear();
                    }
                },
            );
            ui.add_space(6.0);
            let rec = ctrl.recent_searches.clone();
            ui.horizontal_wrapped(|ui| {
                for term in rec {
                    if ui.button(&term).clicked() {
                        ctrl.search_query = term.clone();
                        ctrl.execute_search(term);
                    }
                }
            });
            ui.add_space(16.0);
        }

        ui.label(
            RichText::new("BROWSE CATEGORIES")
                .font(FontId::new(11.0, FontFamily::Name(FONT_SEMIBOLD.into())))
                .color(tokens.ink_muted),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for cat in BROWSE_CATEGORIES {
                if ui.button(cat).clicked() {
                    ctrl.search_scope_library = false;
                    ctrl.search_query = cat.to_string();
                    ctrl.execute_search(cat.to_string());
                }
            }
        });
        return;
    }

    if ctrl.search_loading {
        ui.label(RichText::new("Searching…").color(tokens.ink_muted));
        return;
    }

    let songs = ctrl
        .search_results
        .get("songs")
        .or_else(|| ctrl.search_results.get("library-songs"))
        .cloned()
        .unwrap_or_default();
    if !songs.is_empty() {
        let tracks: Vec<_> = songs.iter().map(resource_to_queue_track).collect();
        ui.label(
            RichText::new("Songs")
                .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                .color(tokens.ink_primary),
        );
        ui.add_space(8.0);
        let opts = TrackTableOptions {
            show_artwork: true,
            show_album: true,
            max_height: Some(340.0),
            ..Default::default()
        };
        show_track_table(
            ui,
            ctx,
            "search_songs",
            &tracks,
            &opts,
            ctrl,
            textures,
            tokens,
            fonts,
        );
        ui.add_space(tokens.section_gap);
    }

    for (key, label) in [
        ("albums", "Albums"),
        ("library-albums", "Albums"),
        ("artists", "Artists"),
        ("library-artists", "Artists"),
        ("playlists", "Playlists"),
        ("library-playlists", "Playlists"),
        ("stations", "Stations"),
    ] {
        if let Some(items) = ctrl.search_results.get(key).cloned() {
            if !items.is_empty() {
                ui.label(
                    RichText::new(label)
                        .font(FontId::new(18.0, FontFamily::Name(FONT_BOLD.into())))
                        .color(tokens.ink_primary),
                );
                ui.add_space(8.0);
                let slice: Vec<_> = items.into_iter().take(12).collect();
                show_resource_grid(ui, ctx, &slice, ctrl, textures, tokens, fonts);
                ui.add_space(tokens.section_gap);
            }
        }
    }
}
