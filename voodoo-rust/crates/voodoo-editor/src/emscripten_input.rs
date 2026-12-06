#[cfg(target_os = "emscripten")]
pub mod em_input {
    use std::ffi::{c_char, c_int, c_void};

    #[repr(C)]
    pub struct EmscriptenMouseEvent {
        pub timestamp: f64,
        pub screen_x: c_int,
        pub screen_y: c_int,
        pub client_x: c_int,
        pub client_y: c_int,
        pub ctrl_key: c_int,
        pub shift_key: c_int,
        pub alt_key: c_int,
        pub meta_key: c_int,
        pub button: u16,
        pub buttons: u16,
        pub movement_x: c_int,
        pub movement_y: c_int,
        pub target_x: c_int,
        pub target_y: c_int,
        pub padding: c_int,
    }

    #[repr(C)]
    pub struct EmscriptenKeyboardEvent {
        pub timestamp: f64,
        pub location: u32,
        pub ctrl_key: c_int,
        pub shift_key: c_int,
        pub alt_key: c_int,
        pub meta_key: c_int,
        pub repeat: c_int,
        pub key: [c_char; 32],
        pub code: [c_char; 32],
        pub char_value: [c_char; 32],
        pub char_code: u32,
        pub key_code: u32,
        pub which: u32,
    }

    #[repr(C)]
    pub struct EmscriptenWheelEvent {
        pub mouse: EmscriptenMouseEvent,
        pub delta_x: f64,
        pub delta_y: f64,
        pub delta_z: f64,
        pub delta_mode: u32,
    }

    unsafe extern "C" {
        pub fn emscripten_set_mousemove_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const EmscriptenMouseEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        pub fn emscripten_set_mousedown_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const EmscriptenMouseEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        pub fn emscripten_set_mouseup_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const EmscriptenMouseEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        pub fn emscripten_set_wheel_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const EmscriptenWheelEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        pub fn emscripten_set_keydown_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const EmscriptenKeyboardEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        pub fn emscripten_set_keyup_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const EmscriptenKeyboardEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
    }
}
