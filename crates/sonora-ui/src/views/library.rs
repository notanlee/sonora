use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::{
    segmented_pill, show_resource_grid, show_track_table, styled_text_input, StyledInputOptions,
    TrackTableOptions,
};
use egui::{
    vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, RichText, ScrollArea, Stroke,
    Ui,
};
use sonora_core::media::cached_track_to_queue_track;
use sonora_core::models::AppRoute;
use std::collections::BTreeMap;

pub fn show_library(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    let section_title = match ctrl.route {
        AppRoute::LibraryRecent => "Recently Added",
        AppRoute::LibraryArtists => "Artists",
        AppRoute::LibraryAlbums => "Albums",
        AppRoute::LibrarySongs => "Songs",
        AppRoute::LibraryGenres => "Genres",
        AppRoute::LibraryVideos => "Music Videos",
        AppRoute::LibraryPlaylists => "Playlists",
        _ => "Library",
    };

    if !ctrl.auth_status.is_signed_in && ctrl.library_tracks.is_empty() {
        Frame::NONE
            .fill(tokens.bg_secondary)
            .stroke(Stroke::new(1.0_f32, tokens.hairline))
            .corner_radius(tokens.radius_card)
            .inner_margin(Margin::same(28))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Your Library")
                            .font(FontId::new(22.0, FontFamily::Name(FONT_BOLD.into())))
                            .color(tokens.ink_primary),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Sign in with your Apple ID to sync your songs, albums, artists, and playlists into Sonora's local SQLite cache.",
                        )
                        .size(12.5)
                        .color(tokens.ink_secondary),
                    );
                    ui.add_space(14.0);
                    let btn = egui::Button::new(
                        RichText::new("Sign In with Apple ID").color(Color32::WHITE),
                    )
                    .fill(tokens.accent)
                    .corner_radius(999.0);
                    if ui.add(btn).clicked() {
                        ctrl.start_apple_sign_in();
                    }
                });
            });
        return;
    }

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!("LIBRARY CACHE ({} SONGS)", ctrl.library_tracks.len()))
                    .font(FontId::new(10.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                    .color(tokens.ink_muted),
            );
            ui.label(
                RichText::new(section_title)
                    .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
                    .color(tokens.ink_primary),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let sync_btn = egui::Button::new(if ctrl.library_syncing {
                "Syncing…"
            } else {
                "Sync Library"
            });
            if ui.add_enabled(!ctrl.library_syncing, sync_btn).clicked() {
                ctrl.sync_library();
            }
            if ctrl.route == AppRoute::LibraryPlaylists {
                let new_btn = egui::Button::new(
                    RichText::new("+ New Playlist").color(Color32::WHITE),
                )
                .fill(tokens.accent)
                .corner_radius(999.0);
                if ui.add(new_btn).clicked() {
                    ctrl.open_create_playlist_modal(Vec::new());
                }
            }
        });
    });

    ui.add_space(14.0);

    match ctrl.route {
        AppRoute::LibraryRecent => {
            let items: Vec<_> = ctrl.library_albums.iter().take(24).cloned().collect();
            show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        }
        AppRoute::LibraryAlbums => {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(RichText::new("Sort by:").size(12.0).color(tokens.ink_muted));
                    if segmented_pill(
                        ui,
                        "album_sort_title",
                        !ctrl.library_album_sort_artist,
                        "Title",
                        tokens,
                    )
                    .clicked()
                    {
                        ctrl.library_album_sort_artist = false;
                        ctrl.mark_library_albums_dirty();
                    }
                    if segmented_pill(
                        ui,
                        "album_sort_artist",
                        ctrl.library_album_sort_artist,
                        "Artist",
                        tokens,
                    )
                    .clicked()
                    {
                        ctrl.library_album_sort_artist = true;
                        ctrl.mark_library_albums_dirty();
                    }
                },
            );
            ui.add_space(10.0);
            let sorted = ctrl.get_sorted_library_albums().to_vec();
            show_resource_grid(ui, ctx, &sorted, ctrl, textures, tokens, fonts);
        }
        AppRoute::LibrarySongs => {
            let edit_resp = styled_text_input(
                ui,
                "library_songs_filter",
                &mut ctrl.library_filter,
                "Instant Rust fuzzy filter across songs…",
                StyledInputOptions {
                    desired_width: 340.0,
                    compact: false,
                    leading_search_icon: true,
                    show_clear_button: true,
                    password: false,
                },
                tokens,
            );
            if edit_resp.changed() {
                let q = ctrl.library_filter.clone();
                ctrl.filter_library_songs(&q);
            }
            ui.add_space(10.0);

            let source = ctrl
                .library_fuzzy_tracks
                .as_ref()
                .unwrap_or(&ctrl.library_tracks);
            let tracks: Vec<_> = source.iter().map(cached_track_to_queue_track).collect();
            let opts = TrackTableOptions {
                show_artwork: true,
                show_album: true,
                max_height: Some((ui.available_height() - 20.0).max(260.0)),
                ..Default::default()
            };
            show_track_table(
                ui,
                ctx,
                "library_songs",
                &tracks,
                &opts,
                ctrl,
                textures,
                tokens,
                fonts,
            );
        }
        AppRoute::LibraryArtists => {
            let mut names: Vec<String> = if !ctrl.library_artists.is_empty() {
                ctrl.library_artists
                    .iter()
                    .filter_map(|a| {
                        a.attributes
                            .get("name")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string)
                    })
                    .collect()
            } else {
                let mut set: Vec<String> = ctrl
                    .library_tracks
                    .iter()
                    .map(|t| t.artist_name.clone())
                    .collect();
                set.sort();
                set.dedup();
                set
            };
            names.sort();
            names.dedup();

            let active_name = ctrl
                .library_selected_artist
                .clone()
                .or_else(|| names.first().cloned())
                .unwrap_or_default();

            let panel_h = (ui.available_height() - 20.0).max(280.0);
            ui.horizontal_top(|ui| {
                Frame::NONE
                    .fill(tokens.bg_secondary)
                    .stroke(Stroke::new(1.0_f32, tokens.hairline))
                    .corner_radius(tokens.radius_card)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(230.0);
                        ui.set_height(panel_h);
                        ScrollArea::vertical()
                            .id_salt("lib_artists_list")
                            .show_rows(ui, 30.0, names.len(), |ui, range| {
                                for i in range {
                                    let n = &names[i];
                                    fonts.ensure_glyphs_for_text(ctx, n);
                                    let selected = n == &active_name;
                                    let lbl = egui::Button::new(
                                        RichText::new(n)
                                            .size(13.0)
                                            .color(if selected {
                                                tokens.accent
                                            } else {
                                                tokens.ink_primary
                                            }),
                                    )
                                    .fill(if selected {
                                        tokens.accent_soft
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .corner_radius(6.0)
                                    .min_size(vec2(ui.available_width(), 26.0))
                                    .truncate();
                                    if ui.add(lbl).clicked() {
                                        ctrl.library_selected_artist = Some(n.clone());
                                    }
                                }
                            });
                    });

                ui.add_space(12.0);
                let artist_tracks: Vec<_> = ctrl
                    .library_tracks
                    .iter()
                    .filter(|t| t.artist_name.eq_ignore_ascii_case(&active_name))
                    .map(cached_track_to_queue_track)
                    .collect();
                let opts = TrackTableOptions {
                    show_artwork: true,
                    show_album: true,
                    max_height: Some(panel_h),
                    ..Default::default()
                };
                show_track_table(
                    ui,
                    ctx,
                    "lib_artist_tracks",
                    &artist_tracks,
                    &opts,
                    ctrl,
                    textures,
                    tokens,
                    fonts,
                );
            });
        }
        AppRoute::LibraryPlaylists => {
            let items = ctrl.library_playlists.clone();
            show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
        }
        AppRoute::LibraryGenres => {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for t in &ctrl.library_tracks {
                let g = t.genre.clone().unwrap_or_else(|| "Other".into());
                *counts.entry(g).or_default() += 1;
            }
            let genres: Vec<(String, usize)> = counts.into_iter().collect();
            ui.horizontal_wrapped(|ui| {
                for (genre, count) in genres {
                    let btn = Frame::NONE
                        .fill(tokens.bg_secondary)
                        .stroke(Stroke::new(1.0_f32, tokens.hairline))
                        .corner_radius(10.0)
                        .inner_margin(Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.set_min_width(150.0);
                            ui.label(
                                RichText::new(&genre)
                                    .font(FontId::new(14.0, FontFamily::Name(FONT_BOLD.into())))
                                    .color(tokens.ink_primary),
                            );
                            ui.label(
                                RichText::new(format!("{count} tracks"))
                                    .size(11.5)
                                    .color(tokens.ink_muted),
                            );
                        })
                        .response;
                    if btn.interact(egui::Sense::click()).clicked() {
                        ctrl.library_filter = genre.clone();
                        ctrl.filter_library_songs(&genre);
                        ctrl.navigate(AppRoute::LibrarySongs);
                    }
                }
            });
        }
        AppRoute::LibraryVideos => {
            if ctrl.library_videos.is_empty() {
                ui.label(
                    RichText::new("No music videos in your library yet.").color(tokens.ink_muted),
                );
            } else {
                let items = ctrl.library_videos.clone();
                show_resource_grid(ui, ctx, &items, ctrl, textures, tokens, fonts);
            }
        }
        _ => {}
    }
}
