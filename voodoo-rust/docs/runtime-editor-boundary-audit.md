# Runtime / Editor Boundary Audit

Status: architecture audit for `feature/performance-first-audit`. This document records the current source boundaries and the safe order of work. It does not change runtime behavior.

## Goal

Keep editor authoring tools out of game/runtime builds while preserving the engine capabilities a shipped game needs: scene/rendering, asset loading, physics, networking, game UI, and visual-script execution.

The target is not simply to hide editor panels at runtime. The dependency graph must make it impossible for a runtime target to pull in editor-only UI and authoring dependencies accidentally.

## Current source layout

- `voodoo-editor` is currently both the editor application and the only application-facing crate. Its library exports `app`, `assets`, `egui_rhi`, `emscripten_input`, `input`, `platform`, `project`, and `ui`.
- `voodoo-editor/src/app.rs` is a large combined application module. It imports editor panels (asset browser, gizmo, hierarchy, node canvas, subscript window, render debugger) alongside runtime systems (core scene, GLTF/assets, rendering, physics, networking, visual-script VM, and game UI).
- `voodoo-ui` is already a small backend-independent crate with only `serde` as a direct dependency. Its `UiCanvas`, serializable elements, activation, and slider interaction are runtime-capable.
- The egui implementation in `voodoo-editor/src/ui/game_ui.rs` is an editor/application presentation adapter. It re-exports `voodoo_ui::*` and adds `UiCanvasEditorExt::draw_overlay`; this egui adapter should not be mistaken for the runtime UI model.
- `voodoo-graph` currently combines serializable graph primitives, script bytecode, the script compiler, the VM, shader graph authoring, and WGSL validation in one crate.
- Project persistence currently stores `NodeGraph<ScriptNodeKind>` for the main script graph and sub-scripts, and `NodeGraph<ShaderNodeKind>` for the shader graph. `SavedProjectFile` also stores the game `UiCanvas`.

## Important constraints

1. Keep `voodoo-ui` in the runtime dependency path. Only its editor authoring/presentation adapter belongs on the editor side.
2. Keep the script VM and bytecode in the runtime path.
3. Do not remove the script compiler from runtime until project loading has a backwards-compatible route from existing serialized graphs to executable bytecode. Current project files persist editable graph structures, not just compiled programs.
4. Shader graph authoring and WGSL validation are strong editor-side candidates, but first verify every runtime call site and the shader/material loading contract.
5. Preserve the current cross-platform target matrix (Windows, Linux, macOS, Android/Android TV, Emscripten/Web, Raspberry Pi).
6. Do not delete crates or public APIs merely because the editor is currently their only visible caller. Verify examples, tests, platform entry points, and downstream embedding use.

## Proposed sequence

### Phase A — establish the runtime contract

- Inventory all editor-only modules and all runtime-facing APIs currently exported from `voodoo-editor`.
- Trace project load/save, graph compilation, sub-script execution, shader graph compilation, and game UI rendering.
- Define a runtime-facing crate/API that does not depend on egui, winit, editor panels, package/build tooling, or editor asset-browser code.
- Keep the existing editor entry point working while the runtime API is introduced.

### Phase B — split only proven boundaries

- Keep the lightweight game UI model in `voodoo-ui`; keep egui authoring/overlay code in the editor.
- Separate runtime script data/bytecode/VM from editor graph authoring and shader graph tooling only after the project compatibility path is designed.
- Move editor panels and package-management/build orchestration behind the editor crate boundary.
- Make target-specific platform/window dependencies belong to the executable/editor host, not the reusable runtime API.

### Phase C — compatibility and validation

- Continue loading existing project JSON without requiring users to re-author scenes or scripts.
- Add tests for old project deserialization, graph-to-bytecode compilation, sub-script execution, and game UI interaction.
- Build the runtime target matrix independently of the editor target matrix.
- Compare dependency trees, build timings, and binary sizes against the existing performance baseline.

## First safe conclusions

- The game UI data model is already separated and should remain available to runtime builds.
- The egui game-UI overlay/editor adapter can stay on the editor side.
- The highest-risk boundary is visual scripting: saved projects persist graph structures, so the compiler/runtime contract must be solved before the compiler can be excluded from a runtime build.
- The largest structural opportunity is extracting a reusable runtime API from the current combined `voodoo-editor` application without breaking the existing editor executable or examples.
