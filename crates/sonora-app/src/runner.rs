use anyhow::Result;
use egui::{Context, ViewportCommand, ViewportId};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use sonora_platform::{sample_memory_snapshot, MemorySnapshot};
use sonora_ui::{load_window_icon, SonoraApp};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle};
use winit::window::{Fullscreen, Icon, Window, WindowAttributes, WindowId, WindowLevel};

#[derive(Debug, Clone)]
pub enum UserEvent {
    RequestRepaint {
        viewport_id: ViewportId,
        when: Instant,
    },
}

struct WindowHost {
    window: Rc<Window>,
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>,
    egui_ctx: Context,
    egui_winit: egui_winit::State,
    renderer: EguiSoftwareRender,
    is_fullscreen: bool,
    pending_events: Vec<egui::Event>,
    next_repaint_at: Option<Instant>,
}

impl WindowHost {
    fn new(
        el: &ActiveEventLoop,
        softbuffer_ctx: &softbuffer::Context<OwnedDisplayHandle>,
        egui_ctx: Context,
        viewport_id: ViewportId,
        attrs: WindowAttributes,
    ) -> Result<Self> {
        let window = Rc::new(el.create_window(attrs)?);
        let surface = softbuffer::Surface::new(softbuffer_ctx, window.clone())
            .map_err(|e| anyhow::anyhow!("softbuffer Surface::new failed: {e}"))?;
        let egui_winit = egui_winit::State::new(
            egui_ctx.clone(),
            viewport_id,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let renderer = EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false);
        Ok(Self {
            window,
            surface,
            egui_ctx,
            egui_winit,
            renderer,
            is_fullscreen: false,
            pending_events: Vec::new(),
            next_repaint_at: None,
        })
    }

    fn hwnd(&self) -> Option<isize> {
        let wh = self.window.window_handle().ok()?;
        match wh.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    fn render_frame(
        &mut self,
        clear_bgra: u32,
        mut draw_fn: impl FnMut(&mut egui::Ui),
    ) -> Result<bool> {
        let size = self.window.inner_size();
        let width = NonZeroU32::new(size.width.max(1)).unwrap_or(NonZeroU32::MIN);
        let height = NonZeroU32::new(size.height.max(1)).unwrap_or(NonZeroU32::MIN);

        self.surface
            .resize(width, height)
            .map_err(|e| anyhow::anyhow!("softbuffer resize failed: {e}"))?;

        let mut raw_input = self.egui_winit.take_egui_input(self.window.as_ref());
        if !self.pending_events.is_empty() {
            raw_input.events.append(&mut self.pending_events);
        }

        let full_output = self.egui_ctx.run_ui(raw_input, |ui| {
            draw_fn(ui);
        });

        let mut should_close = false;
        let mut repaint_delay = Duration::from_secs(60);
        if let Some(vp_out) = full_output
            .viewport_output
            .get(&self.egui_ctx.viewport_id())
        {
            repaint_delay = vp_out.repaint_delay;
            for cmd in &vp_out.commands {
                match cmd {
                    ViewportCommand::Close => should_close = true,
                    ViewportCommand::CancelClose => should_close = false,
                    ViewportCommand::StartDrag => {
                        let _ = self.window.drag_window();
                    }
                    ViewportCommand::Title(t) => self.window.set_title(t),
                    ViewportCommand::Visible(v) => self.window.set_visible(*v),
                    ViewportCommand::Minimized(m) => self.window.set_minimized(*m),
                    ViewportCommand::Maximized(m) => self.window.set_maximized(*m),
                    ViewportCommand::Fullscreen(fs) => {
                        self.is_fullscreen = *fs;
                        self.window.set_fullscreen(if *fs {
                            Some(Fullscreen::Borderless(None))
                        } else {
                            None
                        });
                    }
                    ViewportCommand::InnerSize(sz) => {
                        let _ = self
                            .window
                            .request_inner_size(LogicalSize::new(sz.x, sz.y));
                    }
                    ViewportCommand::Focus => self.window.focus_window(),
                    ViewportCommand::RequestCut => self.pending_events.push(egui::Event::Cut),
                    ViewportCommand::RequestCopy => self.pending_events.push(egui::Event::Copy),
                    ViewportCommand::RequestPaste => {
                        if let Some(txt) = self.egui_winit.clipboard_text() {
                            self.pending_events.push(egui::Event::Paste(txt));
                        }
                    }
                    _ => {}
                }
            }
        }

        self.egui_winit
            .handle_platform_output(self.window.as_ref(), full_output.platform_output);

        let clipped = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|e| anyhow::anyhow!("softbuffer buffer_mut failed: {e}"))?;
        buffer.fill(clear_bgra);

        let mut buf_ref = BufferMutRef::new(
            bytemuck::cast_slice_mut(&mut buffer),
            width.get() as usize,
            height.get() as usize,
        );
        self.renderer.render(
            &mut buf_ref,
            &clipped,
            &full_output.textures_delta,
            full_output.pixels_per_point,
        );
        buffer
            .present()
            .map_err(|e| anyhow::anyhow!("softbuffer present failed: {e}"))?;

        self.next_repaint_at = None;
        if !should_close {
            if repaint_delay == Duration::ZERO {
                self.window.request_redraw();
            } else if repaint_delay < Duration::from_secs(60) {
                self.next_repaint_at = Some(Instant::now() + repaint_delay);
            }
        }

        Ok(should_close)
    }
}

pub type AppFactory = Box<dyn FnOnce(&Context, Option<isize>) -> SonoraApp>;

struct RunnerState {
    proxy: EventLoopProxy<UserEvent>,
    softbuffer_ctx: Option<softbuffer::Context<OwnedDisplayHandle>>,
    factory: Option<AppFactory>,
    app: Option<SonoraApp>,
    main_host: Option<WindowHost>,
    mini_host: Option<WindowHost>,
    probe_result: Option<MemorySnapshot>,
}

impl ApplicationHandler<UserEvent> for RunnerState {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.main_host.is_some() {
            return;
        }
        let sb_ctx = match softbuffer::Context::new(el.owned_display_handle()) {
            Ok(c) => c,
            Err(err) => {
                tracing::error!("Failed creating softbuffer context: {err}");
                el.exit();
                return;
            }
        };

        let main_ctx = Context::default();
        let proxy = self.proxy.clone();
        main_ctx.set_request_repaint_callback(move |info| {
            let when = Instant::now() + info.delay;
            let _ = proxy.send_event(UserEvent::RequestRepaint {
                viewport_id: info.viewport_id,
                when,
            });
        });

        let mut attrs = Window::default_attributes()
            .with_title("Sonora")
            .with_inner_size(LogicalSize::new(1240.0, 820.0))
            .with_min_inner_size(LogicalSize::new(880.0, 580.0))
            .with_decorations(false);

        if let Some(ico) = load_window_icon() {
            if let Ok(win_icon) = Icon::from_rgba(ico.rgba, ico.width, ico.height) {
                attrs = attrs.with_window_icon(Some(win_icon));
            }
        }

        let host = match WindowHost::new(el, &sb_ctx, main_ctx.clone(), ViewportId::ROOT, attrs) {
            Ok(h) => h,
            Err(err) => {
                tracing::error!("Failed creating main window: {err}");
                el.exit();
                return;
            }
        };
        let hwnd = host.hwnd();

        if let Some(factory) = self.factory.take() {
            let app = factory(&main_ctx, hwnd);
            self.app = Some(app);
        }

        host.window.request_redraw();
        self.softbuffer_ctx = Some(sb_ctx);
        self.main_host = Some(host);
    }

    fn user_event(&mut self, _el: &ActiveEventLoop, event: UserEvent) {
        let UserEvent::RequestRepaint {
            viewport_id,
            when,
        } = event;

        let now = Instant::now();
        let target_host = if viewport_id == ViewportId::ROOT {
            self.main_host.as_mut()
        } else {
            self.mini_host.as_mut()
        };
        if let Some(host) = target_host {
            if when <= now + Duration::from_millis(2) {
                host.next_repaint_at = None;
                host.window.request_redraw();
            } else {
                host.next_repaint_at = Some(match host.next_repaint_at {
                    Some(prev) => prev.min(when),
                    None => when,
                });
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let mut earliest: Option<Instant> = None;

        for host in [&mut self.main_host, &mut self.mini_host].into_iter().flatten() {
            if let Some(target) = host.next_repaint_at {
                if now >= target {
                    host.next_repaint_at = None;
                    host.window.request_redraw();
                } else {
                    earliest = Some(match earliest {
                        Some(prev) => prev.min(target),
                        None => target,
                    });
                }
            }
        }

        if let Some(next_at) = earliest {
            el.set_control_flow(ControlFlow::WaitUntil(next_at));
        } else {
            el.set_control_flow(ControlFlow::Wait);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, window_id: WindowId, event: WindowEvent) {
        let is_main = self
            .main_host
            .as_ref()
            .is_some_and(|h| h.window.id() == window_id);
        let is_mini = self
            .mini_host
            .as_ref()
            .is_some_and(|h| h.window.id() == window_id);

        if is_main {
            match event {
                WindowEvent::CloseRequested => {
                    if let Some(ref mut app) = self.app {
                        if app.probe_result.is_none() {
                            app.probe_result = Some(sample_memory_snapshot());
                        }
                        self.probe_result = app.probe_result;
                        app.on_exit();
                    }
                    el.exit();
                }
                WindowEvent::RedrawRequested => {
                    if let (Some(ref mut host), Some(ref mut app)) =
                        (&mut self.main_host, &mut self.app)
                    {
                        let clear_bgra = app.clear_color_bgra();
                        match host.render_frame(clear_bgra, |ui| app.update(ui)) {
                            Ok(true) => {
                                if app.probe_result.is_none() {
                                    app.probe_result = Some(sample_memory_snapshot());
                                }
                                self.probe_result = app.probe_result;
                                app.on_exit();
                                el.exit();
                                return;
                            }
                            Ok(false) => {}
                            Err(err) => {
                                tracing::warn!("Main render frame error: {err}");
                            }
                        }

                        // Sync secondary Mini-Player window lifecycle
                        let want_mini = app.is_mini_player_open();
                        if want_mini && self.mini_host.is_none() {
                            if let Some(ref sb_ctx) = self.softbuffer_ctx {
                                let mini_ctx = Context::default();
                                let vp_id = ViewportId::from_hash_of("sonora_mini_player");
                                let proxy = self.proxy.clone();
                                mini_ctx.set_request_repaint_callback(move |info| {
                                    let _ = proxy.send_event(UserEvent::RequestRepaint {
                                        viewport_id: info.viewport_id,
                                        when: Instant::now() + info.delay,
                                    });
                                });
                                let attrs = Window::default_attributes()
                                    .with_title("Sonora Mini-Player")
                                    .with_inner_size(LogicalSize::new(360.0, 205.0))
                                    .with_min_inner_size(LogicalSize::new(320.0, 190.0))
                                    .with_decorations(false)
                                    .with_window_level(WindowLevel::AlwaysOnTop);
                                if let Ok(mh) =
                                    WindowHost::new(el, sb_ctx, mini_ctx, vp_id, attrs)
                                {
                                    mh.window.request_redraw();
                                    self.mini_host = Some(mh);
                                }
                            }
                        } else if !want_mini && self.mini_host.is_some() {
                            app.notify_mini_player_closed();
                            self.mini_host = None;
                        }
                    }
                }
                other => {
                    if let Some(ref mut host) = self.main_host {
                        let resp = host.egui_winit.on_window_event(host.window.as_ref(), &other);
                        if resp.repaint {
                            host.window.request_redraw();
                        }
                    }
                }
            }
        } else if is_mini {
            match event {
                WindowEvent::CloseRequested => {
                    if let Some(ref mut app) = self.app {
                        app.notify_mini_player_closed();
                    }
                    self.mini_host = None;
                }
                WindowEvent::RedrawRequested => {
                    if let (Some(ref mut host), Some(ref mut app)) =
                        (&mut self.mini_host, &mut self.app)
                    {
                        let clear_bgra = app.clear_color_bgra();
                        match host.render_frame(clear_bgra, |ui| app.render_mini_player(ui)) {
                            Ok(true) => {
                                app.notify_mini_player_closed();
                                self.mini_host = None;
                            }
                            Ok(false) => {
                                if !app.is_mini_player_open() {
                                    app.notify_mini_player_closed();
                                    self.mini_host = None;
                                }
                            }
                            Err(err) => {
                                tracing::warn!("Mini-Player render error: {err}");
                            }
                        }
                    }
                }
                other => {
                    if let Some(ref mut host) = self.mini_host {
                        let resp = host.egui_winit.on_window_event(host.window.as_ref(), &other);
                        if resp.repaint {
                            host.window.request_redraw();
                        }
                    }
                }
            }
        }
    }
}

pub fn run_native_software_app(factory: AppFactory) -> Result<Option<MemorySnapshot>> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();

    let mut state = RunnerState {
        proxy,
        softbuffer_ctx: None,
        factory: Some(factory),
        app: None,
        main_host: None,
        mini_host: None,
        probe_result: None,
    };

    event_loop.run_app(&mut state)?;
    Ok(state.probe_result)
}
