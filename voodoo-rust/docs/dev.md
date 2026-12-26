
My proposed implementation order
1

Browser input — first priority

Fix the shared Emscripten input bridge. Check callback registration results instead of silently ignoring them. Make canvas/document event targeting reliable, handle pointer capture and focus, and keep editor UI events separate from camera controls.
- Editor: click, select, drag, gizmos, scroll, keyboard.
- Runtime: mouse-look/orbit, wheel zoom, keyboard movement.
- No gizmos or editor dependencies in runtime.
2

Visual Script startup VM

The packaged project already contains script_graph and script_variables, but the standalone runtime currently doesn't execute them. We need to initialize the VM, compile the saved graph, and dispatch the startup event.

This should bring back your dynamically created ground, sphere and cube.
3

Real material and texture restoration

I found a concrete gap: the runtime currently creates materials from basic color, metallic and roughness values, but doesn't restore the saved texture set or resolve material_asset paths.

We'll implement asset resolution and texture upload, keeping the editor and runtime material definitions compatible.
4

Graphics quality and resolution
- Verify why FXAA isn't visibly working.
- Check WebGPU versus WebGL2 capability selection.
- Improve browser pixel-ratio and canvas resolution handling.
- Restore texture filtering and mipmaps.
- Tune shadows, reflections and post-processing without making the frame loop unnecessarily expensive.
One important graphics decision
I don't want to force MSAA everywhere. The best solution is capability-based:
- Use MSAA when the selected backend and render pipeline support it.
- Otherwise use FXAA or another appropriate post-process fallback.
- Avoid rendering at unnecessarily high resolution on weaker devices.


---

## Required engineering workflow: small, covered milestones

Every non-trivial fix must have a task card in this file before implementation. Keep it short, but include:

1. **Problem and baseline** — exact symptom and the last known-good behavior.
2. **Scope** — files/interfaces allowed to change, and explicit non-goals.
3. **Hypothesis** — the suspected cause and what evidence supports it.
4. **Implementation steps** — small, ordered changes; one concern per commit where practical.
5. **Acceptance checks** — exact build/runtime checks the user can perform.
6. **Regression checks** — adjacent platforms/features that must remain working.
7. **Result** — commit SHA, test status, and any remaining limitation.

Rules:
- Never call a change fixed merely because it compiles. Separate **compiled**, **locally tested**, and **user verified**.
- Prefer the smallest reversible experiment. Do not bundle unrelated fixes.
- Before changing an FFI/shared interface, verify the upstream ABI and every field's size, alignment, and offset. Add compile-time layout assertions where practical.
- Preserve a known-good baseline. Do not remove or stub a working subsystem to make a target build pass without explicit approval.
- For target separation, record which capabilities worked before separation and require parity tests after the split.
- Keep a regression ledger: when a test causes a crash, blank/blue screen, or other severe regression, record the rejected approach and the safeguard that prevents repeating it.
- Work on `dev`; do not merge to `main` unless explicitly requested.

## Regression ledger

### Web runtime mouse-look test 1 — rejected

- **Symptom:** the next Web runtime test produced a blue screen; the user reverted commit `0334aa54`.
- **Rejected approach:** extending the Rust Emscripten mouse-event struct and consuming `movementX/Y` without first matching the complete C ABI. The attempt added fields but retained 32-bit integers for the four C `bool` modifier fields, so subsequent field offsets were still wrong. It was not ABI-safe.
- **Safeguard:** mirror the exact upstream `EmscriptenMouseEvent` layout, including 1-byte modifier booleans, all coordinate fields, and padding. Assert important offsets and total size at compile time. Verify the nested wheel-event layout too.
- **Do not repeat:** never infer FFI layout from field names or add only the fields currently used. Verify the complete struct before dereferencing it.

### Physics is a known-good runtime capability

- Physics worked in the first test before target-dependency separation.
- Treat that result as the regression baseline. Do not describe physics as intentionally unavailable in the Web runtime and do not replace working physics operations with warning-only stubs.
- Any target-separation change affecting physics must include a Web runtime physics parity check against the original working test.

## Active task card: Web FPS mouse-look — test 2

**Status:** implemented on `dev`; awaiting a Web build and user runtime test. Test 1 was reverted.

**Problem:** the standalone Web runtime's FPS camera does not rotate with mouse movement.

**Baseline:** preserve the current reverted `dev` implementation, the working editor mouse input, keyboard movement, and the pre-separation physics behavior.

**Finding confirmed:** the Rust `RuntimeMouseEvent` did not match Emscripten's C ABI. It used 32-bit `c_int` values for four C `bool` modifier fields, shifting all following fields. The upstream header defines those modifiers as one-byte `bool` fields and includes canvas coordinates plus padding. Reference: https://emscripten.org/docs/api_reference/html5.h. Test 2 corrects the complete layout before relying on relative movement.

**Scope:**
- Change only the standalone runtime's Emscripten input declarations/handlers, plus this task documentation.
- Do not change editor input, renderer, physics, project loading, or dependency/target configuration.
- Keep the existing canvas pointer focus/capture behavior.

**Implementation steps:**
1. Match the complete upstream Emscripten mouse-event struct exactly: 1-byte modifier flags, 16-bit button fields, 32-bit coordinates/deltas, deprecated canvas coordinates, and padding.
2. Add compile-time checks for struct size and critical field offsets; confirm the wheel event starts its delta fields at the correct aligned offset.
3. Use valid relative mouse deltas when available; fall back to client-coordinate deltas for ordinary pointer movement.
4. Keep FPS look active in FPS mode and preserve button-drag look in free-fly mode.
5. Check callback registration results and avoid unrelated input or runtime changes.

**Acceptance checks for the user:**
- Web runtime loads without a blue/blank screen.
- FPS mouse-look rotates horizontally and vertically.
- Movement remains responsive near canvas edges while the pointer is captured.
- Free-fly drag-look, wheel movement, and keyboard movement still work.
- Editor mouse selection/gizmos remain unchanged.
- Re-test the previously working physics scene/interaction; no physics code is changed in this task.

**Result:** implementation commit `42561496571ee6575bcea8cbb9f87f4325c2e4e0`. Compile-time assertions cover the 64-byte mouse-event size, critical field offsets, and wheel delta offset. GitHub reports no CI run for this commit. Build and browser runtime verification are still pending; do not mark this task complete until the user confirms the test.


## Active task card: HTML5 PBR texture restoration

**Status:** implementation committed on `dev`; automated workflow queued; Web build and browser verification pending.

**Problem:** the standalone HTML5 runtime renders scene geometry and material factors, but surfaces assigned texture maps appear with flat/default colors. The editor's material texture workflow works through a shared atlas.

**Baseline:**
- Preserve the working Web runtime startup, camera/mouse-look, scene geometry, visual-script behavior, material color factors, and physics behavior.
- Native/editor material rendering is the reference implementation.
- The Web Emscripten build already preloads `assets/` at `/assets` and the staged project JSON at `/projects`; do not change packaging unless a targeted test proves it is incomplete.

**Finding confirmed:**
- `voodoo-runtime/src/bin/web.rs::load_project` restores only base color, metallic, roughness, and emissive factors from `SavedMaterial`.
- It does not read `SavedMaterial.textures`, resolve `SavedMeshSlot.material_asset` / entity `material_asset`, decode referenced images, or call the renderer's material-atlas upload path.
- The editor already builds `AtlasImage` values, calls `build_texture_atlas`, and uploads through `VoodooRenderer::upload_material_texture_atlas`.
- The Web package config preloads `assets@/assets` and `projects@/projects`; runtime visual-script asset loading already reads from `/assets`.
- The runtime crate currently has no direct image-decoding dependency. Add only the decoder formats supported by the editor's current texture workflow (PNG/WebP) unless evidence requires more.

**Scope:**
- Standalone runtime project/material restoration and its minimal dependencies.
- Shared renderer atlas API may be reused, but avoid changing shader behavior unless tests show the atlas binding is broken.
- Keep editor UI and editor-only crates out of the runtime dependency graph.
- Do not modify mouse input, physics, visual-script execution, geometry generation, native packaging, or target feature selection.

**Hypothesis:** the Web runtime's material restoration path is incomplete. The assets are already packaged into Emscripten's virtual filesystem, and the renderer already exposes the same atlas upload mechanism used by the editor. Restoring material texture sets and referenced material documents, decoding their image files from `/assets`, then building/uploading the atlas should restore PBR texture samples without a second renderer implementation.

**Implementation steps:**
1. Define a runtime-safe material-document deserialization shape matching the editor's saved `.material` schema, without importing `voodoo-editor` or shader-authoring dependencies.
2. Resolve each mesh slot's material asset path with the same fallback precedence as the editor; preserve inline `SavedMaterial` data when no asset is assigned or readable.
3. Collect the effective texture sets for every runtime material, including legacy entities without serialized mesh slots.
4. Decode referenced images from the Emscripten `/assets` filesystem (PNG/WebP), validate dimensions/pixel data, and log missing/unsupported files with their asset paths.
5. Pack decoded images with the existing `build_texture_atlas` and call `upload_material_texture_atlas` once after all scene materials are created.
6. Add focused tests for material-document compatibility, path sanitization, fallback behavior, and texture-set collection where practical.

**Acceptance checks:**
- Web build succeeds with the standalone runtime dependency boundary intact.
- A scene using inline saved material texture maps displays its base-color texture.
- A scene using a reusable `.material` asset displays the referenced texture.
- Multiple materials can share one texture without missing atlas regions.
- A missing or corrupt texture logs a useful warning and falls back to the material factors; it must not blank/crash the runtime.
- Gold/default-color pyramid and other untextured materials remain visually unchanged.

**Regression checks:**
- FPS mouse-look and keyboard movement remain working.
- Physics remains enabled and behaves as in the known-good pre-separation test.
- Visual Script startup and runtime GLB/OBJ/PLY asset spawning remain unchanged.
- Native/editor build and editor texture workflow remain unchanged.
- Do not mark complete on compile alone; record Web build and browser verification separately.

**Result:**
- Runtime decoder dependency commit: `104949dc6ad58a43b2592a0ab7a98a47bc109df7`.
- Texture restoration implementation commit: `3af79b3d8e1d3b3197092e38f733a9d1d4a1db39`.
- The implementation reuses the existing renderer atlas API and the Emscripten-preloaded `/assets` filesystem.
- GitHub Actions run `50105330592` was queued at the time of this update. No build or browser result is confirmed yet.


## Active task card: Video Material + VM/editor video assets

**Status:** partial implementation on `dev`. Browser file/webcam frame transfer, persistent GPU video texture, WebGPU/WebGL2 PBR sampling, serializable material settings, Assets-panel creation/editing, and runtime loading are connected. VM lifecycle nodes, multiple independent live feeds, native media decoding, full automated tests, and browser verification remain outstanding.

**Architecture decisions:**
- Video source settings are serializable in the material asset; decoder objects, frame buffers, and GPU textures remain transient.
- The browser bridge owns HTML media objects/tracks; Rust runtime owns material/source configuration and uploads frame data to the renderer.
- Browser webcam permission is requested only after a user gesture. Packaged video files are read by Rust from `/assets` and copied into a browser Blob; do not rely on exposing Emscripten's internal `FS` global to an external script.
- WebGPU and WebGL2 use dedicated persistent video texture bindings. Frame updates reuse the allocation while dimensions remain unchanged; compatibility bind groups are invalidated only when the texture view changes.
- The first implementation intentionally supports one shared live video feed and one shared camera-target output per renderer pass. Distinct extra sources/targets are skipped or warned about, not silently routed to the wrong material.
- Native file/webcam decoding is not implemented yet. Camera render-target materials are supported through the renderer's separate camera-target binding.
- Do not add editor dependencies to runtime. Keep large frame data and framebuffer contents out of project JSON.

**Implementation steps still open:**
1. Add VM nodes for selecting, starting, stopping, and observing video sources; wire permission/error/status events.
2. Add independent GPU texture slots/array or another stable binding scheme for multiple simultaneous video sources.
3. Finish Editor asset source validation and project assignment workflows; add Scene Camera component authoring and serialization in the Editor.
4. Add native media provider support if a supported decoder/backend is selected.
5. Add lifecycle, frame validation, material serialization, camera-target, and feedback-loop tests; run native/Web builds and browser checks.

**Acceptance checks:**
- A Video Material asset can be created, edited, saved, reloaded, and assigned to a mesh slot.
- Browser file playback and webcam playback (after explicit permission) reach both WebGPU PBR and WebGL2 compatibility materials.
- Repeated frame uploads reuse GPU storage; resize recreates storage safely and updates compatibility bindings.
- Permission denied, unsupported browser, stopped source, and source removal fail gracefully and release media tracks/object URLs.
- Multiple materials sharing the same source display the same feed. Multiple distinct feeds remain explicitly unsupported until per-source GPU bindings are added.
- Camera targets render before the main view and can be sampled by a material without sampling the active render attachment.
- Static PBR texture maps, material factors, physics, networking, and runtime/editor dependency boundaries remain unchanged.

**Result:** implementation commits include renderer video sampling, runtime WASM frame transfer, Video Material asset/UI support, renderer-owned camera targets, scene-camera offscreen rendering, and camera-target material sampling. The latest code has not been Cargo-build or browser-test verified; do not mark this task complete until those checks run.



## Camera render targets, mirrors, and portals

The feature roadmap and architecture rules are documented in `docs/camera-render-targets-mirrors-portals.md`. The reusable render-target manager, entity-attached scene-camera runtime pass, and first camera-target material binding are now implemented as foundations. Remaining delivery order:
1. Finish Video Material VM nodes, multi-source support, tests, and build/browser verification.
2. Complete Editor Scene Camera authoring and save/load integration.
3. Add a richer camera render path using selected existing renderer passes (shadows/SSR/post-processing) where backend support permits.
4. Implement mirrors/planar reflections using reflected camera transforms.
5. Implement paired portals with virtual camera views and player traversal.
6. Add VM nodes and editor inspector/asset support for camera targets, mirrors, and portals.
7. Run automated transform/lifecycle tests and native + WebGPU/WebGL2 manual verification.

Portal traversal must map position, orientation, and velocity through the paired portal transforms, detect a true front-to-back aperture crossing, and include cooldown/exit-plane offset to prevent jitter. Start with one portal-render recursion level. Framebuffers stay GPU-only; project data stores configuration and references only.
