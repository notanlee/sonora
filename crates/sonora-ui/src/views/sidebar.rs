use crate::controller::AppController;
use crate::theme::icons::{draw_sf_icon, SfIcon};
use crate::theme::{
    animate_bool, lerp_color, scale_alpha, FontManager, ThemeTokens, FONT_REGULAR, FONT_SEMIBOLD,
};
use crate::views::components::layout_single_line_truncated;
use egui::{vec2, Align, FontFamily, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke};
use sonora_core::models::AppRoute;

pub fn show_sidebar(
    parent_ui: &mut egui::Ui,
    ctrl: &mut AppController,
    tokens: &ThemeTokens,
    fonts: &mut FontManager,
) {
    let ctx = &parent_ui.ctx().clone();
    let frame = egui::Frame::NONE
        .fill(tokens.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, tokens.hairline))
        .inner_margin(Margin::symmetric(10, 12));

    let max_sidebar_h = parent_ui.available_rect_before_wrap().height().max(80.0);
    egui::Panel::left("sonora_sidebar")
        .exact_size(tokens.sidebar_width)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame)
        .show_inside(parent_ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.set_max_width((tokens.sidebar_width - 20.0).max(120.0));
            ui.set_max_height((max_sidebar_h - 24.0).max(60.0));
            // Bottom footer: Account + Settings pinned at bottom
            egui::Panel::bottom("sidebar_footer")
                .show_separator_line(false)
                .frame(egui::Frame::NONE.inner_margin(Margin {
                    top: 8,
                    ..Margin::ZERO
                }))
                .show_inside(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    if !ctrl.auth_status.is_signed_in {
                        let btn = egui::Button::new(
                            RichText::new(if ctrl.login_in_flight {
                                "Signing in…"
                            } else {
                                "Sign in to Apple Music"
                            })
                            .font(FontId::new(12.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                            .color(tokens.accent_ink),
                        )
                        .fill(tokens.accent)
                        .corner_radius(8.0)
                        .min_size(vec2(ui.available_width(), 32.0));
                        if ui.add_enabled(!ctrl.login_in_flight, btn).clicked() {
                            ctrl.start_apple_sign_in();
                        }
                    } else {
                        egui::Frame::NONE
                            .fill(tokens.bg_card_hover)
                            .corner_radius(8.0)
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(ui.available_width(), 18.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        let (dot_rect, _) =
                                            ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            4.0,
                                            tokens.success,
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "Apple Music ({})",
                                                ctrl.auth_status.storefront.to_uppercase()
                                            ))
                                            .font(FontId::new(
                                                12.0,
                                                FontFamily::Name(FONT_SEMIBOLD.into()),
                                            ))
                                            .color(tokens.ink_primary),
                                        );
                                    },
                                );
                            });
                    }

                    ui.add_space(4.0);
                    let settings_active = ctrl.route == AppRoute::Settings;
                    if sidebar_nav_item(
                        ui,
                        "nav_settings",
                        "Settings",
                        Some(SfIcon::Settings),
                        settings_active,
                        tokens,
                    ) {
                        ctrl.navigate(AppRoute::Settings);
                    }
                });

            // Scrollable Source List strictly bounded to remaining sidebar height
            let scroll_h = ui.available_height().max(40.0);
            ui.allocate_ui(vec2(ui.available_width(), scroll_h), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("sidebar_source_scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                    section_header(ui, "APPLE MUSIC", tokens);
                    if sidebar_nav_item(
                        ui,
                        "nav_home",
                        "Listen Now",
                        Some(SfIcon::Home),
                        ctrl.route == AppRoute::Home,
                        tokens,
                    ) {
                        ctrl.navigate(AppRoute::Home);
                    }
                    if sidebar_nav_item(
                        ui,
                        "nav_browse",
                        "Browse",
                        Some(SfIcon::Browse),
                        ctrl.route == AppRoute::Browse,
                        tokens,
                    ) {
                        ctrl.navigate(AppRoute::Browse);
                    }
                    if sidebar_nav_item(
                        ui,
                        "nav_radio",
                        "Radio",
                        Some(SfIcon::Radio),
                        ctrl.route == AppRoute::Radio,
                        tokens,
                    ) {
                        ctrl.navigate(AppRoute::Radio);
                    }
                    if sidebar_nav_item(
                        ui,
                        "nav_search",
                        "Search",
                        Some(SfIcon::Search),
                        matches!(ctrl.route, AppRoute::Search(_)),
                        tokens,
                    ) {
                        let q = ctrl.search_query.clone();
                        ctrl.navigate(AppRoute::Search(q));
                    }

                    // Pinned playlists
                    let pinned: Vec<(String, String)> = ctrl
                        .library_playlists
                        .iter()
                        .filter(|p| ctrl.pinned_playlist_ids.contains(&p.id))
                        .map(|p| {
                            let name = p
                                .attributes
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Untitled")
                                .to_string();
                            (p.id.clone(), name)
                        })
                        .collect();

                    if !pinned.is_empty() {
                        ui.add_space(12.0);
                        section_header(ui, "PINS", tokens);
                        for (pid, pname) in pinned {
                            fonts.ensure_glyphs_for_text(ctx, &pname);
                            let active = matches!(
                                &ctrl.route,
                                AppRoute::Playlist { id, .. } if id == &pid
                            );
                            if sidebar_nav_item(
                                ui,
                                ("nav_pin", &pid),
                                &pname,
                                Some(SfIcon::Pin),
                                active,
                                tokens,
                            ) {
                                ctrl.navigate(AppRoute::Playlist {
                                    id: pid,
                                    is_library: true,
                                });
                            }
                        }
                    }

                    ui.add_space(12.0);
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 22.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            section_header(ui, "LIBRARY", tokens);
                            if ctrl.auth_status.is_signed_in {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (r, resp) =
                                        ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
                                    if resp.hovered() {
                                        ui.painter().rect_filled(r, 5.0, tokens.bg_card_hover);
                                    }
                                    draw_sf_icon(
                                        ui.painter(),
                                        r.shrink(4.0),
                                        SfIcon::Sync,
                                        if ctrl.library_syncing {
                                            tokens.accent
                                        } else {
                                            tokens.ink_muted
                                        },
                                    );
                                    if resp.on_hover_text("Sync Library").clicked() {
                                        ctrl.sync_library();
                                    }
                                });
                            }
                        },
                    );

                    for (id_key, label, target) in [
                        ("lib_recent", "Recently Added", AppRoute::LibraryRecent),
                        ("lib_artists", "Artists", AppRoute::LibraryArtists),
                        ("lib_albums", "Albums", AppRoute::LibraryAlbums),
                        ("lib_songs", "Songs", AppRoute::LibrarySongs),
                        ("lib_genres", "Genres", AppRoute::LibraryGenres),
                        ("lib_videos", "Music Videos", AppRoute::LibraryVideos),
                    ] {
                        let active = ctrl.route == target;
                        if sidebar_nav_item(ui, id_key, label, None, active, tokens) {
                            ctrl.navigate(target);
                        }
                    }

                    ui.add_space(12.0);
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 22.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            section_header(ui, "PLAYLISTS", tokens);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (r, resp) =
                                    ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, 5.0, tokens.bg_card_hover);
                                }
                                draw_sf_icon(
                                    ui.painter(),
                                    r.shrink(4.0),
                                    SfIcon::Plus,
                                    tokens.ink_muted,
                                );
                                if resp.on_hover_text("New Playlist").clicked() {
                                    ctrl.open_create_playlist_modal(Vec::new());
                                }
                            });
                        },
                    );

                    if sidebar_nav_item(
                        ui,
                        "lib_all_playlists",
                        "All Playlists",
                        None,
                        ctrl.route == AppRoute::LibraryPlaylists,
                        tokens,
                    ) {
                        ctrl.navigate(AppRoute::LibraryPlaylists);
                    }

                    let pl_items: Vec<(String, String)> = ctrl
                        .library_playlists
                        .iter()
                        .map(|p| {
                            let name = p
                                .attributes
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Untitled")
                                .to_string();
                            (p.id.clone(), name)
                        })
                        .collect();

                    for (pid, pname) in pl_items {
                        fonts.ensure_glyphs_for_text(ctx, &pname);
                        let active = matches!(
                            &ctrl.route,
                            AppRoute::Playlist { id, .. } if id == &pid
                        );
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                let pin_w = 20.0;
                                let gap = ui.spacing().item_spacing.x;
                                let avail = (ui.available_width() - pin_w - gap).max(40.0);
                                ui.allocate_ui_with_layout(
                                    vec2(avail, 28.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        if sidebar_nav_item(
                                            ui,
                                            ("nav_pl", &pid),
                                            &pname,
                                            None,
                                            active,
                                            tokens,
                                        ) {
                                            ctrl.navigate(AppRoute::Playlist {
                                                id: pid.clone(),
                                                is_library: true,
                                            });
                                        }
                                    },
                                );
                                let is_pinned = ctrl.pinned_playlist_ids.contains(&pid);
                                let (pr, presp) =
                                    ui.allocate_exact_size(vec2(20.0, 22.0), Sense::click());
                                if presp.hovered() || is_pinned {
                                    let col = if is_pinned {
                                        tokens.accent
                                    } else {
                                        tokens.ink_muted
                                    };
                                    draw_sf_icon(ui.painter(), pr.shrink(4.0), SfIcon::Pin, col);
                                }
                                if presp
                                    .on_hover_text(if is_pinned { "Unpin" } else { "Pin playlist" })
                                    .clicked()
                                {
                                    ctrl.toggle_pin_playlist(&pid);
                                }
                            },
                        );
                    }
                });
            });
        });
}

fn section_header(ui: &mut egui::Ui, label: &str, tokens: &ThemeTokens) {
    ui.label(
        RichText::new(label)
            .font(FontId::new(10.5, FontFamily::Name(FONT_SEMIBOLD.into())))
            .color(tokens.ink_muted),
    );
}

fn sidebar_nav_item(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
    icon: Option<SfIcon>,
    active: bool,
    tokens: &ThemeTokens,
) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let anim_id = ui.id().with(("sidebar_item", id_salt));
    let active_t = animate_bool(ui.ctx(), anim_id.with("act"), active, 0.18);
    let hover_t = animate_bool(ui.ctx(), anim_id.with("hov"), resp.hovered(), 0.14);

    if hover_t > 0.01 && active_t < 0.99 {
        ui.painter().rect_filled(
            rect,
            tokens.radius_control,
            scale_alpha(tokens.bg_card_hover, hover_t * (1.0 - active_t)),
        );
    }
    if active_t > 0.01 {
        ui.painter().rect_filled(
            rect,
            tokens.radius_control,
            scale_alpha(tokens.accent_soft, active_t),
        );
        // 3px rounded left accent indicator bar
        let ind_h = 14.0 * active_t;
        let ind_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 2.5, rect.center().y),
            vec2(3.0, ind_h),
        );
        ui.painter()
            .rect_filled(ind_rect, 1.5, scale_alpha(tokens.accent, active_t));
    }

    let idle_col = lerp_color(tokens.ink_secondary, tokens.ink_primary, hover_t);
    let text_color = lerp_color(idle_col, tokens.accent, active_t);

    let mut text_x = rect.min.x + 12.0;
    if let Some(ic) = icon {
        let icon_rect =
            Rect::from_center_size(Pos2::new(rect.min.x + 20.0, rect.center().y), vec2(14.0, 14.0));
        draw_sf_icon(ui.painter(), icon_rect, ic, text_color);
        text_x += 22.0;
    }

    let font_fam = if active { FONT_SEMIBOLD } else { FONT_REGULAR };
    let max_text_w = (rect.max.x - text_x - 8.0).max(20.0);
    let galley = layout_single_line_truncated(
        ui.painter(),
        label,
        FontId::new(13.0, FontFamily::Name(font_fam.into())),
        text_color,
        max_text_w,
    );
    let text_y = rect.center().y - galley.size().y * 0.5;
    ui.painter()
        .galley(Pos2::new(text_x, text_y), galley, text_color);

    resp.clicked()
}
