#[unsafe(no_mangle)]
pub extern "C" fn voodoo_ios_main() {
    crate::run_desktop_or_web();
}
