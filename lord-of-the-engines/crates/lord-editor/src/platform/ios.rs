#[unsafe(no_mangle)]
pub extern "C" fn lord_ios_main() {
    crate::run_desktop_or_web();
}
