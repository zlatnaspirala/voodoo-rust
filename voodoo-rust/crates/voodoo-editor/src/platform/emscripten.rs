use crate::app::VoodooEditorApp;
use crate::emscripten_input::em_input::*;
use crate::input::CameraControlMode;
use voodoo_rhi::RhiDevice;
use voodoo_rhi_emdawn::EmdawnRhiDevice;
use std::ffi::{CStr, CString, c_int, c_void};

unsafe extern "C" {
    fn emscripten_set_main_loop_arg(
        func: extern "C" fn(*mut c_void),
        arg: *mut c_void,
        fps: i32,
        simulate_infinite_loop: i32,
    );
    fn emscripten_get_now() -> f64;
}

struct EmState {
    rhi: EmdawnRhiDevice,
    app: VoodooEditorApp,
    last_ms: f64,
    events: Vec<egui::Event>,
    cursor: egui::Pos2,
    orbit_dragging: bool,
    fps_left_dragging: bool,
}

/// # Safety
/// `arg` must be the live pointer produced by `Box::into_raw` in `run_with_setup`.
/// Emscripten must serialize callbacks on the main thread; concurrent or
/// reentrant callbacks would create aliased mutable references to this state.
unsafe fn callback_state<'a>(arg: *mut c_void) -> &'a mut EmState {
    unsafe { &mut *(arg as *mut EmState) }
}

extern "C" fn on_mouse_move(
    _event_type: c_int,
    ev: *const EmscriptenMouseEvent,
    arg: *mut c_void,
) -> c_int {
    let state = unsafe { callback_state(arg) };
    let e = unsafe { &*ev };
    let pos = egui::pos2(e.target_x as f32, e.target_y as f32);
    let delta = pos - state.cursor;
    state.cursor = pos;
    let look_active = (state.orbit_dragging
        || (state.fps_left_dragging && state.app.controllers.active == CameraControlMode::FirstPerson))
        && !state.app.gizmo.is_dragging();
    if look_active && state.app.controllers.active != CameraControlMode::Ortho2D {
        state.app.controllers.orbit.yaw -= delta.x * 0.005;
        state.app.controllers.orbit.pitch = (state.app.controllers.orbit.pitch - delta.y * 0.005).clamp(-1.42, 1.42);
    }
    state.events.push(egui::Event::PointerMoved(pos));
    0
}

extern "C" fn on_mouse_button(
    event_type: c_int,
    ev: *const EmscriptenMouseEvent,
    arg: *mut c_void,
) -> c_int {
    let state = unsafe { callback_state(arg) };
    let e = unsafe { &*ev };
    let pressed = event_type == 5;
    let ui_blocked = state.app.is_pointer_over_ui();
    if e.button == 2 {
        state.orbit_dragging = pressed && !ui_blocked;
    }
    if e.button == 0 {
        state.fps_left_dragging = pressed && !ui_blocked;
    }
    let btn = match e.button {
        0 => Some(egui::PointerButton::Primary),
        2 => Some(egui::PointerButton::Secondary),
        1 => Some(egui::PointerButton::Middle),
        _ => None,
    };
    if let Some(button) = btn {
        state.events.push(egui::Event::PointerButton {
            pos: state.cursor,
            button,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    0
}

extern "C" fn on_wheel(
    _event_type: c_int,
    ev: *const EmscriptenWheelEvent,
    arg: *mut c_void,
) -> c_int {
    let state = unsafe { callback_state(arg) };
    let e = unsafe { &*ev };
    let dy = -(e.delta_y as f32) * 0.02;
    state.events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, dy),
        modifiers: egui::Modifiers::default(),
    });
    if !state.app.is_pointer_over_ui() {
        if state.app.controllers.active == CameraControlMode::Ortho2D {
            state.app.controllers.ortho_height = (state.app.controllers.ortho_height - dy).clamp(4.0, 40.0);
        } else {
            state.app.controllers.orbit.distance = (state.app.controllers.orbit.distance - dy).clamp(3.0, 60.0);
        }
    }
    0
}

fn handle_key(state: &mut EmState, ev: *const EmscriptenKeyboardEvent, pressed: bool) -> c_int {
    let e = unsafe { &*ev };
    let code = unsafe { CStr::from_ptr(e.code.as_ptr()) }.to_string_lossy();
    if !pressed || !state.app.egui_ctx.wants_keyboard_input() {
        state.app.keys.set_code(&code, pressed);
    }
    if matches!(
        code.as_ref(),
        "Space" | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight"
    ) {
        1
    } else {
        0
    }
}

extern "C" fn on_key_down(
    _event_type: c_int,
    ev: *const EmscriptenKeyboardEvent,
    arg: *mut c_void,
) -> c_int {
    let state = unsafe { callback_state(arg) };
    handle_key(state, ev, true)
}

extern "C" fn on_key_up(
    _event_type: c_int,
    ev: *const EmscriptenKeyboardEvent,
    arg: *mut c_void,
) -> c_int {
    let state = unsafe { callback_state(arg) };
    handle_key(state, ev, false)
}

extern "C" fn main_loop_tick(arg: *mut c_void) {
    let state = unsafe { callback_state(arg) };
    let now = unsafe { emscripten_get_now() };
    let dt = (((now - state.last_ms) * 0.001) as f32).clamp(0.001, 0.1);
    state.last_ms = now;
    let (w, h) = voodoo_rhi::RhiDevice::surface_size(&state.rhi);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(w as f32, h as f32),
        )),
        events: std::mem::take(&mut state.events),
        ..Default::default()
    };
    let _ = state.app.update_and_render(&mut state.rhi, dt, raw);
}

pub fn run() {
    run_with_setup(|rhi| VoodooEditorApp::new(rhi));
}

pub fn run_with_setup<F>(setup: F)
where
    F: FnOnce(&mut dyn RhiDevice) -> VoodooEditorApp,
{
    let mut rhi = EmdawnRhiDevice::new("#canvas", 1280, 720).expect("init emdawnwebgpu");
    let app = setup(&mut rhi);
    let boxed = Box::new(EmState {
        rhi,
        app,
        last_ms: unsafe { emscripten_get_now() },
        events: Vec::new(),
        cursor: egui::Pos2::ZERO,
        orbit_dragging: false,
        fps_left_dragging: false,
    });
    // The main loop is registered as non-returning and owns this state for its
    // full lifetime. A future stoppable loop must unregister all callbacks and
    // reconstruct this Box exactly once after callbacks have quiesced.
    let raw_ptr = Box::into_raw(boxed) as *mut c_void;
    let sel = CString::new("#canvas").unwrap();
    let doc = CString::new("#document").unwrap();
    unsafe {
        emscripten_set_mousemove_callback_on_thread(
            sel.as_ptr(),
            raw_ptr,
            0,
            on_mouse_move,
            std::ptr::null_mut(),
        );
        emscripten_set_mousedown_callback_on_thread(
            sel.as_ptr(),
            raw_ptr,
            0,
            on_mouse_button,
            std::ptr::null_mut(),
        );
        emscripten_set_mouseup_callback_on_thread(
            sel.as_ptr(),
            raw_ptr,
            0,
            on_mouse_button,
            std::ptr::null_mut(),
        );
        emscripten_set_wheel_callback_on_thread(
            sel.as_ptr(),
            raw_ptr,
            0,
            on_wheel,
            std::ptr::null_mut(),
        );
        emscripten_set_keydown_callback_on_thread(
            doc.as_ptr(),
            raw_ptr,
            0,
            on_key_down,
            std::ptr::null_mut(),
        );
        emscripten_set_keyup_callback_on_thread(
            doc.as_ptr(),
            raw_ptr,
            0,
            on_key_up,
            std::ptr::null_mut(),
        );
        emscripten_set_main_loop_arg(main_loop_tick, raw_ptr, 0, 1);
    }
}
