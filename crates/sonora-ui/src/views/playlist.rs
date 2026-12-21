use crate::controller::AppController;
use crate::textures::TextureCache;
use crate::theme::tokens::rgb_to_color32;
use crate::theme::{FontManager, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::{
    paint_artwork_image, show_track_table, styled_text_input, StyledInputOptions, TrackTableAction,
    TrackTableOptions,
};
use egui::{
    vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, Ui,
};
use sonora_core::media::{cached_track_to_queue_track, format_artwork_url, resource_to_queue_track};
use sonora_core::models::QueueTrack;

pub fn show_playlist(
    ui: &mut Ui,
    ctx: &egui::Context,
    ctrl: &mut AppController,
    textures: &mut TextureCache,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    if ctrl.playlist_loading {
        ui.label(RichText::new("Loading playlist…").color(tokens.ink_muted));
        return;
    }

    let Some(pl) = ctrl.active_playlist.clone() else {
        ui.label(RichText::new("Playlist not found.").color(tokens.ink_muted));
        return;
    };

    let attrs = &pl.attributes;
    let name = attrs
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Playlist");
    let desc = attrs
        .get("description")
        .and_then(|d| d.get("standard").or_else(|| d.get("short")))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let curator = attrs
        .get("curatorName")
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

    fonts.ensure_glyphs_for_text(ctx, name);
    if !desc.is_empty() {
        fonts.ensure_glyphs_for_text(ctx, desc);
    }

    if !art_url.is_empty() {
        if let Some((_, hue)) = textures.get_or_request(ctx, &art_url, 512) {
            ctrl.set_target_palette(
                format!("playlist:{}", pl.id),
                hue.primary,
                hue.secondary,
                hue.temperature,
            );
        }
    }

    let is_editable = pl.id.starts_with("p.")
        || pl.id.starts_with("local-pl-")
        || pl.resource_type == "library-playlists";
    let is_local_only = pl
        .meta
        .get("isLocalOnly")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| pl.id.starts_with("local-pl-"));
    let has_local_changes = pl
        .meta
        .get("hasLocalChanges")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let all_tracks: Vec<QueueTrack> = pl
        .relationships
        .get("tracks")
        .map(|r| r.data.iter().map(resource_to_queue_track).collect())
        .unwrap_or_default();

    let filter_q = ctrl.playlist_filter.trim().to_lowercase();
    let filtered_entries: Vec<(usize, QueueTrack)> = all_tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            if filter_q.is_empty() {
                true
            } else {
                t.title.to_lowercase().contains(&filter_q)
                    || t.artist.to_lowercase().contains(&filter_q)
                    || t.album.to_lowercase().contains(&filter_q)
            }
        })
        .map(|(i, t)| (i, t.clone()))
        .collect();
    let visible_tracks: Vec<QueueTrack> = filtered_entries.iter().map(|(_, t)| t.clone()).collect();

    let pal = ctrl.palette_current;
    let header_bg = rgb_to_color32(pal.header_bg_top);
    let fg_primary = rgb_to_color32(pal.fg_primary);
    let fg_muted = rgb_to_color32(pal.fg_muted);

    Frame::NONE
        .fill(header_bg)
        .stroke(Stroke::new(1.0_f32, tokens.hairline))
        .corner_radius(tokens.radius_card)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (art_rect, _) = ui.allocate_exact_size(vec2(180.0, 180.0), Sense::hover());
                paint_artwork_image(ui, art_rect, &art_url, 512, 12.0, textures, tokens);

                ui.add_space(20.0);
                ui.vertical(|ui| {
                    let status_note = if is_local_only {
                        " • Local Sonora"
                    } else if has_local_changes {
                        " • Local SQLite Edits"
                    } else {
                        ""
                    };
                    ui.label(
                        RichText::new(format!(
                            "PLAYLIST • {} TRACKS{}",
                            all_tracks.len(),
                            status_note
                        ))
                        .font(FontId::new(10.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(fg_muted),
                    );
                    ui.label(
                        RichText::new(name)
                            .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
                            .color(fg_primary),
                    );
                    if !curator.is_empty() {
                        ui.label(
                            RichText::new(curator)
                                .font(FontId::new(13.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                                .color(rgb_to_color32(pal.accent)),
                        );
                    }
                    if !desc.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(desc).size(12.0).color(fg_muted));
                    }

                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        let play_btn = egui::Button::new(
                            RichText::new("▶  Play").color(Color32::WHITE),
                        )
                        .fill(tokens.accent)
                        .corner_radius(999.0)
                        .min_size(vec2(0.0, 28.0));
                        if ui.add_enabled(!visible_tracks.is_empty(), play_btn).clicked() {
                            ctrl.play_tracks(visible_tracks.clone(), 0);
                        }
                        if ui
                            .add_enabled(
                                !visible_tracks.is_empty(),
                                egui::Button::new("Shuffle")
                                    .corner_radius(999.0)
                                    .min_size(vec2(0.0, 28.0)),
                            )
                            .clicked()
                        {
                            ctrl.play_shuffled(visible_tracks.clone());
                        }
                        if is_editable {
                            if ui
                                .add(egui::Button::new("Edit").min_size(vec2(0.0, 28.0)))
                                .clicked()
                            {
                                ctrl.open_edit_playlist_modal(&pl);
                            }
                            if ui
                                .add(egui::Button::new("+ Add Songs").min_size(vec2(0.0, 28.0)))
                                .clicked()
                            {
                                ctrl.playlist_add_picker_open = !ctrl.playlist_add_picker_open;
                            }
                            if !ctrl.playlist_confirm_delete {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Delete").color(tokens.danger),
                                        )
                                        .min_size(vec2(0.0, 28.0)),
                                    )
                                    .clicked()
                                {
                                    ctrl.playlist_confirm_delete = true;
                                }
                            } else {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Confirm Delete").color(tokens.danger),
                                        )
                                        .min_size(vec2(0.0, 28.0)),
                                    )
                                    .clicked()
                                {
                                    ctrl.delete_playlist(pl.id.clone());
                                }
                                if ui
                                    .add(egui::Button::new("Cancel").min_size(vec2(0.0, 28.0)))
                                    .clicked()
                                {
                                    ctrl.playlist_confirm_delete = false;
                                }
                            }
                        }
                        let filter_w = ui.available_width().clamp(140.0, 180.0);
                        styled_text_input(
                            ui,
                            "playlist_filter_input",
                            &mut ctrl.playlist_filter,
                            "Filter playlist…",
                            StyledInputOptions {
                                desired_width: filter_w,
                                compact: true,
                                leading_search_icon: true,
                                show_clear_button: true,
                                password: false,
                            },
                            tokens,
                        );
                    });
                });
            });
        });

    if is_editable && ctrl.playlist_add_picker_open {
        ui.add_space(12.0);
        Frame::NONE
            .fill(tokens.bg_secondary)
            .stroke(Stroke::new(1.0_f32, tokens.hairline))
            .corner_radius(tokens.radius_card)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 28.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let picker_w = (ui.available_width() - 80.0).clamp(150.0, 340.0);
                        let resp = styled_text_input(
                            ui,
                            "playlist_add_picker_input",
                            &mut ctrl.playlist_add_query,
                            "Search library or Apple Music songs to add…",
                            StyledInputOptions {
                                desired_width: picker_w,
                                compact: true,
                                leading_search_icon: true,
                                show_clear_button: true,
                                password: false,
                            },
                            tokens,
                        );
                        if resp.changed() {
                            let q = ctrl.playlist_add_query.clone();
                            ctrl.search_catalog_for_playlist_picker(q);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new("Close").min_size(vec2(0.0, 28.0)))
                                .clicked()
                            {
                                ctrl.playlist_add_picker_open = false;
                            }
                        });
                    },
                );
                ui.add_space(8.0);
                let q_lower = ctrl.playlist_add_query.trim().to_lowercase();
                let mut candidates: Vec<QueueTrack> = ctrl
                    .library_tracks
                    .iter()
                    .filter(|t| {
                        q_lower.is_empty()
                            || t.name.to_lowercase().contains(&q_lower)
                            || t.artist_name.to_lowercase().contains(&q_lower)
                    })
                    .take(12)
                    .map(cached_track_to_queue_track)
                    .collect();
                for hit in &ctrl.playlist_add_catalog_hits {
                    if !candidates.iter().any(|c| c.id == hit.id) {
                        candidates.push(hit.clone());
                    }
                }
                ScrollArea::vertical()
                    .id_salt("playlist_add_picker")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        for cand in candidates {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), 24.0),
                                Layout::right_to_left(Align::Center),
                                |ui| {
                                    if ui.small_button("+ Add").clicked() {
                                        ctrl.add_track_to_playlist(pl.id.clone(), cand.clone());
                                    }
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{} — {}",
                                                    cand.title, cand.artist
                                                ))
                                                .size(12.5)
                                                .color(tokens.ink_primary),
                                            )
                                            .truncate(),
                                        );
                                    });
                                },
                            );
                        }
                    });
            });
    }

    ui.add_space(14.0);
    let opts = TrackTableOptions {
        show_artwork: true,
        show_album: true,
        can_edit: is_editable,
        can_reorder: is_editable && filter_q.is_empty(),
        max_height: Some((ui.available_height() - 16.0).max(260.0)),
    };
    if let Some(action) = show_track_table(
        ui,
        ctx,
        "playlist_tracks",
        &visible_tracks,
        &opts,
        ctrl,
        textures,
        tokens,
        fonts,
    ) {
        match action {
            TrackTableAction::Remove(vis_idx) => {
                if let Some((raw_idx, _)) = filtered_entries.get(vis_idx) {
                    let mut next = all_tracks;
                    next.remove(*raw_idx);
                    ctrl.update_playlist_tracks(pl.id, next);
                }
            }
            TrackTableAction::Reorder(from, to) => {
                if from < all_tracks.len() && to < all_tracks.len() {
                    let mut next = all_tracks;
                    let item = next.remove(from);
                    next.insert(to, item);
                    ctrl.update_playlist_tracks(pl.id, next);
                }
            }
        }
    }
}
