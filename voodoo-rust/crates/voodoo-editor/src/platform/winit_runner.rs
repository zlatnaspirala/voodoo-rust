use crate::app::{desktop_start_fullscreen, VoodooEditorApp};
use crate::input::CameraControlMode;
use voodoo_rhi::RhiDevice;
use voodoo_rhi_wgpu::WgpuRhiDevice;
use std::sync::Arc;
use std::time::Instant;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

pub struct WinitAppRunner {
    title: String,
    last_window_title: String,
    setup_fn: Option<Box<dyn FnOnce(&mut dyn RhiDevice) -> VoodooEditorApp>>,
    window: Option<Arc<Window>>,
    rhi: Option<WgpuRhiDevice>,
    app: Option<VoodooEditorApp>,
    last_frame: Instant,
    events: Vec<egui::Event>,
    cursor: egui::Pos2,
    orbit_dragging: bool,
    fps_left_dragging: bool,
    active_touch_id: Option<u64>,
    egui_modifiers: egui::Modifiers,
}

impl Default for WinitAppRunner {
    fn default() -> Self {
        Self::new("Voodoo Rust — Untitled (Unsaved)", |rhi| {
            VoodooEditorApp::new(rhi)
        })
    }
}

impl WinitAppRunner {
    pub fn new<F>(title: impl Into<String>, setup: F) -> Self
    where
        F: FnOnce(&mut dyn RhiDevice) -> VoodooEditorApp + 'static,
    {
        let title_str = title.into();
        Self {
            last_window_title: title_str.clone(),
            title: title_str,
            setup_fn: Some(Box::new(setup)),
            window: None,
            rhi: None,
            app: None,
            last_frame: Instant::now(),
            events: Vec::new(),
            cursor: egui::Pos2::ZERO,
            orbit_dragging: false,
            fps_left_dragging: false,
            active_touch_id: None,
            egui_modifiers: egui::Modifiers::default(),
        }
    }
}

fn winit_keycode_str(code: KeyCode) -> Option<&'static str> {
    match code {
        KeyCode::KeyW => Some("KeyW"),
        KeyCode::KeyA => Some("KeyA"),
        KeyCode::KeyS => Some("KeyS"),
        KeyCode::KeyD => Some("KeyD"),
        KeyCode::ArrowUp => Some("ArrowUp"),
        KeyCode::ArrowDown => Some("ArrowDown"),
        KeyCode::ArrowLeft => Some("ArrowLeft"),
        KeyCode::ArrowRight => Some("ArrowRight"),
        KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter => Some("Space"),
        KeyCode::Escape => Some("Escape"),
        KeyCode::ShiftLeft | KeyCode::ShiftRight => Some("ShiftLeft"),
        KeyCode::KeyE => Some("KeyE"),
        KeyCode::KeyF => Some("KeyF"),
        KeyCode::KeyR => Some("KeyR"),
        _ => None,
    }
}

fn winit_to_egui_key(code: KeyCode) -> Option<egui::Key> {
    match code {
        KeyCode::ArrowDown => Some(egui::Key::ArrowDown),
        KeyCode::ArrowLeft => Some(egui::Key::ArrowLeft),
        KeyCode::ArrowRight => Some(egui::Key::ArrowRight),
        KeyCode::ArrowUp => Some(egui::Key::ArrowUp),
        KeyCode::Escape => Some(egui::Key::Escape),
        KeyCode::Tab => Some(egui::Key::Tab),
        KeyCode::Backspace => Some(egui::Key::Backspace),
        KeyCode::Enter | KeyCode::NumpadEnter => Some(egui::Key::Enter),
        KeyCode::Space => Some(egui::Key::Space),
        KeyCode::Insert => Some(egui::Key::Insert),
        KeyCode::Delete => Some(egui::Key::Delete),
        KeyCode::Home => Some(egui::Key::Home),
        KeyCode::End => Some(egui::Key::End),
        KeyCode::PageUp => Some(egui::Key::PageUp),
        KeyCode::PageDown => Some(egui::Key::PageDown),
        KeyCode::KeyZ => Some(egui::Key::Z),
        KeyCode::KeyY => Some(egui::Key::Y),
        KeyCode::KeyV => Some(egui::Key::V),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn read_clipboard_text() -> Option<String> {
    use std::{ffi::c_void, slice};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(memory: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(memory: *mut c_void) -> i32;
        fn GlobalSize(memory: *mut c_void) -> usize;
    }

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let result = (|| {
            let memory = GetClipboardData(13); // CF_UNICODETEXT
            if memory.is_null() {
                return None;
            }
            let ptr = GlobalLock(memory) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let len = GlobalSize(memory) / std::mem::size_of::<u16>();
            let wide = slice::from_raw_parts(ptr, len);
            let text_len = wide.iter().position(|&ch| ch == 0).unwrap_or(len);
            let text = String::from_utf16_lossy(&wide[..text_len]);
            GlobalUnlock(memory);
            Some(text)
        })();
        CloseClipboard();
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn read_clipboard_text() -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
fn write_clipboard_text(text: &str) -> bool {
    use std::ffi::c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn CloseClipboard() -> i32;
        fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(memory: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(memory: *mut c_void) -> i32;
        fn GlobalFree(memory: *mut c_void) -> *mut c_void;
    }

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let result = (|| {
            if EmptyClipboard() == 0 {
                return false;
            }
            let bytes = wide.len() * std::mem::size_of::<u16>();
            let memory = GlobalAlloc(0x0002, bytes); // GMEM_MOVEABLE
            if memory.is_null() {
                return false;
            }
            let destination = GlobalLock(memory) as *mut u16;
            if destination.is_null() {
                GlobalFree(memory);
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), destination, wide.len());
            GlobalUnlock(memory);
            if SetClipboardData(13, memory).is_null() { // CF_UNICODETEXT
                GlobalFree(memory);
                false
            } else {
                true // The system owns the allocation after SetClipboardData succeeds.
            }
        })();
        CloseClipboard();
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn write_clipboard_text(_text: &str) -> bool {
    false
}

impl ApplicationHandler for WinitAppRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let fullscreen = desktop_start_fullscreen();
        let attrs = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(winit::dpi::LogicalSize::new(1440.0, 900.0))
            .with_fullscreen(if fullscreen {
                Some(winit::window::Fullscreen::Borderless(None))
            } else {
                None
            });
        let win = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let sz = win.inner_size();
        let mut rhi = WgpuRhiDevice::new(win.clone(), sz.width.max(1), sz.height.max(1))
            .expect("init WgpuRhiDevice");
        let app = match self.setup_fn.take() {
            Some(f) => f(&mut rhi),
            None => VoodooEditorApp::new(&mut rhi),
        };
        let initial_title = app.window_title();
        win.set_title(&initial_title);
        self.last_window_title = initial_title;
        win.request_redraw();
        self.window = Some(win);
        self.rhi = Some(rhi);
        self.app = Some(app);
        self.last_frame = Instant::now();
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {}

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if let (Some(rhi), Some(app)) = (self.rhi.as_mut(), self.app.as_mut()) {
                    if sz.width > 0 && sz.height > 0 {
                        rhi.resize_surface(sz.width, sz.height);
                        app.renderer.resize(rhi, sz.width, sz.height);
                    }
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                let s = mods.state();
                self.egui_modifiers = egui::Modifiers {
                    alt: s.alt_key(),
                    ctrl: s.control_key(),
                    shift: s.shift_key(),
                    mac_cmd: cfg!(target_os = "macos") && s.super_key(),
                    command: s.control_key() || (cfg!(target_os = "macos") && s.super_key()),
                };
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                let mods = self.egui_modifiers;
                if pressed && mods.command && event.physical_key == PhysicalKey::Code(KeyCode::KeyV) {
                    if let Some(text) = read_clipboard_text() {
                        self.events.push(egui::Event::Paste(text));
                    }
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    if let Some(egui_key) = winit_to_egui_key(code) {
                        self.events.push(egui::Event::Key {
                            key: egui_key,
                            physical_key: None,
                            pressed,
                            repeat: event.repeat,
                            modifiers: mods,
                        });
                    }
                    if pressed && !mods.command && !mods.ctrl {
                        if let Some(txt) = &event.text {
                            let clean: String = txt.chars().filter(|c| !c.is_control()).collect();
                            if !clean.is_empty() {
                                self.events.push(egui::Event::Text(clean));
                            }
                        }
                    }
                    if let Some(name) = winit_keycode_str(code) {
                        if let Some(app) = self.app.as_mut() {
                            if !pressed || !app.egui_ctx.wants_keyboard_input() {
                                app.keys.set_code(name, pressed);
                            }
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let pos = egui::pos2(position.x as f32, position.y as f32);
                let delta = pos - self.cursor;
                self.cursor = pos;
                if let Some(app) = self.app.as_mut() {
                    let look_active = (self.orbit_dragging
                        || (self.fps_left_dragging
                            && app.controllers.active == CameraControlMode::FirstPerson))
                        && !app.gizmo.is_dragging();
                    if look_active && app.controllers.active != CameraControlMode::Ortho2D {
                        app.controllers.orbit.yaw -= delta.x * 0.005;
                        app.controllers.orbit.pitch = (app.controllers.orbit.pitch - delta.y * 0.005).clamp(-1.42, 1.42);
                    }
                }
                self.events.push(egui::Event::PointerMoved(pos));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                let ui_blocked = self
                    .app
                    .as_ref()
                    .map(|a| a.is_pointer_over_ui())
                    .unwrap_or(false);
                if button == MouseButton::Right {
                    self.orbit_dragging = pressed && !ui_blocked;
                }
                if button == MouseButton::Left {
                    self.fps_left_dragging = pressed && !ui_blocked;
                }
                let btn = match button {
                    MouseButton::Left => Some(egui::PointerButton::Primary),
                    MouseButton::Right => Some(egui::PointerButton::Secondary),
                    MouseButton::Middle => Some(egui::PointerButton::Middle),
                    _ => None,
                };
                if let Some(b) = btn {
                    self.events.push(egui::Event::PointerButton {
                        pos: self.cursor,
                        button: b,
                        pressed,
                        modifiers: egui::Modifiers::default(),
                    });
                }
            }
            WindowEvent::Touch(touch) => {
                let pos = egui::pos2(touch.location.x as f32, touch.location.y as f32);
                let delta = pos - self.cursor;
                self.cursor = pos;
                let ui_blocked = self
                    .app
                    .as_ref()
                    .map(|a| a.is_pointer_over_ui())
                    .unwrap_or(false);
                match touch.phase {
                    TouchPhase::Started => {
                        if self.active_touch_id.is_none() {
                            self.active_touch_id = Some(touch.id);
                            self.events.push(egui::Event::PointerMoved(pos));
                            self.events.push(egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: egui::Modifiers::default(),
                            });
                        } else {
                            self.orbit_dragging = !ui_blocked;
                        }
                    }
                    TouchPhase::Moved => {
                        if self.orbit_dragging {
                            if let Some(app) = self.app.as_mut() {
                                if !app.gizmo.is_dragging() {
                                    app.controllers.orbit.yaw -= delta.x * 0.005;
                                    app.controllers.orbit.pitch =
                                        (app.controllers.orbit.pitch - delta.y * 0.005).clamp(-1.4, 1.4);
                                }
                            }
                        } else if self.active_touch_id == Some(touch.id) {
                            self.events.push(egui::Event::PointerMoved(pos));
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if self.active_touch_id == Some(touch.id) {
                            self.active_touch_id = None;
                            self.events.push(egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: false,
                                modifiers: egui::Modifiers::default(),
                            });
                        }
                        self.orbit_dragging = false;
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32 * 0.02, p.y as f32 * 0.02),
                };
                self.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(dx, dy),
                    modifiers: egui::Modifiers::default(),
                });
                let zoom_delta = dy * 1.2;
                if let Some(app) = self.app.as_mut() {
                    if !app.is_pointer_over_ui() {
                        if app.controllers.active == CameraControlMode::Ortho2D {
                            app.controllers.ortho_height = (app.controllers.ortho_height - zoom_delta).clamp(4.0, 40.0);
                        } else {
                            app.controllers.orbit.distance = (app.controllers.orbit.distance - zoom_delta).clamp(3.0, 60.0);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.1);
                self.last_frame = now;
                let mods = self.egui_modifiers;
                if let (Some(rhi), Some(app), Some(win)) =
                    (self.rhi.as_mut(), self.app.as_mut(), self.window.as_ref())
                {
                    let (w, h) = rhi.surface_size();
                    if w > 0 && h > 0 {
                        let raw = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(w as f32, h as f32),
                            )),
                            modifiers: mods,
                            events: std::mem::take(&mut self.events),
                            ..Default::default()
                        };
                        let platform_output = app.update_and_render(rhi, dt, raw);
                        if !platform_output.copied_text.is_empty()
                            && !write_clipboard_text(&platform_output.copied_text)
                        {
                            log::warn!("Could not write text to the system clipboard");
                        }
                        if app.should_exit {
                            event_loop.exit();
                            return;
                        }
                        let next_title = app.window_title();
                        if next_title != self.last_window_title {
                            win.set_title(&next_title);
                            self.last_window_title = next_title;
                        }
                    }
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }
}

pub fn run_standard_with_setup<F>(setup: F)
where
    F: FnOnce(&mut dyn RhiDevice) -> VoodooEditorApp + 'static,
{
    run_with_title_and_setup("Voodoo Rust — Rust WebGPU", setup);
}

pub fn run_with_title_and_setup<F>(title: impl Into<String>, setup: F)
where
    F: FnOnce(&mut dyn RhiDevice) -> VoodooEditorApp + 'static,
{
    #[cfg(all(not(target_os = "android"), not(target_os = "ios")))]
    let _ = env_logger::try_init();
    let event_loop = EventLoop::new().expect("event loop");
    let mut runner = WinitAppRunner::new(title, setup);
    event_loop.run_app(&mut runner).expect("run app");
}
