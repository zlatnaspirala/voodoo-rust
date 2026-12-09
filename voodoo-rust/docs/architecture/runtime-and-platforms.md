# Runtime and platform contracts

## Runtime ownership and frame order

`voodoo-editor` currently owns the application lifecycle. `VoodooEditorApp` is
the composition root; it owns the scene, `PhysicsWorld`, `NetworkSession`,
script VMs, renderer, and editor UI. `RhiDevice` is owned by the platform
runner and borrowed for setup, each frame, and GPU resource changes. The
renderer owns render resources and records scene passes, but does not own the
application clock or simulation schedule.

The authoritative frame entry point is
`VoodooEditorApp::update_and_render` in
`crates/voodoo-editor/src/app.rs`. Its current order is:

1. Read pointer state from `egui::RawInput`, advance scene time, poll package
   and server processes, then invoke optional CPU and GPU hooks.
2. Sample imported animations.
3. Advance physics and sync dynamic transforms; poll network packets and apply
   replicated state.
4. Build egui input/output and process editor interactions. Visual scripts,
   UI scripts, and entity sub-scripts execute in this update path; script
   operations may change scene, physics, assets, and renderer resources.
5. Recompute scene transforms, emit changed network channels, and apply pending
   project/editor actions (including project load and terrain spawn).
6. Acquire the surface, create one command encoder, render the 3D scene, update
   and render egui on the same encoder, then submit and present.

This is the current contract, including its ordering quirks: physics runs
before scripts in the frame, while transform propagation occurs later. A
script's physics changes therefore generally affect the next physics step.
Changing this ordering should be an explicit runtime behavior change.

## Physics selection and guarantees

Physics selection is compile-time. Enabling `voodoo-physics/jolt-cpp` selects
Jolt and requires `JOLT_PHYSICS_DIR` plus a target-compatible Jolt library.
Without the feature, `PhysicsWorld` uses the deterministic fallback. Call
`PhysicsWorld::backend()` and `PhysicsWorld::capabilities()` to inspect the
compiled implementation. The fallback is intended for simple demos and
vertical support sampling; it does not provide general rigid-body collision
or collision events. XPBD `SoftBodyMesh` is separate and available in either
configuration. Joints/ragdolls are not advertised by these capabilities.

## Platform support evidence

| Target | CI evidence | Support statement |
|---|---|---|
| Windows, Linux, macOS desktop | Release editor and signaling builds; signaling tests on Linux | Build checked; GPU behavior depends on local driver/backend. |
| Android ARM64 | `cargo-ndk` release build | Cross-build checked; no device/GPU runtime test. |
| Android TV ARM64 and x86_64 | `cargo-ndk` release builds | Cross-build checked; no TV/WebView runtime test. |
| Web / Emscripten | Emscripten editor build | Compile checked; browser WebGPU/WebGL2 runtime behavior is not exercised by CI. |
| Raspberry Pi ARM64 | Linux ARM64 cross-build | Compile checked; no Raspberry Pi hardware or Mesa driver test. Pi 3/Zero 2 ARMv7 is documented by a build script but is not in CI. |
| Steam Deck / SteamOS | Same Linux desktop build | Linux build path only; no Deck hardware, Gamescope, controller, or HDR test. |

These are build-support claims, not certification of GPU features. Runtime
render tier is selected from `DeviceCaps`; actual tier should be captured in
device testing before making a hardware-specific performance claim.

## Unsafe and FFI ownership

- `RhiDevice` is thread-affine by default. It intentionally has no `Send` or
  `Sync` supertraits; backends must not claim cross-thread safety merely to
  satisfy the abstraction.
- `PhysicsWorld` is not marked `Send` or `Sync`. The Jolt pointer is owned by
  the world and destroyed on drop. Do not move or share the world across
  threads unless the bridge is given an explicit synchronization contract.
- Emscripten callbacks receive the `EmState` pointer created by
  `Box::into_raw`. The state is intentionally retained for the lifetime of
  the non-returning Emscripten main loop. Callbacks execute on that loop's
  thread and must not be invoked concurrently or after loop teardown. If a
  stoppable loop is added, callback deregistration and `Box::from_raw` must be
  added together.
- Emscripten networking passes Rust-owned strings/byte slices to C only for
  the duration of each call. The shim must copy data it retains. Poll output
  writes at most the supplied capacity; a negative result reports an oversized
  queued packet.
- The Emscripten RHI command encoder contains a raw context pointer. Keep the
  device alive until all encoders created by it have been submitted or
  discarded. This is an API lifetime constraint not currently encoded in the
  `RhiCommandEncoder` type.
