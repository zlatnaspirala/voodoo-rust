use crate::app::VoodooEditorApp;
use voodoo_rhi::RhiDevice;

pub mod app;
pub mod assets;
pub mod egui_rhi;
pub mod emscripten_input;
pub mod input;
pub mod platform;
pub mod project;
pub mod ui;

pub fn run_desktop_or_web() {
    #[cfg(target_os = "emscripten")]
    platform::emscripten::run_with_setup(|rhi| VoodooEditorApp::new(rhi));

    #[cfg(all(not(target_os = "emscripten"), not(target_os = "android")))]
    platform::winit_runner::run_standard_with_setup(|rhi| VoodooEditorApp::new(rhi));
}

pub fn run_example<F>(title: &'static str, setup: F)
where
    F: FnOnce(&mut dyn RhiDevice) -> VoodooEditorApp + 'static,
{
    #[cfg(target_os = "emscripten")]
    {
        let _ = title;
        platform::emscripten::run_with_setup(setup);
    }

    #[cfg(all(not(target_os = "emscripten"), not(target_os = "android")))]
    platform::winit_runner::run_with_title_and_setup(title, setup);
}
