#!/usr/bin/env bash
set -euo pipefail

# Builds BOTH Android TV targets from the single Rust codebase:
#   1) Native Android TV APK native libraries (Vulkan auto-fallback to OpenGL ES 3.0 Tier-3)
#   2) Web / Android TV WebView WASM bundle (WebGPU auto-fallback to WebGL 2.0 Tier-3)

MODE="${1:-all}"

if [ "$MODE" = "native" ] || [ "$MODE" = "all" ]; then
  echo "==> Building Android TV native .so (arm64-v8a + armeabi-v7a for older TV sticks)..."
  rustup target add aarch64-linux-android armv7-linux-androideabi || true
  cargo ndk -t arm64-v8a -t armeabi-v7a -o ./android/app/src/main/jniLibs build -p voodoo-editor --release
fi

if [ "$MODE" = "webgl2" ] || [ "$MODE" = "all" ]; then
  echo "==> Building Emscripten WebGPU + WebGL 2.0 dual-fallback bundle for Android TV browsers..."
  rustup target add wasm32-unknown-emscripten || true
  cargo build -p voodoo-editor --target wasm32-unknown-emscripten --profile wasm-release
  echo "==> Test desktop WebGL 2.0 fallback immediately via: http://localhost:8080/voodoo-editor.html?renderer=webgl2"
fi
