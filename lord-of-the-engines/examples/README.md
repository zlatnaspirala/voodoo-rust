# Lord of the Engines — Examples & Demos

Single-source Rust WebGPU examples that compile natively (Linux/macOS/Windows/Android/iOS) and to WebAssembly via Emscripten (`wasm32-unknown-emscripten` + `emdawnwebgpu`).

| Example | What It Showcases |
| --- | --- |
| `01_draw_cube` | Minimal spinning PBR cube, CSM + PCSS shadows, floor stage |
| `02_procedural_factory_morph` | TorusKnot, Torus, Icosphere, Capsule, Cylinder, Cone, Terrain + live GPU `morphTo` blending |
| `03_vertex_anim_sets` | GPU Vertex Animation Sets (`Wave`, `Tornado`, `Pulse`, `FlagFlutter`) with live deformed shadows, SSR & Planar Water |
| `04_glb_animations` | Real `.glb`/`.gltf` clip import & playback (pass path as CLI arg or `LORD_GLB_PATH`) with articulated hierarchical robot fallback |
| `05_ragdoll_physics` | Multi-body articulated Jolt Physics ragdoll with capsule/box bodies & soft limb distance constraints |
| `06_visual_script_multiplayer` | Node-canvas Visual Scripting using per-pin editable default values, `Branch` control flow, GPU vertex animation nodes, and WebRTC RPC replication |
| `07_first_person_controller` | First-person exploration arena with WASD/Jump movement, walkable platforms, dynamic spotlight flashlight, impulse crates, and HUD crosshair |
| `08_pseudo2d_spritesheet` | Orthogonal (`ProjectionMode::Orthographic`) Pseudo-2D platformer with 8×4 animated spritesheet atlas, alpha-cutout depth prepass, parallax tiles, and 3D lights/shadows |
| `09_softbody_physics` | Live XPBD softbody physics (`SoftBodyMesh`) deforming a Gel Cube, Gel Sphere over rigid pedestal, and wind-rippled Cloth Banner via `MegaGeometryPool::update_mesh_vertices` |

## Run Natively
```bash
cargo run -p lord-editor --example 01_draw_cube
cargo run -p lord-editor --example 02_procedural_factory_morph
cargo run -p lord-editor --example 03_vertex_anim_sets
cargo run -p lord-editor --example 04_glb_animations
cargo run -p lord-editor --example 05_ragdoll_physics
cargo run -p lord-editor --example 06_visual_script_multiplayer
cargo run -p lord-editor --example 07_first_person_controller
cargo run -p lord-editor --example 08_pseudo2d_spritesheet
cargo run -p lord-editor --example 09_softbody_physics
```

## Build for Browser WebGPU (Emscripten)
```bash
cargo build -p lord-editor --example 08_pseudo2d_spritesheet --target wasm32-unknown-emscripten --release
cargo build -p lord-editor --example 09_softbody_physics --target wasm32-unknown-emscripten --release
```
