#!/usr/bin/env bash
set -euo pipefail

# Build Voodoo Rust for Raspberry Pi (Pi 5, Pi 4, Pi 3, Zero 2 W)
# Automatically uses Mesa V3DV Vulkan 1.2 (Tier 2 Indirect) on Pi 4/5 or falls back
# to OpenGL ES 3.0 (Tier 3 Compat) on VC4 / headless EGL drivers.

MODE="${1:-pi5-arm64}"
EXAMPLE="${2:-}"

case "$MODE" in
  pi5-arm64|pi4-arm64)
    TARGET="aarch64-unknown-linux-gnu"
    echo "==> Building 64-bit Raspberry Pi 4/5 binary ($TARGET)"
    echo "    Tip: Ensure gcc-aarch64-linux-gnu + ARM64 Mesa/X11/Wayland dev libs are installed when cross-compiling."
    ;;
  pi3-armv7|zero2-armv7)
    TARGET="armv7-unknown-linux-gnueabihf"
    echo "==> Building 32-bit Raspberry Pi 3/Zero2W binary ($TARGET)"
    ;;
  native)
    TARGET=""
    echo "==> Building natively on Raspberry Pi host"
    ;;
  *)
    echo "Usage: $0 [pi5-arm64|pi4-arm64|pi3-armv7|zero2-armv7|native] [optional_example_name]"
    exit 1
    ;;
esac

if [ -n "$TARGET" ]; then
  rustup target add "$TARGET" || true
  TARGET_FLAG=(--target "$TARGET")
else
  TARGET_FLAG=()
fi

if [ -n "$EXAMPLE" ]; then
  cargo build -p voodoo-editor --example "$EXAMPLE" "${TARGET_FLAG[@]}" --release
else
  cargo build -p voodoo-editor "${TARGET_FLAG[@]}" --release
fi

echo "==> Done! On the Raspberry Pi run with Vulkan V3DV or GLES3 fallback:"
echo "    MESA_VK_WSI_PRESENT_MODE=fifo ./voodoo-editor-app"
