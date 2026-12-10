# Voodoo Rust

> version 0.2 beta wip/underconstruction

>
> Web app is only for docs page, nothing relation with core.
> Web app docs is duplicated for now because google ai studio not tolarate 
> emprty rood folder. On first release root will be cleaned.
> Before release in main focus is functionality of multiplatform build pass,
> dedicated server scale and editor GUI. Render improvment of graphics inself 
> comes after. We only need build passed - render not in focus.
>


<p align="center">
  <img src="voodoo-rust/assets/Voodoo Rust Skull Emblem.png" alt="Voodoo Rust logo" width="612" />
</p>

High-performance 3D scene graph, GPU-driven WebGPU renderer, Jolt Physics simulation, cross-platform WebSocket multiplayer, and pure-Rust canvas shader/visual scripting editor — written in idiomatic Rust (crate prefix `voodoo-*`, general project name **Voodoo Rust**) and compiled natively, to the browser via **Emscripten (`wasm32-unknown-emscripten` + `emdawnwebgpu`)**, and adaptable to **Android (Vulkan)**.

> **Bonus Auto-Installer:** Windows users can install Git, Rust 1.85+, VS C++ Build Tools, CMake, Python, Emscripten (`emsdk`), and `JoltPhysics` in one click via `scripts/install_all.bat` (or `./scripts/install_all.sh` on Linux/macOS).

## Built for Game Developers

Voodoo Rust is for developers who want the flexibility of a modern, high-performance game engine without being locked into a single platform or workflow. The goal is to bring the capabilities that matter in larger game projects into an open, Rust-powered engine that can grow with your game.

- **Build for more than one platform:** Develop around one engine codebase with support paths for Windows, Linux, macOS, the web, Android, and iOS. Choose the target that fits your project, from desktop development to browser delivery and mobile deployment.
- **Multiplayer from the ground up:** Create connected experiences with a shared replication protocol, native WebSocket clients, browser WebSocket relay, direct rooms, server-side matchmaking, and a standalone multiplayer server.
- **Real physics when your game needs it:** Integrate Jolt Physics for full rigid-body simulation, while the lightweight built-in kinematic system handles efficient character movement, AABB queries, and trigger-style interactions without requiring a full physics engine.
- **A renderer built with performance in mind:** Use a modern GPU-driven rendering pipeline with features such as advanced shadows, screen-space reflections, clustered lighting, and water rendering. Hardware capabilities guide the renderer's path, allowing it to use more advanced GPU features where available and fall back to simpler rendering paths on less capable devices.
- **Post-processing and visual quality:** Build richer scenes with effects including reflections, bloom, and advanced shadowing, while keeping rendering performance and hardware scalability part of the design.
- **Tools that belong to the engine:** Work with a native editor, visual scripting, shader graphs, and asset workflows instead of treating the engine as only a runtime library.

Voodoo Rust is an actively evolving project. Platform support, rendering features, and editor workflows continue to develop, so check the build guides and examples for the current state of each target before choosing it for production.

---

## Crate Architecture (Single Responsibility)

| Crate               | Responsibility                                                                                                                                                                                                                                                                 |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `voodoo-core`       | Generational IDs (`EntityId`, `SplatId`), flat SoA `TransformPool`, `GaussianSplat` / `SplatInstanceData`, bounding volumes, frustums, `KinematicCustomSystem` (`kinematicCustomSystem` cheap AABB solver), `Scene`                                                            |
| `voodoo-rhi`        | Backend-agnostic GPU handles, `DeviceCaps` (subgroups / MDI), command & pass traits                                                                                                                                                                                            |
| `voodoo-rhi-wgpu`   | Native Vulkan / DX12 / Metal implementation via `wgpu`                                                                                                                                                                                                                         |
| `voodoo-rhi-emdawn` | Emscripten `webgpu.h` C-ABI FFI backend (`--use-port=emdawnwebgpu` + WebGL2/GLES3 fallback)                                                                                                                                                                                    |
| `voodoo-gltf`       | `.glb`/`.gltf` + BVH/GLTF animations, `.obj`, `.ply` (**ASCII / Binary LE & BE** meshes, point clouds & **INRIA 3D Gaussian Splats**), `blocking-volumes-v1` terrain JSON, procedural mesh factory, `morphTo`, `LOD0..3` & `Meshlet64`                                         |
| `voodoo-render`     | RenderGraph DAG, SDSM/CSM+PCSS+Contact Shadows, Hi-Z SSR, Clustered Forward+, Planar Water, GPU Vertex Anim Sets (`Wave`/`Tornado`/`Pulse`/`Flag`/`Morph`), **3D Gaussian Splat renderer** (`SplatPool` zero-alloc radix sort + `SplatPass` / Tier-3 WebGL2 `CompatSplatPass`) |
| `voodoo-physics`    | Jolt Physics C++ `extern "C"` bridge (`build.rs` + deterministic Rust fallback)                                                                                                                                                                                                |
| `voodoo-graph`      | Shader Node Graph (`naga` WGSL) + Visual Script VM (editable per-pin defaults, asset dropdown pickers, branching, 3DGS splat nodes, per-entity Sub-Scripts)                                                                                                                    |
| `voodoo-net`        | Shared replication protocol, native WebSocket transport, and Emscripten browser bridge                                                                                                                                                                                         |
| `voodoo-signaling`  | Standalone `axum` WebSocket room server, packet relay, matchmaking, and WebRTC signaling                                                                                                                                                                                       |
| `voodoo-editor`     | Pure-Rust `egui` canvas viewport, folder-filtered Assets Panel with extension icons, Standalone Sub-Scene & Script Studio, Visual Script/Shader Graph canvas, and Render Debugger                                                                                              |

---

## Examples (`examples/`)

Run any single-source demo natively or compile it to `wasm32-unknown-emscripten`:

```bash
cargo run -p voodoo-editor --example 01_draw_cube
cargo run -p voodoo-editor --example 02_procedural_factory_morph
cargo run -p voodoo-editor --example 03_vertex_anim_sets
cargo run -p voodoo-editor --example 04_glb_animations
cargo run -p voodoo-editor --example 05_ragdoll_physics
cargo run -p voodoo-editor --example 06_visual_script_multiplayer
cargo run -p voodoo-editor --example 10_kinematic_custom_aabb
```

See [`voodoo-rust/examples/README.md`](voodoo-rust/examples/README.md) for descriptions and Emscripten build commands.

---

## Editor Tooling Highlights

- **Assets Panel & Node Picker:** Filter assets by folder and extension (`.png`, `.glb`, `.obj`, `.ply`, `.bvh`, `.json`) with distinct file icons, live metadata previews, and context-filtered asset dropdowns right inside Visual Script string pins.
- **Standalone Sub-Scene & Script Studio:** Edit per-entity child hierarchies, toggle per-object physics collision shapes (**Cube/Box**, **Cylinder**, **Sphere**), and author isolated **Sub-Scripts** (defaulting to `Loaded In Scene`, with `On Tick`, `On Collision`, and the full Visual Script node catalog).

---

## Core Non-Physics AABB Library (`voodoo_core::KinematicCustomSystem`)

`KinematicCustomSystem` (exported as both `KinematicCustomSystem` and `kinematicCustomSystem` on `voodoo_core::Scene::kinematic`) is built directly into **`voodoo-core`** with **zero physics-engine dependencies**.

> **Important:** `kinematicCustomSystem` is **NOT** a real physics engine like **Jolt Physics**, **Ammo.js**, or **Bullet**. It does **not** simulate mass, inertia tensors, angular velocity/torques, elastic impulses, stacking stability, joints/ragdolls, or XPBD softbodies. It provides ultra-cheap geometric AABB `move_and_slide`, stair step-ups (`step_height`), non-blocking `TriggerZone` overlaps, bitmask layer filtering, and slab `raycast_aabb` queries—use `voodoo-physics` (`PhysicsWorld` / `SoftBodyMesh`) whenever you need true rigid-body or softbody dynamics.

---

## Prerequisites

- **Rust toolchain (1.85+ / Edition 2024):** <https://rustup.rs>
- **Optional Jolt Physics C++:** Clone [JoltPhysics](https://github.com/jrouwe/JoltPhysics) and build its static `Jolt` library (instructions below). Without `JOLT_PHYSICS_DIR`, `voodoo-physics` builds cleanly with its built-in deterministic fallback solver.

---

## Supported targets

&nbsp;&nbsp;
&nbsp;&nbsp;

<p align="center">
  <img src="voodoo-rust/assets/icons/linux.webp" alt="Linux" width="64" style="margin-right: 22px;" />
  <span>&nbsp;&nbsp;&nbsp;&nbsp;</span>
  <img src="voodoo-rust/assets/icons/windows.png" alt="Windows" width="64" style="margin-right: 22px;" />
  <span>&nbsp;&nbsp;&nbsp;&nbsp;</span>
  <img src="voodoo-rust/assets/icons/macos.png" alt="macOS" width="64" style="margin-right: 22px;" />
  <span>&nbsp;&nbsp;&nbsp;&nbsp;</span>
  <img src="voodoo-rust/assets/icons/html5.png" alt="HTML5" width="64" style="margin-right: 22px;" />
  <span>&nbsp;&nbsp;&nbsp;&nbsp;</span>
  <img src="voodoo-rust/assets/icons/android.png" alt="iOS" width="64" style="margin-right: 22px;" />
  <span>&nbsp;&nbsp;&nbsp;&nbsp;</span>
  <img src="voodoo-rust/assets/icons/ios.png" alt="iOS" width="64" style="margin-right: 22px;" />
  <span>&nbsp;&nbsp;&nbsp;&nbsp;</span>
  <img src="voodoo-rust/assets/icons/steamdeck.png" alt="Steam Deck" width="64" style="margin-right: 22px;" />
  <span>&nbsp;&nbsp;&nbsp;&nbsp;</span>
  <img src="voodoo-rust/assets/icons/raspberrypi.png" alt="Raspberry Pi" width="64" />
</p>

&nbsp;&nbsp;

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
cargo run -p voodoo-editor --release
cargo run -p voodoo-signaling --release   # Multiplayer server on ws://0.0.0.0:9090/ws
```

### macOS (Metal)

1. Install Xcode Command Line Tools:
   ```bash
   xcode-select --install
   ```
2. Run directly (Metal backend is selected automatically via `wgpu`):
   ```bash
   cargo run -p voodoo-editor --release
   ```
   _(Note: Apple Silicon / Metal supports subgroups on modern macOS; if a feature is unavailable on an older GPU, `voodoo-rhi` drops cleanly to Tier-2 indirect draws.)_

### Windows (DirectX 12 / Vulkan)

1. Install **Visual Studio Build Tools 2022** with the **Desktop development with C++** workload (MSVC + Windows 10/11 SDK).
2. Run in PowerShell or Command Prompt:
   ```powershell
   cargo run -p voodoo-editor --release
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
   cargo build -p voodoo-editor --target wasm32-unknown-emscripten --profile wasm-release
   ```
4. Serve the generated `.html`, `.js`, and `.wasm` from `target/wasm32-unknown-emscripten/wasm-release/` over HTTP/HTTPS (WebGPU requires a secure context or `localhost`):
   ```bash
   python3 -m http.server 8080 --directory target/wasm32-unknown-emscripten/wasm-release
   ```
5. Open in Chrome / Edge 121+ (or Chromium with `#enable-unsafe-webgpu` to test experimental WGSL `subgroups`).

---

## Multiplayer Sessions

The multiplayer server exposes one WebSocket endpoint: `ws://<host>:9090/ws`.
Native Windows, Linux, macOS, Android, Raspberry Pi, and Emscripten clients use
the same JSON replication protocol and server-relayed gameplay packets.

- **Direct Room:** clients connect to the same room name. The server tracks room membership,
  announces joins/leaves, and relays replication packets to the other room members.
- **Matchmaking:** clients submit a queue name, region, and desired room size. The server
  groups compatible clients and returns a generated room assignment.
- **Replication:** position, rotation, transform, scale, animation, material, and impulse
  packets are relayed by the server. The server currently acts as a room/packet relay;
  it is not yet an authoritative physics simulation or anti-cheat authority.
- **Transport security:** the native client currently targets plain `ws://`. For public
  deployment, terminate TLS in a reverse proxy and add native `wss://` support before
  exposing sessions to untrusted networks.

Run the server with `cargo run -p voodoo-signaling --release`. The Linux CI job runs
native integration tests for direct-room packet relay and matchmaking assignment.

## Enabling Full Jolt Physics C++ (`voodoo-physics/jolt-cpp`)

1. Build JoltPhysics static library with `JPH_CROSS_PLATFORM_DETERMINISTIC`:
   ```bash
   git clone https://github.com/jrouwe/JoltPhysics.git
   cmake -S JoltPhysics/Build -B JoltPhysics/Build/out \
     -DCMAKE_BUILD_TYPE=Release \
     -DCROSS_PLATFORM_DETERMINISTIC=ON \
     -DENABLE_ALL_WARNINGS=OFF
   cmake --build JoltPhysics/Build/out -j
   ```
   _(For Emscripten web builds, configure CMake with `emcmake cmake ...` so `libJolt.a` targets `wasm32`.)_
2. Point `JOLT_PHYSICS_DIR` to `JoltPhysics` and pass `--features voodoo-physics/jolt-cpp`:
   ```bash
   export JOLT_PHYSICS_DIR=/absolute/path/to/JoltPhysics
   cargo run -p voodoo-editor --release --features voodoo-physics/jolt-cpp
   ```

---

## Porting to Android (Vulkan) — Built-in

`voodoo-editor` includes native Android support via `crates/voodoo-editor/src/platform/android.rs` (`android_main` using `winit` `android-game-activity`), `cdylib` output, and mobile touch-to-`egui` + two-finger camera orbit handling:

1. **GPU Backend (`voodoo-rhi-wgpu`):** Runs directly on Android **Vulkan**, using subgroups and `MULTI_DRAW_INDIRECT` on Adreno 6xx/7xx and Mali-G7x+ GPUs with automatic Tier-2 fallback.
2. **Jolt Physics (`voodoo-physics`):** `build.rs` + `cpp/joltc_bridge.cpp` compile with Android NDK `clang++`.
3. **Build `.so` for Android Studio / Gradle (`GameActivity`):**
   ```bash
   rustup target add aarch64-linux-android
   cargo install cargo-ndk
   cargo ndk -t arm64-v8a -o ./android/app/src/main/jniLibs build -p voodoo-editor --release
   ```

---

## Porting to iOS (Metal) — Built-in `staticlib` + `XCFramework`

iOS support is included via `staticlib` (`libvoodoo_editor.a`), `crates/voodoo-editor/src/platform/ios.rs` (`voodoo_ios_main`), and ready-to-link Xcode files under `ios/` (`VoodooHost.h`, `main.swift`, `Info.plist`, `build_ios.sh`):

1. **GPU Backend (`voodoo-rhi-wgpu`):** `wgpu` uses **Metal** natively on iOS (`aarch64-apple-ios` / `aarch64-apple-ios-sim`). Metal does not expose Vulkan-style `MULTI_DRAW_INDIRECT_COUNT`, so `voodoo-rhi` automatically selects **Tier-2 Standard Indirect** while preserving all SDSM/CSM, PCSS, Contact Shadows, Hi-Z SSR, and Clustered Forward+ passes.
2. **Jolt Physics (`voodoo-physics`):** Build `libJolt.a` with `-DCMAKE_SYSTEM_NAME=iOS` and link with Xcode's `clang++`.
3. **Build `VoodooEditor.xcframework` on macOS:**
   ```bash
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
   chmod +x ios/build_ios.sh
   ./ios/build_ios.sh
   ```
   Drag `ios/out/VoodooEditor.xcframework`, `ios/main.swift`, and `ios/Info.plist` into an Xcode iOS App target, set `ios/VoodooHost.h` as the Objective-C Bridging Header, and link `Metal.framework`, `QuartzCore.framework`, and `UIKit.framework`. (For WebRTC multiplayer on iOS/Android native, implement `voodoo-net`'s `NetTransport` trait over `str0m` or `webrtc-rs`.)

---

## Porting to Raspberry Pi (ARM64 Pi 4/5 & ARMv7 Pi 3/Zero 2 W)

The single codebase builds natively or cross-compiled for **Raspberry Pi OS (Bookworm/Trixie)** with automatic hardware capability selection:

1. **Pi 5 / Pi 4 (`aarch64-unknown-linux-gnu`):** Runs Mesa **V3DV Vulkan 1.2** (`RenderTier::Tier2StandardIndirect`), or drops cleanly to **OpenGL ES 3.0** (`RenderTier::Tier3DirectCompat`) when compute shaders or storage buffers are unavailable.
2. **Pi 3 / Zero 2 W (`armv7-unknown-linux-gnueabihf`):** Runs **Tier-3 Direct Compat** via Mesa VC4 / OpenGL ES.
3. **Install dependencies on Raspberry Pi OS:**
   ```bash
   sudo apt install -y build-essential pkg-config cmake libvulkan-dev mesa-vulkan-drivers \
     libegl1-mesa-dev libgles2-mesa-dev libx11-dev libxkbcommon-dev libwayland-dev
   chmod +x targets/raspberry-pi/build_rpi.sh
   ./targets/raspberry-pi/build_rpi.sh pi5-arm64
   ```

---

## Android TV (Native Leanback + Automatic WebGL 2.0 Fallback)

Android TV streaming sticks and smart TVs often ship older WebViews without WebGPU (`navigator.gpu`) or GPUs without full Vulkan 1.2 compute/SSBO support. **One single source** covers both paths via `RenderTier::Tier3DirectCompat`:

1. **Android TV Browser / WebView (WebGL 2.0 Fallback):**
   `voodoo-rhi-emdawn` probes `navigator.gpu` at runtime (or `?renderer=webgl2`). When WebGPU is absent or adapter creation fails, it seamlessly initializes an **Emscripten WebGL 2.0 / GLES 3.00** context, transpiles WGSL shaders via `naga::back::glsl`, and executes `CompatForwardPass` (CPU frustum cull, PBR lighting, vertex anim sets, ortho spritesheet, AgX tonemap) plus `egui` overlay.
   ```bash
   ./targets/android-tv/build_android_tv.sh webgl2
   ```
2. **Android TV Native APK (Vulkan -> OpenGL ES 3.0 Fallback):**
   `WgpuRhiDevice` probes `Backends::PRIMARY | Backends::GL` so boxes without Vulkan fall back to OpenGL ES 3.0 automatically, paired with Leanback manifest (`targets/android-tv/AndroidManifest.leanback.xml`) and D-Pad remote mapping (`Arrow` keys + `Enter/Select` + `Escape/Back`).
   ```bash
   ./targets/android-tv/build_android_tv.sh native
   ```

---

## Alternative OS Targets (FreeBSD, SteamOS/Gamescope, OpenBSD, Haiku)

See [`targets/alternative-os/README.md`](targets/alternative-os/README.md) for package setup and launch flags covering **FreeBSD 14+ (`x86_64-unknown-freebsd`)**, **SteamOS / Bazzite handhelds (`gamescope`)**, **OpenBSD 7.6+**, and **Haiku OS**.

## Interest feature : Stanford PLY & 3D Gaussian Splats (`3DGS`)

`voodoo-gltf`, `voodoo-render`, `voodoo-graph`, and `voodoo-editor` provide full end-to-end support for `.ply` files:

- **Decoder (`voodoo_gltf::ply`):** Parses **ASCII**, **binary little-endian**, and **binary big-endian** `.ply` headers & payloads, supporting polygon fan triangulation, custom extra vertex attributes, point clouds, and **INRIA 3D Gaussian Splats (`f_dc_0..2`, `opacity`, `scale_0..2`, `rot_0..3`)** alongside real-time header metadata inspection (`inspect_ply_summary`).
- **Dual-Tier Splat Renderer (`voodoo_render::splat_pool` & `passes::splats`):** Uses zero-allocation frame scratch buffers and a 2-pass 11+11-bit LSB CPU radix sort (`22`-bit depth key) for back-to-front alpha compositing:
  - **Tier 1 & Tier 2 (GPU-Driven):** `SplatPass` (`gaussian_splat.wgsl`) projects 3D covariance matrices via EWA splatting directly from GPU storage buffers (`6` vertices × `visible_count` instances) before `PostFxBloomAgX`.
  - **Tier 3 Compat (WebGL2 / GLES3):** `CompatSplatPass` (`compat_splat.wgsl`) expands quads with inline AgX tonemapping (capped safely at `COMPAT_MAX_SPLATS = 65_536`) without requiring vertex-stage storage buffers.
- **Visual Script & Editor Workflow:**
  - Spawn or inspect `.ply` meshes, point clouds, and `3DGS` captures directly from the **Assets Panel** (`voodoo-rust/assets/README.md`).
  - Use **`Add PLY / Splat (assets/)`**, **`Const PLY Asset`**, or **`Set Splat Scale`** nodes in the Visual Script VM (or pass `.ply` paths directly into **`Add GLB`** / **`Add Mesh`**).
  - Click splat clouds in the 3D viewport to select them, adjust **`Splat Scale`** and **`Opacity`** live in the Hierarchy Inspector, and monitor active splat draws in the **Render Debugger**.

---

## License and Asset Credits

- **Voodoo Rust source code:** Apache-2.0, as declared in the workspace package metadata.
- **Mixamo rigged characters and animations:** Character rigs and animation clips sourced from [Adobe Mixamo](https://www.mixamo.com/) are credited to Mixamo. Their use is subject to Adobe's [Mixamo FAQ](https://helpx.adobe.com/creative-cloud/faq/mixamo-faq.html) and [Mixamo Additional Terms](https://wwwimages2.adobe.com/content/dam/cc/en/legal/servicetou/Mixamo-Addl-Terms-en_US-20210623.pdf). Do not redistribute raw Mixamo assets as standalone stock assets.
- **The Met Gaussian splat PLY dataset:** 3D splat assets are credited to [cfahlgren1's `met-splats-ply` dataset](https://huggingface.co/datasets/cfahlgren1/met-splats-ply), released under **CC0-1.0**. The source page notes that The Metropolitan Museum of Art's images and metadata come from its Open Access program and that the project is not affiliated with or endorsed by The Met.

- Vulkan and the Vulkan logo are registered trademarks of the Khronos Group Inc.