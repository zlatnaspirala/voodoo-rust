# Assets Directory (`lord-of-the-engines/assets/`)

Drop `.glb`, `.gltf`, or `blocking-volumes-v1` `.json` files anywhere inside this folder.

- **Visual Script Access**: `AddGlb`, `AddMesh`, and `AddJsonTerrain` nodes resolve paths relative to `assets/` (for example `models/pyramid.glb`, `models/crystal.glb`, or `terrains/rolling_hills.json`).
- **Node Canvas Picker**: Open the **Visual Script VM** toolbar in `lord-editor` to browse discovered files in `assets/` and insert pre-populated nodes in one click.
- **Emscripten / WebGPU**: `.cargo/config.toml` passes `--preload-file=assets@/assets` so the exact same paths work inside the browser virtual filesystem.
