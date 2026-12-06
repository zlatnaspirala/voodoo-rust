# Lord of the Engines

High-performance 3D scene graph, GPU-driven WebGPU renderer, Jolt Physics simulation, WebRTC multiplayer, and pure-Rust canvas shader/visual scripting editor — written in idiomatic Rust and compiled natively, to the browser via **Emscripten (`wasm32-unknown-emscripten` + `emdawnwebgpu`)**, and adaptable to **Android (Vulkan)**.

---

## Crate Architecture (Single Responsibility)

| Crate | Responsibility |
| --- | --- |
| `lord-core` | Generational IDs, flat SoA `TransformPool`, bounding volumes, frustums, `Scene` |
| `lord-rhi` | Backend-agnostic GPU handles, `DeviceCaps` (subgroups / MDI), command & pass traits |
| `lord-rhi-wgpu` | Native Vulkan / DX12 / Metal implementation via `wgpu` |
| `lord-rhi-emdawn` | Emscripten `webgpu.h` C-ABI FFI backend (`--use-port=emdawnwebgpu`) |
| `lord-gltf` | `.glb`/`.gltf` + animations importer, procedural mesh factory (`TorusKnot`, `Icosphere`, `Capsule`, `Terrain`), `morphTo`, `LOD0..3` & `Meshlet64` |
| `lord-render` | RenderGraph DAG, SDSM/CSM+PCSS+Contact Shadows, Hi-Z SSR, Clustered Forward+, Planar Water, GPU Vertex Anim Sets (`Wave`/`Tornado`/`Pulse`/`Flag`/`Morph`) |
| `lord-physics` | Jolt Physics C++ `extern "C"` bridge (`build.rs` + deterministic Rust fallback) |
| `lord-graph` | Shader Node Graph (`naga` WGSL) + Visual Script VM with editable per-pin default values & branching |
| `lord-net` | Shared multiplayer protocol & WebRTC DataChannel transport |
| `lord-signaling` | Standalone `axum` WebSocket WebRTC signaling server |
| `lord-editor` | Pure-Rust `egui` canvas viewport, interactive node graph with inline pin default editors, and render debugger |

---

## Examples (`examples/`)

Run any single-source demo natively or compile it to `wasm32-unknown-emscripten`:
```bash
cargo run -p lord-editor --example 01_draw_cube
cargo run -p lord-editor --example 02_procedural_factory_morph
cargo run -p lord-editor --example 03_vertex_anim_sets
cargo run -p lord-editor --example 04_glb_animations
cargo run -p lord-editor --example 05_ragdoll_physics
cargo run -p lord-editor --example 06_visual_script_multiplayer
```
See [`examples/README.md`](examples/README.md) for descriptions and Emscripten build commands.

---

## Prerequisites

* **Rust toolchain (1.85+ / Edition 2024):** <https://rustup.rs>
* **Optional Jolt Physics C++:** Clone [JoltPhysics](https://github.com/jrouwe/JoltPhysics) and build its static `Jolt` library (instructions below). Without `JOLT_PHYSICS_DIR`, `lord-physics` builds cleanly with its built-in deterministic fallback solver.

---

## Building on Desktop (Linux, macOS, Windows)

### Linux (Vulkan)
Install Vulkan loader + windowing system dev packages before compiling:

**Ubuntu / Debian:**
```bash
sudo apt update
sudo apt install -y build-essential pkg-config cmake \
  libvulkan-dev vulkan-tools \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev libxkbcommon-dev \
  libwayland-dev libasound2-dev
```

**Fedora:**
```bash
sudo dnf install -y gcc gcc-c++ cmake pkg-config vulkan-loader-devel \
  libX11-devel libXcursor-devel libXrandr-devel libXi-devel libxkbcommon-devel wayland-devel
```

**Run Editor & Signaling Server:**
```bash
cargo run -p lord-editor --release
cargo run -p lord-signaling --release   # WebSocket signaling on ws://0.0.0.0:9090/ws
```

### macOS (Metal)
1. Install Xcode Command Line Tools:
   ```bash
   xcode-select --install
   ```
2. Run directly (Metal backend is selected automatically via `wgpu`):
   ```bash
   cargo run -p lord-editor --release
   ```
   *(Note: Apple Silicon / Metal supports subgroups on modern macOS; if a feature is unavailable on an older GPU, `lord-rhi` drops cleanly to Tier-2 indirect draws.)*

### Windows (DirectX 12 / Vulkan)
1. Install **Visual Studio Build Tools 2022** with the **Desktop development with C++** workload (MSVC + Windows 10/11 SDK).
2. Run in PowerShell or Command Prompt:
   ```powershell
   cargo run -p lord-editor --release
   ```
   DX12 or Vulkan is selected automatically via `wgpu` (`Backends::PRIMARY`).

---

## Building for Web via Emscripten (`wasm32-unknown-emscripten` + `emdawnwebgpu`)

1. Install and activate **emsdk 4.0+** (required for `--use-port=emdawnwebgpu`):
   ```bash
   git clone https://github.com/emscripten-core/emsdk.git
   cd emsdk
   ./emsdk install latest
   ./emsdk activate latest
   source ./emsdk_env.sh      # On Windows: emsdk_env.bat
   ```
2. Add the Rust Emscripten target:
   ```bash
   rustup target add wasm32-unknown-emscripten
   ```
3. Build the pure-Rust WASM binary + HTML shell:
   ```bash
   cargo build -p lord-editor --target wasm32-unknown-emscripten --profile wasm-release
   ```
4. Serve the generated `.html`, `.js`, and `.wasm` from `target/wasm32-unknown-emscripten/wasm-release/` over HTTP/HTTPS (WebGPU requires a secure context or `localhost`):
   ```bash
   python3 -m http.server 8080 --directory target/wasm32-unknown-emscripten/wasm-release
   ```
5. Open in Chrome / Edge 121+ (or Chromium with `#enable-unsafe-webgpu` to test experimental WGSL `subgroups`).

---

## Enabling Full Jolt Physics C++ (`lord-physics/jolt-cpp`)

1. Build JoltPhysics static library with `JPH_CROSS_PLATFORM_DETERMINISTIC`:
   ```bash
   git clone https://github.com/jrouwe/JoltPhysics.git
   cmake -S JoltPhysics/Build -B JoltPhysics/Build/out \
     -DCMAKE_BUILD_TYPE=Release \
     -DCROSS_PLATFORM_DETERMINISTIC=ON \
     -DENABLE_ALL_WARNINGS=OFF
   cmake --build JoltPhysics/Build/out -j
   ```
   *(For Emscripten web builds, configure CMake with `emcmake cmake ...` so `libJolt.a` targets `wasm32`.)*
2. Point `JOLT_PHYSICS_DIR` to `JoltPhysics` and pass `--features lord-physics/jolt-cpp`:
   ```bash
   export JOLT_PHYSICS_DIR=/absolute/path/to/JoltPhysics
   cargo run -p lord-editor --release --features lord-physics/jolt-cpp
   ```

---

## Porting to Android (Vulkan) — Built-in

`lord-editor` includes native Android support via `crates/lord-editor/src/platform/android.rs` (`android_main` using `winit` `android-game-activity`), `cdylib` output, and mobile touch-to-`egui` + two-finger camera orbit handling:

1. **GPU Backend (`lord-rhi-wgpu`):** Runs directly on Android **Vulkan**, using subgroups and `MULTI_DRAW_INDIRECT` on Adreno 6xx/7xx and Mali-G7x+ GPUs with automatic Tier-2 fallback.
2. **Jolt Physics (`lord-physics`):** `build.rs` + `cpp/joltc_bridge.cpp` compile with Android NDK `clang++`.
3. **Build `.so` for Android Studio / Gradle (`GameActivity`):**
   ```bash
   rustup target add aarch64-linux-android
   cargo install cargo-ndk
   cargo ndk -t arm64-v8a -o ./android/app/src/main/jniLibs build -p lord-editor --release
   ```

---

## Porting to iOS (Metal) — Built-in `staticlib` + `XCFramework`

iOS support is included via `staticlib` (`liblord_editor.a`), `crates/lord-editor/src/platform/ios.rs` (`lord_ios_main`), and ready-to-link Xcode files under `ios/` (`LordHost.h`, `main.swift`, `Info.plist`, `build_ios.sh`):

1. **GPU Backend (`lord-rhi-wgpu`):** `wgpu` uses **Metal** natively on iOS (`aarch64-apple-ios` / `aarch64-apple-ios-sim`). Metal does not expose Vulkan-style `MULTI_DRAW_INDIRECT_COUNT`, so `lord-rhi` automatically selects **Tier-2 Standard Indirect** while preserving all SDSM/CSM, PCSS, Contact Shadows, Hi-Z SSR, and Clustered Forward+ passes.
2. **Jolt Physics (`lord-physics`):** Build `libJolt.a` with `-DCMAKE_SYSTEM_NAME=iOS` and link with Xcode's `clang++`.
3. **Build `LordEditor.xcframework` on macOS:**
   ```bash
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
   chmod +x ios/build_ios.sh
   ./ios/build_ios.sh
   ```
   Drag `ios/out/LordEditor.xcframework`, `ios/main.swift`, and `ios/Info.plist` into an Xcode iOS App target, set `ios/LordHost.h` as the Objective-C Bridging Header, and link `Metal.framework`, `QuartzCore.framework`, and `UIKit.framework`. (For WebRTC multiplayer on iOS/Android native, implement `lord-net`'s `NetTransport` trait over `str0m` or `webrtc-rs`.)
