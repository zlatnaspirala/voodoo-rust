#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="$ROOT_DIR/ios/out"
mkdir -p "$OUT_DIR"

echo "Building liblord_editor.a for iOS Device (aarch64-apple-ios)..."
cargo build --manifest-path "$ROOT_DIR/Cargo.toml" \
  -p lord-editor --target aarch64-apple-ios --release

echo "Building liblord_editor.a for iOS Simulator (aarch64-apple-ios-sim)..."
cargo build --manifest-path "$ROOT_DIR/Cargo.toml" \
  -p lord-editor --target aarch64-apple-ios-sim --release

rm -rf "$OUT_DIR/LordEditor.xcframework"
xcodebuild -create-xcframework \
  -library "$ROOT_DIR/target/aarch64-apple-ios/release/liblord_editor.a" \
  -headers "$ROOT_DIR/ios" \
  -library "$ROOT_DIR/target/aarch64-apple-ios-sim/release/liblord_editor.a" \
  -headers "$ROOT_DIR/ios" \
  -output "$OUT_DIR/LordEditor.xcframework"

echo "Generated $OUT_DIR/LordEditor.xcframework"
