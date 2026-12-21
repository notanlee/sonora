use crate::controller::AppController;
use crate::textures::{TextureCache, MAX_ACTIVE_TEXTURES};
use crate::theme::{animate_bool, ThemeTokens, FONT_BOLD, FONT_SEMIBOLD};
use crate::views::components::{segmented_pill, styled_text_input, StyledInputOptions};
use egui::{vec2, Align, Color32, FontFamily, FontId, Frame, Layout, Margin, RichText, Stroke, Ui};
use sonora_core::playback::ipc::DrmCommand;
use sonora_platform::sample_memory_snapshot;

const ACCENT_PRESETS: [&str; 6] = [
    "#FA243C", "#6366F1", "#10B981", "#F59E0B", "#0EA5E9", "#EC4899",
];

const SETTINGS_LABEL_WIDTH: f32 = 140.0;

#[derive(Default)]
pub struct SettingsFormState {
    pub discord_id: String,
    pub lastfm_key: String,
    pub lastfm_secret: String,
}

fn settings_row(
    ui: &mut Ui,
    label: &str,
    tokens: &ThemeTokens,
    add_control: impl FnOnce(&mut Ui),
) {
    let row_w = ui.available_width().max(260.0);
    ui.allocate_ui_with_layout(
        vec2(row_w, 30.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.allocate_ui_with_layout(
                vec2(SETTINGS_LABEL_WIDTH, 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(label)
                            .size(12.5)
                            .color(tokens.ink_secondary),
                    );
                },
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                add_control(ui);
            });
        },
    );
}

pub fn show_settings(
    ui: &mut Ui,
    ctrl: &mut AppController,
    textures: &TextureCache,
    tokens: &ThemeTokens,
    form: &mut SettingsFormState,
) {
    ui.label(
        RichText::new("Settings")
            .font(FontId::new(28.0, FontFamily::Name(FONT_BOLD.into())))
            .color(tokens.ink_primary),
    );
    ui.add_space(16.0);

    // 1. Account, JWT & Widevine DRM
    settings_card(ui, "Account, JWT & Widevine DRM", tokens, |ui| {
        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                ui.label(RichText::new("Apple Music Subscription").size(11.5).color(tokens.ink_muted));
                ui.label(
                    RichText::new(if ctrl.auth_status.is_signed_in {
                        format!("Signed In ({})", ctrl.auth_status.storefront.to_uppercase())
                    } else {
                        "Not Signed In".into()
                    })
                    .font(FontId::new(13.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                    .color(tokens.ink_primary),
                );
            });
            cols[1].vertical(|ui| {
                ui.label(RichText::new("Public Developer JWT").size(11.5).color(tokens.ink_muted));
                ui.label(
                    RichText::new(if ctrl.auth_status.has_developer_token {
                        format!(
                            "Active ({})",
                            ctrl.auth_status.developer_token_iss.as_deref().unwrap_or("ES256")
                        )
                    } else {
                        "Not loaded".into()
                    })
                    .font(FontId::new(13.5, FontFamily::Monospace))
                    .color(tokens.ink_primary),
                );
            });
        });

        ui.add_space(8.0);
        if let Some((ok, ref detail)) = ctrl.widevine_status {
            ui.label(
                RichText::new(format!(
                    "Widevine CDM: {} — {}",
                    if ok { "Ready" } else { "Unavailable" },
                    detail
                ))
                .size(12.0)
                .color(if ok { tokens.success } else { tokens.warning }),
            );
            ui.add_space(6.0);
        }

        ui.horizontal_wrapped(|ui| {
            let sign_btn = egui::Button::new(
                RichText::new(if ctrl.auth_status.is_signed_in {
                    "Switch Account / Update Token"
                } else {
                    "Sign In with Apple ID"
                })
                .color(Color32::WHITE),
            )
            .fill(tokens.accent)
            .corner_radius(999.0);
            if ui.add_enabled(!ctrl.login_in_flight, sign_btn).clicked() {
                ctrl.start_apple_sign_in();
            }
            if ui.button("Re-extract Developer JWT").clicked() {
                ctrl.refresh_developer_jwt();
            }
            if ctrl.auth_status.is_signed_in
                && ui
                    .button(RichText::new("Sign Out").color(tokens.danger))
                    .clicked()
            {
                ctrl.sign_out();
            }
        });
    });

    ui.add_space(16.0);

    // 2. Theme, Vibrancy, Accent & Layout
    let mut next = ctrl.settings.clone();
    let mut changed = false;

    settings_card(ui, "Appearance & Windows 11 Material", tokens, |ui| {
        settings_row(ui, "Theme Mode:", tokens, |ui| {
            for (val, label) in [("dark", "Dark"), ("light", "Light"), ("system", "System")] {
                if segmented_pill(ui, ("theme", val), next.theme == val, label, tokens).clicked() {
                    next.theme = val.into();
                    changed = true;
                }
            }
        });

        ui.add_space(6.0);
        settings_row(ui, "Material:", tokens, |ui| {
            for (val, label) in [("mica", "Mica"), ("acrylic", "Acrylic"), ("none", "Solid")] {
                if segmented_pill(ui, ("vibrancy", val), next.vibrancy == val, label, tokens)
                    .clicked()
                {
                    next.vibrancy = val.into();
                    changed = true;
                }
            }
        });

        ui.add_space(6.0);
        settings_row(ui, "Accent:", tokens, |ui| {
            for hex in ACCENT_PRESETS {
                let rgb = crate::theme::parse_hex_color(hex);
                let c = Color32::from_rgb(rgb.r, rgb.g, rgb.b);
                let active = next.accent_color.eq_ignore_ascii_case(hex);
                let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
                let ring_t = animate_bool(ui.ctx(), ui.id().with(("swatch", hex)), active, 0.15);
                let hov_t = animate_bool(
                    ui.ctx(),
                    ui.id().with(("swatch_hov", hex)),
                    resp.hovered(),
                    0.12,
                );
                ui.painter()
                    .circle_filled(r.center(), 9.0 + hov_t * 0.8, c);
                if ring_t > 0.02 {
                    ui.painter().circle_stroke(
                        r.center(),
                        11.0,
                        Stroke::new(
                            2.0 * ring_t,
                            crate::theme::scale_alpha(tokens.ink_primary, ring_t),
                        ),
                    );
                }
                if resp.clicked() {
                    next.accent_color = hex.into();
                    changed = true;
                }
            }
        });

        ui.add_space(8.0);
        if ui
            .checkbox(
                &mut next.animated_artwork,
                "Animated Album & Artist Artwork (Motion Video)",
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(
                &mut next.ambient_background,
                "Adaptive Ambient Header Tinting",
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(
                &mut next.high_contrast,
                "High Contrast Mode (Bolder hairlines & WCAG AAA)",
            )
            .changed()
        {
            changed = true;
        }

        ui.add_space(6.0);
        settings_row(ui, "Player Bar:", tokens, |ui| {
            if segmented_pill(
                ui,
                "pbar_floating",
                next.player_bar_layout == "floating",
                "Floating Pill",
                tokens,
            )
            .clicked()
            {
                next.player_bar_layout = "floating".into();
                changed = true;
            }
            if segmented_pill(
                ui,
                "pbar_docked",
                next.player_bar_layout == "docked",
                "Docked Bar",
                tokens,
            )
            .clicked()
            {
                next.player_bar_layout = "docked".into();
                changed = true;
            }
        });
    });

    ui.add_space(16.0);

    // 3. Text Size, Density, Track Display, Zoom & Saturation
    settings_card(ui, "Typography, Density & Zoom", tokens, |ui| {
        settings_row(ui, "Base Text Size:", tokens, |ui| {
            if ui
                .add(egui::Slider::new(&mut next.text_size_px, 12..=24).suffix(" px"))
                .changed()
            {
                changed = true;
            }
        });
        ui.add_space(4.0);
        settings_row(ui, "Zoom Level:", tokens, |ui| {
            if ui
                .add(egui::Slider::new(&mut next.zoom_level, 75..=150).suffix("%"))
                .changed()
            {
                changed = true;
            }
            if ui.small_button("Reset 100%").clicked() {
                next.zoom_level = 100;
                changed = true;
            }
        });
        ui.add_space(4.0);
        settings_row(ui, "Saturation:", tokens, |ui| {
            if ui
                .add(egui::Slider::new(&mut next.saturation, 0..=100).suffix("%"))
                .changed()
            {
                changed = true;
            }
        });
        ui.add_space(4.0);
        settings_row(ui, "UI Density:", tokens, |ui| {
            for (val, label) in [
                ("compact", "Compact"),
                ("default", "Default"),
                ("spacious", "Spacious"),
            ] {
                if segmented_pill(ui, ("density", val), next.ui_density == val, label, tokens)
                    .clicked()
                {
                    next.ui_density = val.into();
                    changed = true;
                }
            }
        });
        ui.add_space(4.0);
        settings_row(ui, "Track Rows:", tokens, |ui| {
            if segmented_pill(
                ui,
                "rows_default",
                next.track_display == "default",
                "Default (56px)",
                tokens,
            )
            .clicked()
            {
                next.track_display = "default".into();
                changed = true;
            }
            if segmented_pill(
                ui,
                "rows_compact",
                next.track_display == "compact",
                "Compact (42px)",
                tokens,
            )
            .clicked()
            {
                next.track_display = "compact".into();
                changed = true;
            }
        });
    });

    ui.add_space(16.0);

    // 4. Audio & Playback
    settings_card(ui, "Audio, Output Device & Equalizer", tokens, |ui| {
        settings_row(ui, "Crossfade:", tokens, |ui| {
            if ui
                .add(egui::Slider::new(&mut next.crossfade_secs, 0.0..=12.0).suffix(" s"))
                .changed()
            {
                changed = true;
            }
        });
        ui.add_space(4.0);
        if ui
            .checkbox(&mut next.sound_check, "Sound Check (0.88 loudness ceiling)")
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(&mut next.autoplay_default, "Autoplay (Infinity Mode)")
            .changed()
        {
            changed = true;
        }
        ui.add_space(6.0);
        settings_row(ui, "Streaming Quality:", tokens, |ui| {
            if segmented_pill(
                ui,
                "qual_high",
                next.streaming_quality == "high",
                "High (256kbps AAC / Lossless)",
                tokens,
            )
            .clicked()
            {
                next.streaming_quality = "high".into();
                changed = true;
            }
            if segmented_pill(
                ui,
                "qual_std",
                next.streaming_quality == "standard",
                "Standard",
                tokens,
            )
            .clicked()
            {
                next.streaming_quality = "standard".into();
                changed = true;
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Open 10-Band Equalizer & Output Device").clicked() {
                ctrl.is_eq_open = true;
                ctrl.dispatch_drm_commands(vec![DrmCommand::ListOutputDevices]);
            }
        });
    });

    ui.add_space(16.0);

    // 5. Integrations (Tray, Discord RPC, Last.fm)
    settings_card(ui, "Integrations (Tray, Discord RPC, Last.fm)", tokens, |ui| {
        if ui
            .checkbox(&mut next.minimize_to_tray, "Minimize to System Tray on close")
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(&mut next.discord_rpc_enabled, "Enable Discord Rich Presence")
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(&mut next.lastfm_enabled, "Enable Last.fm Scrobbling")
            .changed()
        {
            changed = true;
        }

        ui.add_space(8.0);
        if let Some(ref st) = ctrl.integration_status {
            ui.label(
                RichText::new(format!(
                    "Discord Client ID: {} • Last.fm Keys: {} • Last.fm Connected: {}",
                    if st.has_discord_client_id { "Configured" } else { "Not set" },
                    if st.has_lastfm_keys { "Configured" } else { "Not set" },
                    if st.is_lastfm_connected { "Yes" } else { "No" }
                ))
                .size(11.5)
                .color(tokens.ink_muted),
            );
        }

        ui.add_space(10.0);
        // Stacked label-above-input blocks with responsive wrapping so nothing clips at 880px
        let avail_w = ui.available_width().max(240.0);
        let field_w = if avail_w >= 620.0 {
            ((avail_w - 24.0) / 3.0).clamp(155.0, 220.0)
        } else {
            ((avail_w - 12.0) / 2.0).clamp(150.0, 240.0)
        };

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);

            ui.vertical(|ui| {
                ui.set_width(field_w);
                ui.label(
                    RichText::new("Discord Client ID")
                        .font(FontId::new(11.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(tokens.ink_secondary),
                );
                ui.add_space(4.0);
                styled_text_input(
                    ui,
                    "settings_discord_id",
                    &mut form.discord_id,
                    "Application ID…",
                    StyledInputOptions {
                        desired_width: field_w,
                        ..Default::default()
                    },
                    tokens,
                );
            });

            ui.vertical(|ui| {
                ui.set_width(field_w);
                ui.label(
                    RichText::new("Last.fm API Key")
                        .font(FontId::new(11.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(tokens.ink_secondary),
                );
                ui.add_space(4.0);
                styled_text_input(
                    ui,
                    "settings_lastfm_key",
                    &mut form.lastfm_key,
                    "API Key…",
                    StyledInputOptions {
                        desired_width: field_w,
                        ..Default::default()
                    },
                    tokens,
                );
            });

            ui.vertical(|ui| {
                ui.set_width(field_w);
                ui.label(
                    RichText::new("Last.fm Secret")
                        .font(FontId::new(11.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(tokens.ink_secondary),
                );
                ui.add_space(4.0);
                styled_text_input(
                    ui,
                    "settings_lastfm_secret",
                    &mut form.lastfm_secret,
                    "Shared Secret…",
                    StyledInputOptions {
                        desired_width: field_w,
                        password: true,
                        ..Default::default()
                    },
                    tokens,
                );
            });
        });

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            let save_btn = egui::Button::new(
                RichText::new("Save Keys")
                    .font(FontId::new(12.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                    .color(Color32::WHITE),
            )
            .fill(tokens.accent)
            .corner_radius(8.0)
            .min_size(vec2(96.0, 32.0));
            if ui.add(save_btn).clicked() {
                ctrl.save_integration_credentials(
                    &form.discord_id,
                    &form.lastfm_key,
                    &form.lastfm_secret,
                );
                form.discord_id.clear();
                form.lastfm_key.clear();
                form.lastfm_secret.clear();
            }
            if ui
                .add(egui::Button::new("Connect Last.fm in Browser").min_size(vec2(0.0, 32.0)))
                .clicked()
            {
                ctrl.start_lastfm_auth();
            }
            if ctrl.lastfm_pending_token.is_some()
                && ui
                    .add(
                        egui::Button::new("Complete Last.fm Connection")
                            .min_size(vec2(0.0, 32.0)),
                    )
                    .clicked()
            {
                ctrl.complete_lastfm_auth();
            }
        });
    });

    if changed {
        ctrl.update_settings(next);
    }

    ui.add_space(16.0);

    // 6. Live Memory Footprint & Cache Diagnostics (ALWAYS live Win32 GetProcessMemoryInfo)
    let ram_resp = settings_card(ui, "Memory & Performance Diagnostics", tokens, |ui| {
        let snap = ctrl.memory_snapshot;
        let ws_mb = snap.main_working_set_bytes as f64 / (1024.0 * 1024.0);
        let priv_mb = snap.main_private_bytes as f64 / (1024.0 * 1024.0);
        let wv_ws_mb = snap.webview_total_working_set_bytes as f64 / (1024.0 * 1024.0);
        let wv_priv_mb = snap.webview_total_private_bytes as f64 / (1024.0 * 1024.0);

        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                ui.label(RichText::new("Main Native UI (sonora.exe)").size(11.5).color(tokens.ink_muted));
                ui.label(
                    RichText::new(format!("Working Set: {:.2} MB  |  Private: {:.2} MB", ws_mb, priv_mb))
                        .font(FontId::new(13.5, FontFamily::Monospace))
                        .color(if snap.main_working_set_bytes < 83_886_080 && snap.main_private_bytes < 83_886_080 {
                            tokens.success
                        } else {
                            tokens.danger
                        }),
                );
            });
            cols[1].vertical(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Headless DRM Worker ({} processes)",
                        snap.webview_process_count
                    ))
                    .size(11.5)
                    .color(tokens.ink_muted),
                );
                ui.label(
                    RichText::new(format!("Working Set: {:.2} MB  |  Private: {:.2} MB", wv_ws_mb, wv_priv_mb))
                        .font(FontId::new(13.5, FontFamily::Monospace))
                        .color(tokens.ink_primary),
                );
            });
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "GPU Texture Cache: {} / {} active ({:.2} MB / 10.00 MB max)",
                textures.active_count(),
                MAX_ACTIVE_TEXTURES,
                textures.total_bytes() as f64 / (1024.0 * 1024.0)
            ))
            .font(FontId::new(11.5, FontFamily::Monospace))
            .color(tokens.ink_secondary),
        );

        if let Some(ref st) = ctrl.artwork_stats {
            ui.label(
                RichText::new(format!(
                    "Disk Artwork Cache: {} files ({:.1} MB) — {}",
                    st.file_count,
                    st.total_bytes as f64 / (1024.0 * 1024.0),
                    st.dir_path
                ))
                .size(11.5)
                .color(tokens.ink_muted),
            );
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Refresh RAM Sample").clicked() {
                ctrl.memory_snapshot = sample_memory_snapshot();
            }
            if ui.button("Clear Disk Artwork Cache").clicked() {
                ctrl.clear_artwork_disk_cache();
            }
            if ui
                .button(if ctrl.checking_update {
                    "Checking…"
                } else {
                    "Check for Updates"
                })
                .clicked()
            {
                ctrl.check_for_updates();
            }
        });

        if let Some(ref upd) = ctrl.update_result {
            ui.add_space(6.0);
            ui.label(
                RichText::new(if upd.update_available {
                    format!("Update available: v{} (current v{})", upd.latest_version, upd.current_version)
                } else {
                    format!("Sonora is up to date (v{})", upd.current_version)
                })
                .size(12.0)
                .color(tokens.ink_secondary),
            );
        }
    });
    if ctrl.scroll_to_ram_diagnostics {
        ram_resp.response.scroll_to_me(Some(egui::Align::Center));
        ctrl.scroll_to_ram_diagnostics = false;
    }
}

fn settings_card(
    ui: &mut Ui,
    title: &str,
    tokens: &ThemeTokens,
    add_contents: impl FnOnce(&mut Ui),
) -> egui::InnerResponse<()> {
    Frame::NONE
        .fill(tokens.bg_secondary)
        .stroke(Stroke::new(1.0_f32, tokens.hairline))
        .corner_radius(tokens.radius_card)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .font(FontId::new(16.0, FontFamily::Name(FONT_BOLD.into())))
                    .color(tokens.ink_primary),
            );
            ui.add_space(10.0);
            add_contents(ui);
        })
}
