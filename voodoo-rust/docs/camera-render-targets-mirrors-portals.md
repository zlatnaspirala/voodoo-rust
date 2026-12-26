# Camera Render Targets, Mirrors, and Portals

## Goal

Build one reusable camera-rendering system that can feed scene materials. Use the same render-target and camera-view infrastructure for security monitors, mirrors, planar reflections, and linked portals. Do not implement these as unrelated one-off effects.

## Implementation status

The first runtime foundations are now implemented on `dev`:

- `voodoo-render::RenderTargetManager` creates sampleable color targets with optional depth, stable handles for unchanged descriptors, resize/release operations, and an attachment feedback-loop guard. `VoodooRenderer` owns the manager.
- `SceneCameraData` is an entity component with target name, resolution, projection, clipping planes, enable state, and every-frame/interval/manual update modes. Runtime project entities can serialize and restore this component.
- `VoodooRenderer` renders enabled scene cameras into their named targets before the main view, using the existing compatibility forward pass as a shared cross-backend camera pass. Targets are resized and removed with their scene-camera lifecycle.
- A material can select a named camera target through `VideoMaterialSource::CameraRenderTarget`; the target output is sampleable in the WebGPU PBR and WebGL2 compatibility shaders.
- Video material settings are serializable in `.material` assets. The Assets panel can create a Video Material and edit its source (file, webcam, or camera target), autoplay, loop, and mute settings.
- Browser file/webcam frames are copied from the browser bridge into WASM memory and uploaded to a persistent RGBA8 GPU texture. Both WebGPU PBR and WebGL2 compatibility shaders sample it.

**Current first-pass limitations:**
- The current renderer binds one shared live video feed and one shared camera-target output per frame. Additional distinct sources/targets are deliberately skipped or warned about rather than silently routed to the wrong material.
- Camera target rendering currently uses the compatibility forward pass (basic PBR/material sampling); it does not yet run the full deferred, shadow, SSR, water, and post-processing pipeline.
- Browser video playback is implemented; native file/webcam decoding is not yet connected. Video material currently uses Stretch UV sampling; Contain/Cover settings are reserved but not yet applied.
- Scene-camera data is supported by the runtime project schema, but the Editor scene-component authoring UI and full VM node workflows are still outstanding.
- Mirror reflection cameras, portal camera mapping/traversal, recursion, and end-to-end native/WebGPU/WebGL2 verification are not implemented yet.


## Delivery order

### Stage 0 — Finish Video Material (current priority)

Complete the already-started Video Material work before camera targets:
- Keep the shared video-source lifecycle and browser bridge.
- Finish reusable GPU video frame uploads and PBR material sampling.
- Add the serializable Video Material asset, mesh-slot assignment, VM nodes, and Editor Assets-pane workflow.
- Ensure multiple materials can consume one source independently.
- Verify browser permission, live frames, stop/release, resize, WebGPU and WebGL2 paths.

This gives the engine a working external/live texture source and a material path that camera outputs can later reuse.

### Stage 1 — General Render Target resource

Add a renderer-owned render-target abstraction:
- Color texture + view, optional depth texture + view, dimensions, format, sample count, resize/recreate policy, update rate, and lifecycle.
- Stable texture/view handles while dimensions and format remain unchanged.
- Explicit pass scheduling and resource dependencies.
- A target output that can be sampled by materials without recreating bind groups every frame.
- Clear feedback-loop rules: a texture must never be sampled while the same texture is attached as the active render destination.
- Resource cleanup on target removal, scene unload, resize, and renderer shutdown.

Support a single-sample sampled color output first. Add MSAA resolve only if the current RHI path can expose the resolved sampleable texture consistently on WebGPU and WebGL2.

### Stage 2 — Scene Camera + Camera Material

Add a scene camera component/configuration independent of the editor viewport camera:
- Camera transform/location, projection (perspective/orthographic), FOV/ortho height, near/far, aspect policy, enabled state, target resolution, and update mode (every frame, interval, manual).
- A camera can render the scene to a named Render Target.
- A Render Target can be assigned to a material and then to any mesh slot.
- Support one camera target first, then multiple targets with a per-frame render budget.
- Add a clear fallback texture if the target is unavailable or disabled.

Camera rendering should reuse existing scene render passes where possible. Avoid duplicating the entire renderer. Start with a safe forward/compat path and then enable the full GPU-driven path, preserving current main-camera output.

### Stage 3 — Mirrors and planar reflections

Build mirrors as a specialized camera configuration using the same target:
- Reflect the source camera position and orientation across a mirror plane.
- Render from the reflected camera into a persistent target.
- Clip geometry behind the mirror plane to avoid seeing objects that should be occluded.
- Assign the target to a mirror material/surface.
- Add resolution scaling and update-rate controls.

For water and planar reflection, reuse this camera/target infrastructure where practical; keep existing SSR and water behavior working. SSR remains the preferred broad-surface screen-space effect; planar targets are for mirrors and controlled reflective surfaces.

### Stage 4 — Portals (paired camera views + traversal)

A portal pair consists of two portal surfaces/transforms and linked endpoints:
- Portal A renders the scene from a virtual camera transformed through portal B; Portal B does the inverse.
- Virtual camera transform: exit transform × 180-degree portal-space turn × inverse(entry transform) × source camera transform.
- Render each portal view to its own persistent target and map it onto the portal surface.
- Begin with one level of recursion (no recursive portal-in-portal rendering); prevent feedback loops and define deterministic update order.
- Use a portal-plane clip to prevent rendering geometry on the wrong side of the exit plane.
- Portal dimensions define the visible aperture and traversal bounds.

Traversal:
- Detect a player/camera crossing the entry portal plane from front to back, not merely touching/overlapping the surface.
- Require the crossing point to be inside the portal aperture.
- Transform position, orientation, linear velocity, and angular velocity into the linked exit portal's coordinate space.
- Place the player just beyond the exit plane to avoid immediate re-entry; apply a short per-pair cooldown.
- Preserve world-space speed and avoid a second teleport in the same physics step.
- Use the same mapping for rigid bodies later, but implement and validate the player/controller first.
- Define behavior for an unlinked, disabled, too-small, or blocked exit portal (no teleport and safe visual fallback).

### Stage 5 — VM nodes and Editor support

Expose all features as VM nodes and first-class editor data:
- Create/configure camera and render target.
- Set camera transform/projection/resolution/update mode.
- Assign Render Target to material/mesh slot.
- Configure mirror plane and mirror target.
- Create/link/enable/disable portal endpoints.
- Portal traversal settings and events (OnPortalEnter/OnPortalExit) for gameplay logic.
- Assets pane support for reusable camera/render-target/material presets where persistence makes sense.
- Inspector UI for camera, mirror, and portal properties, including linked endpoint selection and validation.

Keep large framebuffer contents GPU-only; save only small configuration and asset references in project data.

### Stage 6 — Verification and regression

Automated checks:
- Camera view/projection and world-transform mapping.
- Mirror reflection transform and portal A-to-B/B-to-A transform inverses.
- Portal crossing direction, aperture bounds, cooldown, and velocity/orientation mapping.
- Render-target resize/lifecycle and invalid feedback dependency checks.
- Serialization round-trip for camera/portal/material references.

Manual browser/native checks:
- Camera texture displayed on a mesh; multiple consumers share one target.
- Mirror view matches reflected scene and clips the back side.
- Portal view shows the linked destination from the correct virtual camera position.
- Entering a portal teleports the player to the matching approximate position/orientation at the exit, with no repeated teleport jitter.
- Verify WebGPU and WebGL2; test native renderer separately.
- Test with physics enabled, networked players, and moving objects.
- Verify no regression in static PBR, Video Material, SSR, planar water, editor viewport, and packaged runtime.

## Architectural rules

- One renderer-owned target manager; no per-frame GPU allocation churn.
- Reuse existing render passes and material sampling infrastructure.
- Keep editor-only UI dependencies out of runtime crates.
- VM-facing features must be represented by VM nodes; internal renderer plumbing does not need a GUI node for every helper.
- Save small settings/references in project JSON; never serialize framebuffer pixels or large generated geometry.
- Make recursion depth, resolution, and update frequency explicit budgets. Defaults must be safe for WebGL2/mobile/Android TV.
- Do not mark a stage complete on compilation alone; report build, automated-test, and browser/device verification separately.
