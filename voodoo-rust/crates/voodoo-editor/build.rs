fn main() {
    println!("cargo:rerun-if-changed=src/platform/emscripten_http.c");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("emscripten") {
        cc::Build::new()
            .file("src/platform/emscripten_http.c")
            .warnings(true)
            .compile("voodoo_emscripten_http");
    }
}
