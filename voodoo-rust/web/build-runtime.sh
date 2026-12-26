#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo_features=(--features web-runtime)
worker_enabled="${VOODOO_WEB_PHYSICS_WORKER:-0}"
if [[ "$worker_enabled" == "1" && "${VOODOO_WEB_JOLT:-0}" != "1" ]]; then
  echo "VOODOO_WEB_PHYSICS_WORKER=1 requires VOODOO_WEB_JOLT=1." >&2
  exit 1
fi
if [[ "$worker_enabled" == "1" ]]; then
  : "${JOLT_PHYSICS_DIR:?VOODOO_WEB_PHYSICS_WORKER=1 requires JOLT_PHYSICS_DIR}"
  archive_root="${JOLT_WASM_LIBRARY_DIR:-$JOLT_PHYSICS_DIR/Build/WASM_Distribution}"
  jolt_archive="$(find "$archive_root" -type f -name libJolt.a -print -quit 2>/dev/null || true)"
  if [[ -z "$jolt_archive" ]]; then
    echo "Jolt WebAssembly libJolt.a was not found under $archive_root. Build it with web/build-jolt-wasm.ps1 first." >&2
    exit 1
  fi
  export JOLT_WASM_LIBRARY_DIR="$(dirname "$jolt_archive")"
  cargo_features=(--features web-runtime,web-physics-worker)
  echo "[WebPhysics] Building with worker-owned Jolt physics from $jolt_archive."
elif [[ "${VOODOO_WEB_JOLT:-0}" == "1" ]]; then
  : "${JOLT_PHYSICS_DIR:?VOODOO_WEB_JOLT=1 requires JOLT_PHYSICS_DIR to point to the JoltPhysics source root}"
  cargo_features=(--features web-runtime,voodoo-physics/jolt-cpp)
  echo "[WebPhysics] Building with Jolt WebAssembly backend."
else
  echo "[WebPhysics] Building with deterministic fallback. Set VOODOO_WEB_JOLT=1 to enable Jolt."
fi
cargo build -p voodoo-runtime --bin voodoo-runtime-web --profile wasm-release \
  --target wasm32-unknown-emscripten --target-dir target/web-runtime \
  --config .cargo/config-web-runtime.toml "${cargo_features[@]}"
stage="packages/web"
mkdir -p "$stage"
find target/web-runtime/wasm32-unknown-emscripten/wasm-release -maxdepth 1 -type f \
  \( -name 'voodoo-runtime-web.js' -o -name 'voodoo_runtime_web.wasm' -o -name 'voodoo_runtime_web.data' \) \
  -exec cp {} "$stage/" \;
cp web/video-bridge.js "$stage/video-bridge.js"
sed 's|{{{ SCRIPT }}}|<script src="./voodoo-runtime-web.js"></script>|' web/shell-runtime.html > "$stage/shell.html"
cp web/.htaccess "$stage/.htaccess"
mkdir -p "$stage/physics-worker"
cp web/physics-worker/protocol.mjs "$stage/physics-worker/"
cp web/physics-worker/host.mjs "$stage/physics-worker/"
cp web/physics-worker/bridge.mjs "$stage/physics-worker/"
if [[ "$worker_enabled" == "1" ]]; then
  if [[ "${VOODOO_WEB_JOLT:-0}" != "1" ]]; then
    echo "VOODOO_WEB_PHYSICS_WORKER=1 requires VOODOO_WEB_JOLT=1." >&2
    exit 1
  fi
  web/build-physics-worker.sh
  cp web/physics-worker/worker.mjs "$stage/physics-worker/"
  cp web/physics-worker/smoke-test.html "$stage/physics-worker/"
  cp web/physics-worker/jolt-physics-worker.mjs "$stage/physics-worker/"
  cp web/physics-worker/jolt-physics-worker.wasm "$stage/physics-worker/"
fi
