#!/usr/bin/env bash
set -euo pipefail

# Voodoo Rust (alias: voodoo) - Linux / macOS Automatic Dependency Installer
# Usage: ./scripts/install_all.sh [--all | --minimal]

MODE="${1:---all}"

echo "=== Voodoo Rust (alias: voodoo) - Unix Setup ($MODE) ==="

if [[ "$(uname -s)" == "Linux" ]]; then
  if command -v apt-get >/dev/null 2>&1; then
    sudo apt-get update
    sudo apt-get install -y build-essential pkg-config cmake git curl python3 \
      libvulkan-dev vulkan-tools libx11-dev libxcursor-dev libxrandr-dev \
      libxi-dev libxkbcommon-dev libwayland-dev libasound2-dev \
      libegl1-mesa-dev libgles2-mesa-dev
  elif command -v dnf >/dev/null 2>&1; then
    sudo dnf install -y gcc gcc-c++ cmake pkg-config git curl python3 vulkan-loader-devel \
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
  # shellcheck disable=SC1091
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
  cmake -S "$HOME/JoltPhysics/Build" -B "$HOME/JoltPhysics/Build/out" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCROSS_PLATFORM_DETERMINISTIC=ON \
    -DENABLE_ALL_WARNINGS=OFF
  cmake --build "$HOME/JoltPhysics/Build/out" -j

  echo "Export in your shell profile:"
  echo "  export JOLT_PHYSICS_DIR=\"$HOME/JoltPhysics\""
  echo "  source \"$HOME/emsdk/emsdk_env.sh\""
fi

echo "Setup complete. Run: cargo run -p voodoo-editor --release"
