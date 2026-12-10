# Alternative OS Build Targets

One single-source Rust engine compiled across **BSD, Handheld Linux Gaming OS, and Experimental POSIX Targets**.

## 1. FreeBSD 14+ (`x86_64-unknown-freebsd` — Vulkan / Wayland / X11)
FreeBSD has full Tier-1 / Tier-2 support through Mesa ANV/RADV Vulkan, NVIDIA FreeBSD Vulkan, and OpenGL fallback.
```sh
pkg install rust cmake pkgconf vulkan-loader mesa-dri wayland libxkbcommon libX11
rustup target add x86_64-unknown-freebsd
cargo build -p voodoo-editor --release
```

## 2. SteamOS / Bazzite / HoloISO (Steam Deck Handheld & Gamescope)
Runs Vulkan (`RADV`) in Tier-1 Subgroups + MDI or fullscreen microcompositor HDR via Valve Gamescope with Gamepad/D-Pad arrow navigation.
```sh
cargo build -p voodoo-editor --release
gamescope -W 1280 -H 800 -f -r 60 -- ./target/release/voodoo-editor-app
```

## 3. OpenBSD 7.6+ (`x86_64-unknown-openbsd` — Xenocara X11 + Mesa)
Uses `wgpu` Vulkan or automatic `Tier3DirectCompat` GLES fallback on laptops and workstations.
```sh
pkg_add rust cmake pkgconf mesa vulkan-loader
cargo build -p voodoo-editor --release
```

## 4. Haiku OS (`x86_64-unknown-haiku` — Experimental Tier-3 Compat / Software Mesa)
Haiku runs Mesa software Vulkan (`lavapipe`) or OpenGL compat layers natively mapped through our `RenderTier::Tier3DirectCompat` pipeline without requiring compute shaders or subgroups.
```sh
pkgman install rust_bin cmake mesa_devel vulkan_devel
cargo build -p voodoo-editor --release
```
