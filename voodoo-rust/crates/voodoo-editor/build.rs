fn main() {
    println!("cargo:rerun-if-changed=src/platform/emscripten_http.c");
    println!("cargo:rerun-if-env-changed=TARGET");

    // TARGET is always provided to build scripts and identifies the compilation
    // target independently of the host running Cargo.
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.ends_with("emscripten") {
        // EM_JS is an Emscripten compiler extension. A host C compiler would
        // omit its JavaScript glue and leave the Rust extern unresolved.
        cc::Build::new()
            .target(&target)
            .compiler("emcc")
            .file("src/platform/emscripten_http.c")
            .warnings(true)
            .compile("voodoo_emscripten_http");
    }
}
