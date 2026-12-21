use crate::controller::AppController;
use crate::theme::icons::{draw_sf_icon, draw_sonora_logo, SfIcon};
use crate::theme::{animate_bool, lerp_color, scale_alpha, ThemeTokens, FONT_SEMIBOLD};
use crate::views::components::{styled_text_input, StyledInputOptions};
use egui::{vec2, Align, Color32, FontFamily, FontId, Layout, Sense, Stroke, ViewportCommand};
use sonora_core::models::AppRoute;

pub const TITLEBAR_HEIGHT: f32 = 42.0;

pub fn show_titlebar(
    parent_ui: &mut egui::Ui,
    ctrl: &mut AppController,
    tokens: &ThemeTokens,
    fonts: &mut crate::theme::FontManager,
) {
    let ctx = &parent_ui.ctx().clone();
    let frame = egui::Frame::NONE
        .fill(tokens.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, tokens.hairline))
        .inner_margin(egui::Margin::symmetric(12, 0));

    egui::Panel::top("sonora_titlebar")
        .exact_size(TITLEBAR_HEIGHT)
        .show_separator_line(false)
        .frame(frame)
        .show_inside(parent_ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let full_rect = ui.max_rect();

            // Drag-to-move window background (before interactive buttons)
            let drag_resp = ui.interact(full_rect, ui.id().with("titlebar_drag"), Sense::click_and_drag());
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag_resp.double_clicked() {
                let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
            }

            ui.horizontal_centered(|ui| {
                // Brand squircle + Title
                let (logo_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                draw_sonora_logo(ui.painter(), logo_rect, tokens.accent);
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Sonora")
                        .font(FontId::new(13.5, FontFamily::Name(FONT_SEMIBOLD.into())))
                        .color(tokens.ink_primary),
                );

                ui.add_space(12.0);

                // Back / Forward navigation
                let can_back = !ctrl.back_stack.is_empty();
                let can_fwd = !ctrl.forward_stack.is_empty();
                if icon_btn(ui, "nav_back", SfIcon::Back, "Back", can_back, tokens) {
                    ctrl.go_back();
                }
                if icon_btn(ui, "nav_fwd", SfIcon::Forward, "Forward", can_fwd, tokens) {
                    ctrl.go_forward();
                }

                ui.add_space(12.0);

                // Compact centered search field (28px height + Search icon + clear button + focus ring)
                let search_w = (ui.available_width() - 280.0).clamp(160.0, 320.0);
                let resp = styled_text_input(
                    ui,
                    "titlebar_search",
                    &mut ctrl.search_query,
                    "Search Apple Music…",
                    StyledInputOptions {
                        desired_width: search_w,
                        compact: true,
                        leading_search_icon: true,
                        show_clear_button: true,
                        password: false,
                    },
                    tokens,
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let q = ctrl.search_query.clone();
                    if !q.trim().is_empty() {
                        ctrl.navigate(AppRoute::Search(q.clone()));
                        ctrl.execute_search(q);
                    }
                }

                // Right side: status + subtle RAM readout + window controls
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Close button with smooth hover fill
                    let (close_rect, close_resp) =
                        ui.allocate_exact_size(vec2(34.0, 28.0), Sense::click());
                    let close_hov = animate_bool(
                        ui.ctx(),
                        ui.id().with("win_close_hov"),
                        close_resp.hovered(),
                        0.12,
                    );
                    if close_hov > 0.01 {
                        ui.painter().rect_filled(
                            close_rect,
                            6.0,
                            scale_alpha(tokens.danger, close_hov),
                        );
                    }
                    let close_color = lerp_color(tokens.ink_secondary, Color32::WHITE, close_hov);
                    draw_sf_icon(ui.painter(), close_rect.shrink(8.0), SfIcon::Close, close_color);
                    if close_resp.clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }

                    // Maximize / Restore
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    if win_ctrl_btn(ui, "win_max", SfIcon::Maximize, tokens) {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                    }

                    // Minimize
                    if win_ctrl_btn(ui, "win_min", SfIcon::Minimize, tokens) {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }

                    ui.add_space(8.0);

                    // Subtle live RAM pill (always live Win32 GetProcessMemoryInfo)
                    let ws_mb = ctrl.memory_snapshot.main_working_set_bytes as f64 / (1024.0 * 1024.0);
                    let ram_label = format!("{:.1} MB", ws_mb);
                    fonts.ensure_glyphs_for_text(ctx, &ram_label);
                    let ram_btn = ui.add(
                        egui::Button::new(
                            egui::RichText::new(ram_label)
                                .font(FontId::new(11.0, FontFamily::Monospace))
                                .color(tokens.ink_muted),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, tokens.hairline))
                        .corner_radius(6.0)
                        .min_size(vec2(0.0, 26.0)),
                    );
                    if ram_btn
                        .on_hover_text("Live Main Process Working Set (click for Diagnostics)")
                        .clicked()
                    {
                        ctrl.navigate(AppRoute::Settings);
                    }
                });
            });
        });
}

fn icon_btn(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: SfIcon,
    tooltip: &str,
    enabled: bool,
    tokens: &ThemeTokens,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let hov_t = if enabled {
        animate_bool(ui.ctx(), ui.id().with(id_salt), resp.hovered(), 0.12)
    } else {
        0.0
    };
    if hov_t > 0.01 {
        ui.painter()
            .rect_filled(rect, 6.0, scale_alpha(tokens.bg_card_hover, hov_t));
    }
    let color = if !enabled {
        Color32::from_rgba_unmultiplied(
            tokens.ink_muted.r(),
            tokens.ink_muted.g(),
            tokens.ink_muted.b(),
            90,
        )
    } else {
        lerp_color(tokens.ink_secondary, tokens.ink_primary, hov_t)
    };
    draw_sf_icon(ui.painter(), rect.shrink(6.0), icon, color);
    let resp = resp.on_hover_text(tooltip);
    enabled && resp.clicked()
}

fn win_ctrl_btn(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: SfIcon,
    tokens: &ThemeTokens,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 28.0), Sense::click());
    let hov_t = animate_bool(ui.ctx(), ui.id().with(id_salt), resp.hovered(), 0.12);
    if hov_t > 0.01 {
        ui.painter()
            .rect_filled(rect, 6.0, scale_alpha(tokens.bg_card_hover, hov_t));
    }
    let color = lerp_color(tokens.ink_secondary, tokens.ink_primary, hov_t);
    draw_sf_icon(ui.painter(), rect.shrink(8.0), icon, color);
    resp.clicked()
}
