fn main() {
    println!("cargo:rerun-if-changed=cpp/joltc_bridge.h");
    println!("cargo:rerun-if-changed=cpp/joltc_bridge.cpp");
    println!("cargo:rerun-if-env-changed=JOLT_PHYSICS_DIR");

    let jolt_enabled = std::env::var("CARGO_FEATURE_JOLT_CPP").is_ok();
    if !jolt_enabled {
        return;
    }

    let jolt_dir = std::env::var("JOLT_PHYSICS_DIR").expect(
        "JOLT_PHYSICS_DIR must point to the cloned JoltPhysics repository when feature 'jolt-cpp' is enabled",
    );

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .include(&jolt_dir)
        .include("cpp")
        .file("cpp/joltc_bridge.cpp")
        .define("JPH_CROSS_PLATFORM_DETERMINISTIC", None);

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "emscripten" {
        build.flag("-msimd128").define("JPH_DISABLE_CUSTOM_ALLOCATOR", None);
    } else if target_os == "ios" {
        build.define("JPH_DISABLE_CUSTOM_ALLOCATOR", None);
    }

    build.compile("voodoo_joltc_bridge");
    println!("cargo:rustc-link-lib=Jolt");
}
