# Assets Directory (`voodoo-rust/assets/`)

Drop `.glb`, `.gltf`, `.obj`, `.ply`, textures (`.png`, `.jpg`, `.webp`), or `blocking-volumes-v1` `.json` files anywhere inside this folder.

- **Visual Script Access**: `AddGlb`, `AddMesh`, and `AddJsonTerrain` nodes resolve paths relative to `assets/` (for example `models/obj/pyramid.glb`, `models/obj/crystal.glb`, `models/obj/cube.obj`, `models/glb/bot.glb`, or `terrains/rolling_hills.json`).
- **Assets Preview & Node Canvas Picker**: Open the **Assets Preview** panel or **Visual Script VM** toolbar in `voodoo-editor` to inspect discovered files in `assets/`, spawn models/terrains into the scene, or insert pre-populated nodes in one click.
- **Emscripten / WebGPU**: `.cargo/config.toml` passes `--preload-file=assets@/assets` so the exact same paths work inside the browser virtual filesystem.

## Third-Party Asset Licenses

- **Mixamo (`mixamo.com`)**: Character models and animation assets sourced from Adobe Mixamo are included under Adobe's royalty-free Mixamo License / General Terms of Use (credit: `mixamo.com`). Raw Mixamo assets may be used inside your projects and builds, but must not be redistributed standalone as stock assets.
