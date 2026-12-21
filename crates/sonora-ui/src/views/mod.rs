pub mod album;
pub mod artist;
pub mod browse;
pub mod cinema;
pub mod components;
pub mod home;
pub mod library;
pub mod lyrics_panel;
pub mod mini_player;
pub mod player_bar;
pub mod playlist;
pub mod queue_drawer;
pub mod radio;
pub mod search;
pub mod settings;
pub mod sidebar;
pub mod titlebar;

use crate::controller::AppController;
use crate::textures::{TextureCache, VideoTextureSlot};
use crate::theme::tokens::{apply_theme_to_ctx, build_tokens};
use crate::theme::FontManager;
use crate::views::lyrics_panel::LyricsPanelUiState;
use crate::views::mini_player::MiniDrawerTab;
use crate::views::settings::SettingsFormState;
use egui::{Color32, Context, Frame, Margin, ScrollArea};
use sonora_core::models::AppRoute;
use sonora_platform::{
    apply_window_vibrancy, sample_memory_snapshot, HotkeyController, MemorySnapshot,
    SmtcController, TrayAction, TrayController,
};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ProbeMemoryConfig {
    pub active_frames_target: u32,
}

pub struct SonoraApp {
    pub ctrl: AppController,
    pub textures: TextureCache,
    pub fonts: FontManager,
    pub mini_textures: TextureCache,
    pub mini_fonts: FontManager,
    mini_fonts_installed: bool,
    pub artist_video: VideoTextureSlot,
    pub cinema_video: VideoTextureSlot,
    pub tray: Option<TrayController>,
    pub hotkeys: Option<HotkeyController>,
    pub hwnd: Option<isize>,
    pub vibrancy_active: bool,

    lyrics_ui: LyricsPanelUiState,
    cinema_lyrics_ui: LyricsPanelUiState,
    cinema_show_lyrics: bool,
    queue_show_history: bool,
    mini_drawer_tab: MiniDrawerTab,
    mini_lyrics_ui: LyricsPanelUiState,
    settings_form: SettingsFormState,
    last_route: AppRoute,
    route_transition_started_at: Option<Instant>,

    probe_mode: Option<ProbeMemoryConfig>,
    probe_frames_rendered: u32,
    probe_started_at: Instant,
    pub probe_result: Option<MemorySnapshot>,
}

impl SonoraApp {
    pub fn new(
        ctx: &Context,
        hwnd: Option<isize>,
        mut ctrl: AppController,
        tray: Option<TrayController>,
        hotkeys: Option<HotkeyController>,
        showcase_scene: Option<String>,
        probe_mode: Option<ProbeMemoryConfig>,
    ) -> Self {
        let fonts = FontManager::new();
        fonts.install(ctx);
        ctrl.attach_ctx(ctx.clone());

        if let Some(h) = hwnd {
            if let Ok((smtc_ctrl, rx)) = SmtcController::init(Some(h)) {
                ctrl.attach_smtc(smtc_ctrl, rx);
            }
        }

        let vibrancy_active = if let Some(h) = hwnd {
            apply_window_vibrancy(h, &ctrl.settings.vibrancy, ctrl.is_dark_mode()).is_ok()
                && ctrl.settings.vibrancy != "none"
        } else {
            false
        };

        if let Some(scene) = showcase_scene {
            ctrl.apply_showcase_scene(&scene);
        } else {
            ctrl.initialize_async_subsystems();
        }

        let mut textures = TextureCache::new(
            ctrl.http.clone(),
            ctrl.tokio.clone(),
            ctrl.settings.artwork_cache_limit_mb,
        );

        if probe_mode.is_some() {
            seed_probe_textures(ctx, &mut textures);
        }

        let mini_fonts = fonts.clone_base();
        let mini_textures = TextureCache::with_limits(
            ctrl.http.clone(),
            ctrl.tokio.clone(),
            ctrl.settings.artwork_cache_limit_mb,
            2 * 1024 * 1024,
            4,
        );

        let last_route = ctrl.route.clone();

        Self {
            ctrl,
            textures,
            fonts,
            mini_textures,
            mini_fonts,
            mini_fonts_installed: false,
            artist_video: VideoTextureSlot::new("artist"),
            cinema_video: VideoTextureSlot::new("cinema"),
            tray,
            hotkeys,
            hwnd,
            vibrancy_active,
            lyrics_ui: LyricsPanelUiState::default(),
            cinema_lyrics_ui: LyricsPanelUiState::default(),
            cinema_show_lyrics: true,
            queue_show_history: false,
            mini_drawer_tab: MiniDrawerTab::None,
            mini_lyrics_ui: LyricsPanelUiState::default(),
            settings_form: SettingsFormState::default(),
            last_route,
            route_transition_started_at: None,
            probe_mode,
            probe_frames_rendered: 0,
            probe_started_at: Instant::now(),
            probe_result: None,
        }
    }

    pub fn is_mini_player_open(&self) -> bool {
        self.ctrl.is_mini_player_open
    }

    pub fn clear_color_bgra(&self) -> u32 {
        if self.ctrl.is_dark_mode() {
            0xFF1C_1C1E
        } else {
            0xFFFF_FFFF
        }
    }

    pub fn update(&mut self, parent_ui: &mut egui::Ui) {
        let ctx = &parent_ui.ctx().clone();
        self.pump_main_thread_platform_events(ctx);
        self.handle_keyboard_shortcuts(ctx);

        self.ctrl.tick(ctx);
        self.textures.poll_uploads(ctx);

        if self.ctrl.vibrancy_needs_reapply {
            self.ctrl.vibrancy_needs_reapply = false;
            if let Some(h) = self.hwnd {
                self.vibrancy_active = apply_window_vibrancy(
                    h,
                    &self.ctrl.settings.vibrancy,
                    self.ctrl.is_dark_mode(),
                )
                .is_ok()
                    && self.ctrl.settings.vibrancy != "none";
            }
        }

        if self.last_route != self.ctrl.route {
            if !matches!(self.ctrl.route, AppRoute::Artist { .. }) {
                self.artist_video.release();
            }
            if !matches!(
                self.ctrl.route,
                AppRoute::Artist { .. } | AppRoute::Album { .. } | AppRoute::Playlist { .. }
            ) {
                self.ctrl.reset_palette_to_default();
            }
            self.last_route = self.ctrl.route.clone();
            self.route_transition_started_at = Some(Instant::now());
        }

        let tokens = build_tokens(
            &self.ctrl.settings,
            self.ctrl.is_dark_mode(),
            self.vibrancy_active,
        );
        apply_theme_to_ctx(ctx, &tokens, self.ctrl.settings.zoom_level);

        // Paint opaque root backdrop + zero top-level panel spacing so no black gutters can appear
        parent_ui
            .painter()
            .rect_filled(parent_ui.max_rect(), 0.0, tokens.bg_primary);
        parent_ui.spacing_mut().item_spacing = egui::Vec2::ZERO;

        if self.ctrl.is_cinema_open {
            cinema::show_cinema_mode(
                parent_ui,
                &mut self.ctrl,
                &mut self.textures,
                &mut self.cinema_video,
                &tokens,
                &mut self.fonts,
                &mut self.cinema_lyrics_ui,
                &mut self.cinema_show_lyrics,
            );
        } else {
            self.cinema_video.release();

            titlebar::show_titlebar(parent_ui, &mut self.ctrl, &tokens, &mut self.fonts);
            sidebar::show_sidebar(parent_ui, &mut self.ctrl, &tokens, &mut self.fonts);
            player_bar::show_player_bar(
                parent_ui,
                &mut self.ctrl,
                &mut self.textures,
                &tokens,
                &mut self.fonts,
            );
            queue_drawer::show_queue_drawer(
                parent_ui,
                &mut self.ctrl,
                &mut self.textures,
                &tokens,
                &mut self.fonts,
                &mut self.queue_show_history,
            );
            lyrics_panel::show_lyrics_drawer(
                parent_ui,
                &mut self.ctrl,
                &tokens,
                &mut self.fonts,
                &mut self.lyrics_ui,
            );

            egui::CentralPanel::default()
                .frame(
                    Frame::NONE
                        .fill(tokens.bg_primary)
                        .inner_margin(Margin::symmetric(tokens.page_pad_x as i8, 18)),
                )
                .show_inside(parent_ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    let route_t = if let Some(started) = self.route_transition_started_at {
                        let elapsed = started.elapsed().as_secs_f32();
                        if elapsed < 0.18 {
                            ctx.request_repaint_after(Duration::from_millis(16));
                            crate::theme::ease_out_apple(elapsed / 0.18)
                        } else {
                            self.route_transition_started_at = None;
                            1.0
                        }
                    } else {
                        1.0
                    };
                    let settle_y = (1.0 - route_t) * 6.0;
                    let panel_rect = ui.max_rect();

                    ScrollArea::vertical()
                        .id_salt(("main_page_scroll", format!("{:?}", self.ctrl.route)))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if settle_y > 0.05 {
                                ui.add_space(settle_y);
                            }
                            match self.ctrl.route.clone() {
                                AppRoute::Home => home::show_home(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::Browse => browse::show_browse(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::Radio => radio::show_radio(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::Search(_) => search::show_search(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::LibraryRecent
                                | AppRoute::LibraryArtists
                                | AppRoute::LibraryAlbums
                                | AppRoute::LibrarySongs
                                | AppRoute::LibraryGenres
                                | AppRoute::LibraryVideos
                                | AppRoute::LibraryPlaylists => library::show_library(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::Artist { .. } => artist::show_artist(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &mut self.artist_video,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::Album { .. } => album::show_album(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::Playlist { .. } => playlist::show_playlist(
                                    ui,
                                    ctx,
                                    &mut self.ctrl,
                                    &mut self.textures,
                                    &tokens,
                                    &mut self.fonts,
                                ),
                                AppRoute::Settings => settings::show_settings(
                                    ui,
                                    &mut self.ctrl,
                                    &self.textures,
                                    &tokens,
                                    &mut self.settings_form,
                                ),
                            }
                            ui.add_space(24.0);
                        });
                    if route_t < 0.99 {
                        let fade_alpha = ((1.0 - route_t) * 0.45 * 255.0).round() as u8;
                        ui.painter().rect_filled(
                            panel_rect,
                            0.0,
                            Color32::from_rgba_unmultiplied(
                                tokens.bg_primary.r(),
                                tokens.bg_primary.g(),
                                tokens.bg_primary.b(),
                                fade_alpha,
                            ),
                        );
                    }
                });
        }

        components::show_context_menu(ctx, &mut self.ctrl, &tokens);
        components::show_playlist_modal(ctx, &mut self.ctrl, &mut self.textures, &tokens);
        components::show_equalizer_modal(ctx, &mut self.ctrl, &tokens);
        components::show_toasts(ctx, &self.ctrl, &tokens);

        if let Some(ref probe) = self.probe_mode {
            self.probe_frames_rendered = self.probe_frames_rendered.saturating_add(1);
            ctx.request_repaint();
            let ready_or_timeout = self.ctrl.widevine_status.is_some()
                || self.probe_started_at.elapsed() >= Duration::from_millis(2500);
            if self.probe_frames_rendered >= probe.active_frames_target && ready_or_timeout {
                self.probe_result = Some(sample_memory_snapshot());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn render_mini_player(&mut self, parent_ui: &mut egui::Ui) {
        if !self.ctrl.is_mini_player_open {
            if self.mini_textures.active_count() > 0 || self.mini_fonts_installed {
                self.mini_textures.clear();
                self.mini_fonts_installed = false;
            }
            return;
        }
        let vp_ctx = parent_ui.ctx().clone();
        if !self.mini_fonts_installed {
            self.mini_fonts.install(&vp_ctx);
            self.mini_fonts_installed = true;
        }
        self.mini_textures.poll_uploads(&vp_ctx);
        let tokens = build_tokens(&self.ctrl.settings, self.ctrl.is_dark_mode(), false);
        apply_theme_to_ctx(&vp_ctx, &tokens, 100);
        parent_ui
            .painter()
            .rect_filled(parent_ui.max_rect(), 0.0, tokens.bg_primary);
        mini_player::show_mini_player_contents(
            parent_ui,
            &mut self.ctrl,
            &mut self.mini_textures,
            &tokens,
            &mut self.mini_fonts,
            &mut self.mini_drawer_tab,
            &mut self.mini_lyrics_ui,
        );
    }

    pub fn notify_mini_player_closed(&mut self) {
        self.ctrl.is_mini_player_open = false;
        self.mini_textures.clear();
        self.mini_fonts_installed = false;
    }

    pub fn on_exit(&mut self) {
        self.artist_video.release();
        self.cinema_video.release();
        self.ctrl.smtc.shutdown();
        self.ctrl.discord.clear();
        if let Some(drm) = self.ctrl.drm.take() {
            let _ = drm.send(sonora_core::playback::ipc::DrmCommand::Shutdown);
        }
    }

    fn pump_main_thread_platform_events(&mut self, ctx: &Context) {
        if let Some(ref tray) = self.tray {
            for act in tray.pump_events() {
                match act {
                    TrayAction::PlayPause => self.ctrl.toggle_play_pause(),
                    TrayAction::Next => self.ctrl.next_track(),
                    TrayAction::Previous => self.ctrl.previous_track(),
                    TrayAction::ToggleMiniPlayer => {
                        self.ctrl.is_mini_player_open = !self.ctrl.is_mini_player_open;
                    }
                    TrayAction::ToggleShowHide | TrayAction::ShowWindow => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    TrayAction::Quit => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
            if let Some(ref t) = self.ctrl.playback.current_track {
                tray.set_now_playing(&format!("{} — {}", t.title, t.artist));
            }
        }

        if let Some(ref hotkeys) = self.hotkeys {
            for action in hotkeys.pump_events() {
                match action.as_str() {
                    "play_pause" => self.ctrl.toggle_play_pause(),
                    "next" => self.ctrl.next_track(),
                    "previous" => self.ctrl.previous_track(),
                    "volume_up" => self.ctrl.set_volume(self.ctrl.playback.volume + 0.08),
                    "volume_down" => self.ctrl.set_volume(self.ctrl.playback.volume - 0.08),
                    "favorite" => {
                        if let Some(t) = self.ctrl.playback.current_track.clone() {
                            self.ctrl.toggle_favorite(&t);
                        }
                    }
                    "mini_player" => {
                        self.ctrl.is_mini_player_open = !self.ctrl.is_mini_player_open;
                    }
                    _ => {}
                }
            }
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }

        let scene_shortcut = ctx.input(|i| {
            if i.modifiers.ctrl && i.modifiers.alt {
                if i.key_pressed(egui::Key::Num1) {
                    return Some("home-dark");
                }
                if i.key_pressed(egui::Key::Num2) {
                    return Some("artist-light");
                }
                if i.key_pressed(egui::Key::Num3) {
                    return Some("artist-dark");
                }
                if i.key_pressed(egui::Key::Num4) {
                    return Some("cinema-dark");
                }
                if i.key_pressed(egui::Key::Num5) {
                    return Some("lyrics-after-previous");
                }
                if i.key_pressed(egui::Key::Num6) {
                    return Some("settings-ram");
                }
                if i.key_pressed(egui::Key::Num7) {
                    return Some("library-albums");
                }
            }
            None
        });
        if let Some(sc) = scene_shortcut {
            self.ctrl.apply_showcase_scene(sc);
        }

        let zoom_delta = ctx.input(|i| {
            if i.modifiers.ctrl && !i.modifiers.alt {
                if i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals) {
                    return Some(10i32);
                }
                if i.key_pressed(egui::Key::Minus) {
                    return Some(-10i32);
                }
                if i.key_pressed(egui::Key::Num0) {
                    return Some(0i32);
                }
            }
            None
        });
        if let Some(d) = zoom_delta {
            let mut next = self.ctrl.settings.clone();
            next.zoom_level = if d == 0 {
                100
            } else {
                ((next.zoom_level as i32 + d).clamp(75, 150)) as u32
            };
            self.ctrl.update_settings(next);
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.ctrl.toggle_play_pause();
        }
    }
}

fn seed_probe_textures(ctx: &Context, textures: &mut TextureCache) {
    let colors = [
        [250u8, 36, 60, 255],
        [99, 102, 241, 255],
        [16, 185, 129, 255],
        [245, 158, 11, 255],
        [14, 165, 233, 255],
        [236, 72, 153, 255],
    ];
    let mut rgba = vec![0u8; 512 * 512 * 4];
    for (idx, c) in colors.iter().enumerate() {
        for px in rgba.as_chunks_mut::<4>().0 {
            px.copy_from_slice(c);
        }
        let hue = crate::textures::ExtractedHue {
            primary: sonora_core::theme::adaptive::Rgb::new(c[0], c[1], c[2]),
            secondary: sonora_core::theme::adaptive::Rgb::new(40, 40, 48),
            lower_third: sonora_core::theme::adaptive::Rgb::new(c[0], c[1], c[2]),
            temperature: 0.3,
        };
        textures.insert_rgba_texture(ctx, format!("probe-art-{idx}"), 512, 512, &rgba, hue);
    }
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../../../../src-tauri/icons/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    })
}

pub fn unused_color_check() -> Color32 {
    Color32::TRANSPARENT
}
