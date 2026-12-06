fn main() {
    println!("cargo:rerun-if-changed=c_shim/emdawn_bridge.h");
    println!("cargo:rerun-if-changed=c_shim/emdawn_bridge.cpp");
    println!("cargo:rerun-if-changed=c_shim/webgl2_backend.hpp");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "emscripten" {
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .file("c_shim/emdawn_bridge.cpp")
            .include("c_shim")
            .flag("--use-port=emdawnwebgpu")
            .compile("voodoo_emdawn_bridge");
    }
}
