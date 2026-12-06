export type DocPageId =
  | 'general'
  | 'install'
  | 'platforms'
  | 'core-api'
  | 'physics'
  | 'scripting'
  | 'networking'
  | 'examples-terrain';

export interface DocPageMeta {
  id: DocPageId;
  index: string;
  label: string;
  shortLabel: string;
  title: string;
  subtitle: string;
}

export interface InstallGuideSection {
  id: string;
  group: 'Base' | 'Desktop' | 'WebAssembly' | 'Mobile & SBC' | 'Optional C++ Physics';
  title: string;
  target: string;
  summary: string;
  steps: string[];
  commands: string;
}

export interface CrateOverviewEntry {
  crateName: string;
  layer: string;
  responsibility: string;
  targetPage: DocPageId;
}

export const DOC_PAGES: DocPageMeta[] = [
  {
    id: 'general',
    index: '01',
    label: 'General Overview',
    shortLabel: 'General',
    title: 'Single-Source Rust WebGPU Engine',
    subtitle:
      'Architecture overview, workspace crate map, capability tiers, and core design boundaries across native, browser WebGPU/WebGL2, mobile, and SBC targets.',
  },
  {
    id: 'install',
    index: '02',
    label: 'Install & Requirements',
    shortLabel: 'Install',
    title: 'Toolchain, SDKs & Dependencies',
    subtitle:
      'Everything required to compile the workspace from source: Rust 1.85+, desktop graphics dev packages, Emscripten emsdk 4.0+, mobile NDK/Xcode, Raspberry Pi libs, and optional JoltPhysics C++.',
  },
  {
    id: 'platforms',
    index: '03',
    label: 'Platform Targets',
    shortLabel: 'Platforms',
    title: '11 Compilation Targets & RHI Tiers',
    subtitle:
      'Build matrix, hardware GPU backends, automatic Tier 1 to Tier 3 degradation, Android TV WebGL 2.0 fallback, and Raspberry Pi / BSD launch profiles.',
  },
  {
    id: 'core-api',
    index: '04',
    label: 'Core, RHI & Render API',
    shortLabel: 'Core API',
    title: 'Scene Graph, RHI, glTF & Forward+ Renderer',
    subtitle:
      'Flat SoA TransformPool, zero-physics kinematicCustomSystem AABB library, RhiDevice tiers, procedural geometry factory, morphTo, blocking-volumes-v1, and VoodooRenderer passes.',
  },
  {
    id: 'physics',
    index: '05',
    label: 'Physics & Softbody',
    shortLabel: 'Physics',
    title: 'Jolt Physics Bridge & XPBD Softbodies',
    subtitle:
      'Full rigid-body dynamics via PhysicsWorld, runtime switchToKinematic and switchToRigidbody transitions, and live vertex-streamed SoftBodyMesh simulation.',
  },
  {
    id: 'scripting',
    index: '06',
    label: 'Visual Scripting & WGSL',
    shortLabel: 'Scripting',
    title: 'Visual Script VM, Assets & ShaderGraph Nodes',
    subtitle:
      'Register bytecode VM, EngineScriptHost APIs, assets/ registry loading, editable PinDefault values, and the complete searchable node catalog.',
  },
  {
    id: 'networking',
    index: '07',
    label: 'Networking & Signaling',
    shortLabel: 'Network',
    title: 'WebRTC Replication & Axum Signaling',
    subtitle:
      'Per-entity NetEmitMask channel toggles (Position, Rotation, Scale, Pos+Rot, VertexAnim, SpriteAnim, Material), dirty delta emission, and WebSocket room relay.',
  },
  {
    id: 'examples-terrain',
    index: '08',
    label: 'Examples & Terrain JSON',
    shortLabel: 'Demos/JSON',
    title: 'Progressive Examples (01–10) & Terrain Inspector',
    subtitle:
      'Run all 10 single-source engine demos natively or in WASM and validate blocking-volumes-v1 terrain heightmap JSON files live.',
  },
];

export const CRATE_OVERVIEW: CrateOverviewEntry[] = [
  {
    crateName: 'voodoo-core',
    layer: 'Core Scene',
    responsibility:
      'Generational IDs, flat SoA TransformPool, CameraState (Perspective/Ortho), non-physics kinematicCustomSystem AABB solver, and VertexAnimParams.',
    targetPage: 'core-api',
  },
  {
    crateName: 'voodoo-rhi',
    layer: 'GPU Trait',
    responsibility:
      'Backend-agnostic GPU resource handles, DeviceCaps detection, and automatic Tier 1 / Tier 2 / Tier 3 pipeline routing.',
    targetPage: 'platforms',
  },
  {
    crateName: 'voodoo-rhi-wgpu',
    layer: 'Native RHI',
    responsibility:
      'Native Vulkan, DirectX 12, Metal, and OpenGL ES 3.0 backend for desktop, Android, iOS, Raspberry Pi, and BSD.',
    targetPage: 'platforms',
  },
  {
    crateName: 'voodoo-rhi-emdawn',
    layer: 'Web RHI',
    responsibility:
      'Emscripten webgpu.h (emdawnwebgpu) implementation with runtime WebGL 2.0 (GLES 3.00 via naga) fallback for Android TV and legacy WebViews.',
    targetPage: 'platforms',
  },
  {
    crateName: 'voodoo-gltf',
    layer: 'Assets & Geo',
    responsibility:
      'glTF 2.0 / .glb loader, 12 procedural shapes, LOD0..LOD3 + 64-tri Meshlets, spatial morphTo projection, and blocking-volumes-v1 JSON.',
    targetPage: 'core-api',
  },
  {
    crateName: 'voodoo-render',
    layer: 'Renderer',
    responsibility:
      'RenderGraph DAG, SDSM/CSM + PCSS + Contact Shadows, Hi-Z SSR, Planar Water, Clustered Forward+, AgX Bloom, and live mesh streaming.',
    targetPage: 'core-api',
  },
  {
    crateName: 'voodoo-physics',
    layer: 'Real Physics',
    responsibility:
      'Jolt Physics C++ bridge (with deterministic fallback), runtime switchToKinematic / switchToRigidbody, and XPBD SoftBodyMesh solver.',
    targetPage: 'physics',
  },
  {
    crateName: 'voodoo-graph',
    layer: 'Scripting',
    responsibility:
      'Unified node canvas with PinDefault values, naga-validated WGSL ShaderGraph, and Visual Script bytecode VM + AssetRegistry.',
    targetPage: 'scripting',
  },
  {
    crateName: 'voodoo-net',
    layer: 'Multiplayer',
    responsibility:
      'WebRTC DataChannel replication protocol, per-entity NetEmitMask channel bitflags, delta tracking, and impulse/transform RPCs.',
    targetPage: 'networking',
  },
  {
    crateName: 'voodoo-signaling',
    layer: 'Relay Server',
    responsibility:
      'Standalone async axum WebSocket server brokering Join, Offer, Answer, and ICE candidates between WebRTC peers.',
    targetPage: 'networking',
  },
  {
    crateName: 'voodoo-editor',
    layer: 'Workbench',
    responsibility:
      'Pure-Rust egui viewport, hierarchy inspector, real-physics mode switcher, node graph editor, and render pass debugger.',
    targetPage: 'examples-terrain',
  },
];

export const WINDOWS_INSTALL_BAT = `@echo off
setlocal enabledelayedexpansion
:: Voodoo Rust (alias: voodoo) - Windows Automatic Dependency Installer (.bat)
:: Usage: install_all.bat [--all | --minimal]

set "MODE=ASK"
if /I "%~1"=="--all" set "MODE=ALL"
if /I "%~1"=="--minimal" set "MODE=MINIMAL"

if "%MODE%"=="ASK" (
    echo   [1] Full Stack (Git, Rust, VS C++ Build Tools, CMake, Python, Emscripten, JoltPhysics)
    echo   [2] Core Desktop Only (Git, Rust 1.85+, VS C++ Build Tools, CMake)
    set /p "CHOICE=Enter 1 or 2 [default 1]: "
    if "!CHOICE!"=="2" ( set "MODE=MINIMAL" ) else ( set "MODE=ALL" )
)

where winget >nul 2>&1 || (echo winget missing & exit /b 1)
where git >nul 2>&1 || winget install --id Git.Git -e --source winget --accept-package-agreements --accept-source-agreements
where cmake >nul 2>&1 || winget install --id Kitware.CMake -e --source winget --accept-package-agreements --accept-source-agreements
where python >nul 2>&1 || winget install --id Python.Python.3.12 -e --source winget --accept-package-agreements --accept-source-agreements

if not exist "%ProgramFiles(x86)%\\Microsoft Visual Studio\\2022\\BuildTools\\VC\\Auxiliary\\Build\\vcvars64.bat" (
    winget install --id Microsoft.VisualStudio.2022.BuildTools -e --source winget --accept-package-agreements --accept-source-agreements --override "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
)

where rustup >nul 2>&1 || winget install --id Rustlang.Rustup -e --source winget --accept-package-agreements --accept-source-agreements
set "PATH=%USERPROFILE%\\.cargo\\bin;%PATH%"
call rustup default stable
call rustup update stable
call rustup target add wasm32-unknown-emscripten aarch64-linux-android

if /I "%MODE%"=="MINIMAL" goto :DONE

if not exist "%USERPROFILE%\\emsdk\\emsdk.bat" git clone https://github.com/emscripten-core/emsdk.git "%USERPROFILE%\\emsdk"
pushd "%USERPROFILE%\\emsdk" && call emsdk.bat install latest && call emsdk.bat activate latest && popd

if not exist "%USERPROFILE%\\JoltPhysics\\Build\\CMakeLists.txt" git clone https://github.com/jrouwe/JoltPhysics.git "%USERPROFILE%\\JoltPhysics"
cmake -S "%USERPROFILE%\\JoltPhysics\\Build" -B "%USERPROFILE%\\JoltPhysics\\Build\\out" -DCMAKE_BUILD_TYPE=Release -DCROSS_PLATFORM_DETERMINISTIC=ON -DENABLE_ALL_WARNINGS=OFF
cmake --build "%USERPROFILE%\\JoltPhysics\\Build\\out" --config Release -j
setx JOLT_PHYSICS_DIR "%USERPROFILE%\\JoltPhysics" >nul

:DONE
echo Done! Open a new terminal and run: cargo run -p voodoo-editor --release
endlocal`;

export const UNIX_INSTALL_SH = `#!/usr/bin/env bash
set -euo pipefail

# Voodoo Rust (alias: voodoo) - Linux / macOS Automatic Dependency Installer
# Usage: ./scripts/install_all.sh [--all | --minimal]

MODE="\${1:---all}"
echo "=== Voodoo Rust (alias: voodoo) - Unix Setup ($MODE) ==="

if [[ "$(uname -s)" == "Linux" ]]; then
  if command -v apt-get >/dev/null 2>&1; then
    sudo apt-get update
    sudo apt-get install -y build-essential pkg-config cmake git curl python3 \\
      libvulkan-dev vulkan-tools libx11-dev libxcursor-dev libxrandr-dev \\
      libxi-dev libxkbcommon-dev libwayland-dev libasound2-dev \\
      libegl1-mesa-dev libgles2-mesa-dev
  elif command -v dnf >/dev/null 2>&1; then
    sudo dnf install -y gcc gcc-c++ cmake pkg-config git curl python3 vulkan-loader-devel \\
      libX11-devel libXcursor-devel libXrandr-devel libXi-devel libxkbcommon-devel wayland-devel
  fi
elif [[ "$(uname -s)" == "Darwin" ]]; then
  xcode-select -p >/dev/null 2>&1 || xcode-select --install || true
  if command -v brew >/dev/null 2>&1; then
    brew install cmake git python3
  fi
fi

if ! command -v rustup >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  source "$HOME/.cargo/env"
fi

rustup default stable
rustup update stable
rustup target add wasm32-unknown-emscripten aarch64-linux-android

if [[ "$MODE" == "--all" ]]; then
  if [[ ! -d "$HOME/emsdk" ]]; then
    git clone https://github.com/emscripten-core/emsdk.git "$HOME/emsdk"
  fi
  (cd "$HOME/emsdk" && ./emsdk install latest && ./emsdk activate latest)

  if [[ ! -d "$HOME/JoltPhysics" ]]; then
    git clone https://github.com/jrouwe/JoltPhysics.git "$HOME/JoltPhysics"
  fi
  cmake -S "$HOME/JoltPhysics/Build" -B "$HOME/JoltPhysics/Build/out" \\
    -DCMAKE_BUILD_TYPE=Release \\
    -DCROSS_PLATFORM_DETERMINISTIC=ON \\
    -DENABLE_ALL_WARNINGS=OFF
  cmake --build "$HOME/JoltPhysics/Build/out" -j

  echo "Export in your shell profile:"
  echo "  export JOLT_PHYSICS_DIR=\\"$HOME/JoltPhysics\\""
  echo "  source \\"$HOME/emsdk/emsdk_env.sh\\""
fi

echo "Setup complete. Run: cargo run -p voodoo-editor --release"`;

export interface AutoInstallMethod {
  os: string;
  filename: string;
  commandAll: string;
  commandMinimal: string;
  sourceCode: string;
  language: string;
  notes: string[];
}

export const AUTOMATIC_INSTALL_METHODS: AutoInstallMethod[] = [
  {
    os: 'Windows 10 / 11',
    filename: 'install_all.bat',
    commandAll: 'scripts\\install_all.bat --all',
    commandMinimal: 'scripts\\install_all.bat --minimal',
    sourceCode: WINDOWS_INSTALL_BAT,
    language: 'batch',
    notes: [
      'Uses winget for silent, unattended native dependency setup.',
      '--all: Full Stack (Git, CMake, Python 3.12, VS 2022 C++ Build Tools, Rust 1.85+, Emscripten SDK, JoltPhysics C++).',
      '--minimal: Core Desktop Only (Git, CMake, VS 2022 C++ Build Tools, Rust 1.85+ without Emscripten or Jolt).',
      'Configures JOLT_PHYSICS_DIR user environment variable automatically.',
    ],
  },
  {
    os: 'Linux (Ubuntu/Debian/Fedora) & macOS',
    filename: 'install_all.sh',
    commandAll: 'chmod +x scripts/install_all.sh && ./scripts/install_all.sh --all',
    commandMinimal: 'chmod +x scripts/install_all.sh && ./scripts/install_all.sh --minimal',
    sourceCode: UNIX_INSTALL_SH,
    language: 'bash',
    notes: [
      'Detects native system package manager (apt-get, dnf, or Homebrew on macOS).',
      'Installs Vulkan headers, X11, Wayland, build-essential, CMake, Python 3.',
      'Installs rustup, Edition 2024 compiler, wasm32-unknown-emscripten target.',
      'Clones and builds emsdk and JoltPhysics C++ library.',
    ],
  },
];

export const INSTALL_GUIDES: InstallGuideSection[] = [
  {
    id: 'rust-toolchain',
    group: 'Base',
    title: 'Rust Toolchain (Required Everywhere)',
    target: 'Edition 2024 · rustc 1.85+',
    summary:
      'All crates target Rust Edition 2024. Install rustup and verify cargo builds release workspace binaries cleanly.',
    steps: [
      'Install rustup from https://rustup.rs and select the stable toolchain.',
      'Update to 1.85+ if an older system Rust package is installed.',
      'Optionally add clippy and rustfmt for local workspace checks.',
    ],
    commands: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup update stable
rustc --version   # Expect 1.85.0 or newer`,
  },
  {
    id: 'linux-deps',
    group: 'Desktop',
    title: 'Linux System Packages (Vulkan, X11, Wayland)',
    target: 'Ubuntu / Debian / Fedora',
    summary:
      'Native wgpu windowing and Vulkan loader headers are required by winit and Jolt CMake compilation.',
    steps: [
      'Install build-essential/gcc-c++, cmake, pkg-config, and libvulkan-dev.',
      'Include X11, xkbcommon, and Wayland development libraries for winit surfaces.',
      'Run the editor or signaling binary directly with cargo run.',
    ],
    commands: `# Ubuntu / Debian
sudo apt update && sudo apt install -y build-essential pkg-config cmake \\
  libvulkan-dev vulkan-tools libx11-dev libxcursor-dev libxrandr-dev \\
  libxi-dev libxkbcommon-dev libwayland-dev libasound2-dev

# Fedora
sudo dnf install -y gcc gcc-c++ cmake pkg-config vulkan-loader-devel \\
  libX11-devel libXcursor-devel libXrandr-devel libXi-devel libxkbcommon-devel wayland-devel`,
  },
  {
    id: 'macos-windows',
    group: 'Desktop',
    title: 'macOS & Windows Toolchains',
    target: 'Metal (Apple Silicon/Intel) & DX12/Vulkan',
    summary:
      'Zero external package managers needed beyond standard platform C/C++ compilers.',
    steps: [
      'macOS: Run xcode-select --install for Clang, Metal frameworks, and linker.',
      'Windows: Install Visual Studio Build Tools 2022 with the Desktop development with C++ workload (MSVC + Windows 10/11 SDK).',
      'wgpu selects Metal on macOS and DirectX 12 / Vulkan automatically on Windows.',
    ],
    commands: `# macOS
xcode-select --install
cargo run -p voodoo-editor --release

# Windows (PowerShell after VS Build Tools 2022)
cargo run -p voodoo-editor --release`,
  },
  {
    id: 'emscripten-web',
    group: 'WebAssembly',
    title: 'Emscripten 4.0+ & WebGPU Port (emdawnwebgpu)',
    target: 'wasm32-unknown-emscripten + WebGL2 fallback',
    summary:
      'Single-source browser builds use Emscripten emsdk 4.0+ for --use-port=emdawnwebgpu and automatic WebGL 2.0 fallback.',
    steps: [
      'Clone emsdk, install and activate version 4.0 or latest, and source emsdk_env.sh in your shell.',
      'Add the wasm32-unknown-emscripten Rust target via rustup.',
      'Serve the wasm-release output directory over HTTP/HTTPS (localhost or TLS required for navigator.gpu).',
    ],
    commands: `git clone https://github.com/emscripten-core/emsdk.git
cd emsdk && ./emsdk install latest && ./emsdk activate latest
source ./emsdk_env.sh
rustup target add wasm32-unknown-emscripten
cargo build -p voodoo-editor --target wasm32-unknown-emscripten --profile wasm-release`,
  },
  {
    id: 'mobile-sbc',
    group: 'Mobile & SBC',
    title: 'Android NDK, iOS Xcode, Raspberry Pi & BSD',
    target: 'ARM64 / ARMv7 / x86_64',
    summary:
      'Cross-compile or build on-device using cargo-ndk, Xcode XCFramework scripts, or Mesa V3DV/GLES3 packages.',
    steps: [
      'Android: Install Android NDK r26+, cargo-ndk, and aarch64-linux-android target.',
      'iOS: Add aarch64-apple-ios targets on macOS and run ios/build_ios.sh.',
      'Raspberry Pi OS (Bookworm/Trixie): Install libvulkan-dev, mesa-vulkan-drivers, libegl1-mesa-dev, and libgles2-mesa-dev.',
      'FreeBSD / OpenBSD: Install rust, cmake, pkgconf, mesa-dri, and vulkan-loader.',
    ],
    commands: `# Android
rustup target add aarch64-linux-android && cargo install cargo-ndk

# iOS (macOS host)
rustup target add aarch64-apple-ios aarch64-apple-ios-sim

# Raspberry Pi OS
sudo apt install -y build-essential pkg-config cmake libvulkan-dev mesa-vulkan-drivers \\
  libegl1-mesa-dev libgles2-mesa-dev libx11-dev libxkbcommon-dev libwayland-dev

# FreeBSD
pkg install rust cmake pkgconf vulkan-loader mesa-dri wayland libxkbcommon libX11`,
  },
  {
    id: 'jolt-cpp',
    group: 'Optional C++ Physics',
    title: 'Optional Full JoltPhysics C++ Static Library',
    target: 'Feature: voodoo-physics/jolt-cpp',
    summary:
      'Without JOLT_PHYSICS_DIR, voodoo-physics uses its built-in deterministic Rust solver cleanly. Set JOLT_PHYSICS_DIR to link the real JoltPhysics C++ engine.',
    steps: [
      'Clone jrouwe/JoltPhysics and configure CMake with -DCROSS_PLATFORM_DETERMINISTIC=ON.',
      'For WebAssembly, configure CMake using emcmake cmake so libJolt.a targets wasm32.',
      'Export JOLT_PHYSICS_DIR and pass --features voodoo-physics/jolt-cpp to cargo.',
    ],
    commands: `git clone https://github.com/jrouwe/JoltPhysics.git
cmake -S JoltPhysics/Build -B JoltPhysics/Build/out \\
  -DCMAKE_BUILD_TYPE=Release \\
  -DCROSS_PLATFORM_DETERMINISTIC=ON \\
  -DENABLE_ALL_WARNINGS=OFF
cmake --build JoltPhysics/Build/out -j

export JOLT_PHYSICS_DIR=/absolute/path/to/JoltPhysics
cargo run -p voodoo-editor --release --features voodoo-physics/jolt-cpp`,
  },
];

export const RHI_TIER_MATRIX = [
  {
    tier: 'Tier 1 · Subgroup + MDI',
    backends: 'Vulkan 1.2+, DX12, Metal (modern), Experimental WebGPU Subgroups',
    cullPath: 'Compute Frustum + Hi-Z + subgroupBallot/subgroupExclusiveAdd + multi_draw_indirect_count',
    targets: 'Desktop GPUs, Steam Deck (RADV), Flagship Android Vulkan',
  },
  {
    tier: 'Tier 2 · Standard Indirect',
    backends: 'WebGPU Core, Metal iOS, Mesa V3DV (Raspberry Pi 4/5)',
    cullPath: 'Compute Frustum + Hi-Z + atomicAdd stream compaction + draw_indexed_indirect',
    targets: 'Chrome/Edge WebGPU, iPhone/iPad Metal, Raspberry Pi 4 & 5, FreeBSD',
  },
  {
    tier: 'Tier 3 · Direct Compat',
    backends: 'WebGL 2.0 (GLES 3.00 via naga), OpenGL ES 3.0, Mesa VC4',
    cullPath: 'CPU Frustum Cull + Direct UBO/Sampler CompatForwardPass (Zero Compute/SSBO)',
    targets: 'Android TV WebViews/Sticks, Raspberry Pi 3/Zero 2 W, Legacy Browsers, OpenBSD',
  },
];

export const NETWORK_SIGNALS = [
  { packet: 'Join { room, peer_id }', channel: 'WebSocket Signaling', payload: 'Registers peer inside axum room relay & broadcasts peer list' },
  { packet: 'Offer / Answer { sdp }', channel: 'WebSocket Signaling', payload: 'Exchanges WebRTC SDP session descriptions between peers' },
  { packet: 'IceCandidate { candidate }', channel: 'WebSocket Signaling', payload: 'Relays Trickle ICE network candidates over ws://...:9090/ws' },
  { packet: 'TransformSnapshot / Position / Rotation / Scale', channel: 'WebRTC DataChannel', payload: 'Per-entity NetEmitMask delta replication at configured emit_hz' },
  { packet: 'VertexAnimSync / SpriteAnimSync / MaterialSync', channel: 'WebRTC DataChannel', payload: 'Separate opt-in state channels for GPU anim, 2D sprite frames & PBR material changes' },
  { packet: 'ApplyImpulseRpc', channel: 'WebRTC DataChannel', payload: 'Targeted physics impulse or script event invocation across connected peers' },
];
