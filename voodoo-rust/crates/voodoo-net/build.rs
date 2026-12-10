fn main() {
    println!("cargo:rerun-if-changed=c_shim/webrtc_emscripten.c");
    println!("cargo:rerun-if-changed=c_shim/emscripten_http.c");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "emscripten" {
        cc::Build::new()
            .file("c_shim/webrtc_emscripten.c")
            .file("c_shim/emscripten_http.c")
            .compile("voodoo_webrtc_emscripten");
    }
}
