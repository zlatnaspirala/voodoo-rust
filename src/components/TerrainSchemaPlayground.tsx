import { useMemo, useState } from 'react';
import { CodeBlock } from './CodeBlock';

interface VolumePhysics {
  enabled: boolean;
  mass: number;
  group: number;
  meshType: string;
}

interface VolumeEntry {
  id: string;
  name: string;
  category: string;
  position: [number, number, number];
  rotationDeg: [number, number, number];
  rotationRad: [number, number, number];
  scale: [number, number, number];
  halfExtents: [number, number, number];
  localMin: [number, number, number];
  localMax: [number, number, number];
  ambientColor: { r: number; g: number; b: number };
  isBlend: boolean;
  blendAlpha: number;
  physics: VolumePhysics;
}

interface TerrainEntry {
  id: string;
  name: string;
  position: [number, number, number];
  rotationDeg: [number, number, number];
  rotationRad: [number, number, number];
  width: number;
  depth: number;
  segmentsX: number;
  segmentsZ: number;
  rows: number;
  cols: number;
  cellSizeX: number;
  cellSizeZ: number;
  minHeight: number;
  maxHeight: number;
  heightScale: number;
  heights: number[];
}

interface BlockingVolumesDoc {
  format: string;
  exportedAt: string;
  coordinateSpace: {
    cubeLocalMin: [number, number, number];
    cubeLocalMax: [number, number, number];
    cubeUnitSize: [number, number, number];
    handedness: string;
    rotationOrder: string;
  };
  count: number;
  terrainCount: number;
  volumes: VolumeEntry[];
  terrains: TerrainEntry[];
}

function buildSampleHeights(rows: number, cols: number): { heights: number[]; minHeight: number; maxHeight: number } {
  const heights: number[] = [];
  let minH = Infinity;
  let maxH = -Infinity;

  for (let r = 0; r < rows; r++) {
    const nz = r / Math.max(1, rows - 1);
    for (let c = 0; c < cols; c++) {
      const nx = c / Math.max(1, cols - 1);
      const ridgeA = Math.sin(nx * Math.PI * 2.2) * Math.cos(nz * Math.PI * 1.8) * 3.8;
      const ridgeB = Math.sin((nx + nz) * Math.PI * 3.1) * 1.45;
      const bowl = Math.exp(-((nx - 0.32) ** 2 + (nz - 0.28) ** 2) * 8.0) * 5.6;
      const h = Number(Math.max(0, 4.1 + ridgeA + ridgeB + bowl).toFixed(4));
      if (h < minH) minH = h;
      if (h > maxH) maxH = h;
      heights.push(h);
    }
  }

  return {
    heights,
    minHeight: Number(minH.toFixed(4)),
    maxHeight: Number(maxH.toFixed(4)),
  };
}

function createSampleDocument(): BlockingVolumesDoc {
  const rows = 25;
  const cols = 25;
  const { heights, minHeight, maxHeight } = buildSampleHeights(rows, cols);

  return {
    format: 'blocking-volumes-v1',
    exportedAt: '2026-12-06T00:07:38.770Z',
    coordinateSpace: {
      cubeLocalMin: [-1, -1, -1],
      cubeLocalMax: [1, 1, 1],
      cubeUnitSize: [2, 2, 2],
      handedness: 'right-handed-y-up',
      rotationOrder: 'XYZ',
    },
    count: 2,
    terrainCount: 1,
    volumes: [
      {
        id: 'vol_mxb31d6w_9_0',
        name: 'Block 09',
        category: 'solid',
        position: [-11, 3.486, -11],
        rotationDeg: [0, 0, 0],
        rotationRad: [0, 0, 0],
        scale: [1, 1, 1],
        halfExtents: [1, 1, 1],
        localMin: [-1, -1, -1],
        localMax: [1, 1, 1],
        ambientColor: { r: 0.5, g: 0.5, b: 0.5 },
        isBlend: false,
        blendAlpha: 0.5,
        physics: {
          enabled: false,
          mass: 0,
          group: 1,
          meshType: 'Cube',
        },
      },
      {
        id: 'vol_mxb31dz4_10_0',
        name: 'Block 10',
        category: 'solid',
        position: [24, 11.748, 11],
        rotationDeg: [0, 0, 0],
        rotationRad: [0, 0, 0],
        scale: [1, 1, 1],
        halfExtents: [1, 1, 1],
        localMin: [-1, -1, -1],
        localMax: [1, 1, 1],
        ambientColor: { r: 0.5, g: 0.5, b: 0.5 },
        isBlend: false,
        blendAlpha: 0.5,
        physics: {
          enabled: true,
          mass: 12,
          group: 1,
          meshType: 'Cube',
        },
      },
    ],
    terrains: [
      {
        id: 'terr_hills_mxb31788_o4yp',
        name: 'Rolling Hills 2',
        position: [0, 0, 0],
        rotationDeg: [0, 0, 0],
        rotationRad: [0, 0, 0],
        width: 120,
        depth: 120,
        segmentsX: cols - 1,
        segmentsZ: rows - 1,
        rows,
        cols,
        cellSizeX: 5,
        cellSizeZ: 5,
        minHeight,
        maxHeight,
        heightScale: 1,
        heights,
      },
    ],
  };
}

const RUST_TERRAIN_SNIPPET = `use lord_gltf::terrain_json::{
    build_blocking_volumes_document, export_blocking_volumes_json,
    import_blocking_volumes_json, terrain_entry_to_geometry, TerrainPreset,
};

// 1. Parse blocking-volumes-v1 JSON from the-beast-block or editor
let doc = import_blocking_volumes_json(json_str)?;
assert_eq!(doc.format, "blocking-volumes-v1");

// 2. Convert every terrain grid into LOD0..LOD3 + 64-triangle Meshlets
for terrain in &doc.terrains {
    let bucket = terrain_entry_to_geometry(terrain);
    let mesh_id = renderer.geometry.push_geometry(&bucket);
    scene.spawn_mesh_instance(mesh_id, terrain.position.into());
}

// 3. Or procedurally generate and serialize back to JSON
let generated = build_blocking_volumes_document(TerrainPreset::RollingHills, 1.0);
let json_out = export_blocking_volumes_json(&generated)?;`;

const SAMPLE_JSON_STRING = JSON.stringify(createSampleDocument(), null, 2);

function elevationColor(normalized: number): string {
  const t = Math.max(0, Math.min(1, normalized));
  if (t < 0.25) {
    const k = t / 0.25;
    return `rgb(${Math.round(28 + k * 14)}, ${Math.round(78 + k * 52)}, ${Math.round(126 + k * 24)})`;
  }
  if (t < 0.65) {
    const k = (t - 0.25) / 0.4;
    return `rgb(${Math.round(42 + k * 76)}, ${Math.round(130 + k * 42)}, ${Math.round(115 - k * 35)})`;
  }
  const k = (t - 0.65) / 0.35;
  return `rgb(${Math.round(118 + k * 104)}, ${Math.round(172 + k * 52)}, ${Math.round(80 + k * 116)})`;
}

export function TerrainSchemaPlayground() {
  const [jsonInput, setJsonInput] = useState<string>(SAMPLE_JSON_STRING);
  const [showRustUsage, setShowRustUsage] = useState<boolean>(false);

  const parsed = useMemo(() => {
    try {
      const raw = JSON.parse(jsonInput) as Partial<BlockingVolumesDoc>;
      if (!raw || typeof raw !== 'object') {
        return { error: 'Root JSON value must be an object.', doc: null };
      }
      if (raw.format !== 'blocking-volumes-v1') {
        return {
          error: `Unsupported format "${String(raw.format ?? '')}". Expected "blocking-volumes-v1".`,
          doc: null,
        };
      }
      if (!Array.isArray(raw.volumes) || !Array.isArray(raw.terrains) || !raw.coordinateSpace) {
        return {
          error: 'Document must include coordinateSpace, volumes[], and terrains[].',
          doc: null,
        };
      }
      return { error: null, doc: raw as BlockingVolumesDoc };
    } catch (err) {
      return {
        error: err instanceof Error ? err.message : 'Invalid JSON syntax.',
        doc: null,
      };
    }
  }, [jsonInput]);

  const primaryTerrain = parsed.doc?.terrains[0] ?? null;

  const heightStats = useMemo(() => {
    if (!primaryTerrain || !Array.isArray(primaryTerrain.heights) || primaryTerrain.heights.length === 0) {
      return null;
    }
    let minVal = Infinity;
    let maxVal = -Infinity;
    for (const h of primaryTerrain.heights) {
      if (typeof h === 'number' && Number.isFinite(h)) {
        if (h < minVal) minVal = h;
        if (h > maxVal) maxVal = h;
      }
    }
    if (!Number.isFinite(minVal) || !Number.isFinite(maxVal)) return null;
    const rows = Math.max(1, Number(primaryTerrain.rows) || 1);
    const cols = Math.max(1, Number(primaryTerrain.cols) || 1);
    const span = Math.max(0.0001, maxVal - minVal);
    return { minVal, maxVal, span, rows, cols };
  }, [primaryTerrain]);

  const handleLoadSample = () => {
    setJsonInput(SAMPLE_JSON_STRING);
  };

  const handleFormatJson = () => {
    if (!parsed.doc) return;
    setJsonInput(JSON.stringify(parsed.doc, null, 2));
  };

  return (
    <div className="space-y-6">
      <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900/50 p-6 space-y-6">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-200 dark:border-slate-800 pb-4">
          <div>
            <h3 className="text-lg font-semibold text-slate-900 dark:text-slate-100">
              blocking-volumes-v1 Interactive Inspector
            </h3>
            <p className="text-sm text-slate-600 dark:text-slate-400 mt-1">
              Paste or edit any terrain and blocking-volume export JSON from <span className="font-mono text-xs">the-beast-block</span> or <span className="font-mono text-xs">lord-editor</span> to inspect its coordinate space, volumes, and elevation heightmap.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={handleLoadSample}
              className="px-3 py-1.5 text-xs font-medium rounded-lg border border-slate-200 dark:border-slate-700 text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 transition-colors cursor-pointer"
            >
              Reset Sample
            </button>
            <button
              type="button"
              onClick={handleFormatJson}
              disabled={!parsed.doc}
              className="px-3 py-1.5 text-xs font-medium rounded-lg border border-slate-200 dark:border-slate-700 text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 disabled:opacity-40 transition-colors cursor-pointer"
            >
              Format JSON
            </button>
            <button
              type="button"
              onClick={() => setShowRustUsage((v) => !v)}
              className={`px-3 py-1.5 text-xs font-medium rounded-lg border transition-colors cursor-pointer ${
                showRustUsage
                  ? 'border-blue-600 bg-blue-600 text-white'
                  : 'border-slate-200 dark:border-slate-700 text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800'
              }`}
            >
              {showRustUsage ? 'Hide Rust API' : 'Show Rust API'}
            </button>
          </div>
        </div>

        {showRustUsage && (
          <CodeBlock code={RUST_TERRAIN_SNIPPET} label="rust · lord_gltf::terrain_json" />
        )}

        <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
          <div className="lg:col-span-5 space-y-2">
            <div className="flex items-center justify-between text-xs text-slate-500 dark:text-slate-400">
              <span className="font-mono">JSON Payload</span>
              <span className="font-mono tabular-nums">
                {parsed.doc ? 'Valid blocking-volumes-v1' : 'Validation error'}
              </span>
            </div>
            <textarea
              aria-label="blocking-volumes-v1 JSON editor"
              spellCheck={false}
              value={jsonInput}
              onChange={(e) => setJsonInput(e.target.value)}
              rows={18}
              className="w-full rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-950 text-slate-100 font-mono text-xs leading-relaxed p-3.5 focus:outline-none focus:ring-2 focus:ring-blue-600"
            />
            {parsed.error && (
              <p className="text-xs text-rose-600 dark:text-rose-400 font-mono" role="alert">
                {parsed.error}
              </p>
            )}
          </div>

          <div className="lg:col-span-7 space-y-6">
            {parsed.doc ? (
              <>
                <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
                  <div className="rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/60 p-3">
                    <div className="text-xs text-slate-500 dark:text-slate-400">Handedness</div>
                    <div className="text-xs font-mono font-medium text-slate-900 dark:text-slate-100 mt-1">
                      {parsed.doc.coordinateSpace.handedness}
                    </div>
                  </div>
                  <div className="rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/60 p-3">
                    <div className="text-xs text-slate-500 dark:text-slate-400">Rotation Order</div>
                    <div className="text-xs font-mono font-medium text-slate-900 dark:text-slate-100 mt-1">
                      {parsed.doc.coordinateSpace.rotationOrder}
                    </div>
                  </div>
                  <div className="rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/60 p-3">
                    <div className="text-xs text-slate-500 dark:text-slate-400">Volumes</div>
                    <div className="text-sm font-mono font-semibold tabular-nums text-slate-900 dark:text-slate-100 mt-1">
                      {parsed.doc.volumes.length}
                    </div>
                  </div>
                  <div className="rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/60 p-3">
                    <div className="text-xs text-slate-500 dark:text-slate-400">Terrains</div>
                    <div className="text-sm font-mono font-semibold tabular-nums text-slate-900 dark:text-slate-100 mt-1">
                      {parsed.doc.terrains.length}
                    </div>
                  </div>
                </div>

                {primaryTerrain && heightStats && (
                  <div className="rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/60 p-4 space-y-3">
                    <div className="flex flex-wrap items-baseline justify-between gap-2">
                      <div>
                        <span className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                          {primaryTerrain.name}
                        </span>
                        <span className="text-xs text-slate-500 dark:text-slate-400 ml-2 font-mono tabular-nums">
                          {heightStats.rows}×{heightStats.cols} vertices · {primaryTerrain.width}×{primaryTerrain.depth}m
                        </span>
                      </div>
                      <div className="text-xs font-mono tabular-nums text-slate-600 dark:text-slate-300">
                        min {heightStats.minVal.toFixed(2)}m · max {heightStats.maxVal.toFixed(2)}m · scale {primaryTerrain.heightScale}
                      </div>
                    </div>

                    <div className="flex items-center gap-4">
                      <svg
                        viewBox={`0 0 ${heightStats.cols} ${heightStats.rows}`}
                        className="w-48 h-48 shrink-0 rounded border border-slate-200 dark:border-slate-800 bg-slate-950"
                        role="img"
                        aria-label={`Elevation heatmap for ${primaryTerrain.name}`}
                      >
                        {Array.from({ length: heightStats.rows }).map((_, r) =>
                          Array.from({ length: heightStats.cols }).map((__, c) => {
                            const idx = r * heightStats.cols + c;
                            const val = primaryTerrain.heights[idx] ?? heightStats.minVal;
                            const norm = (val - heightStats.minVal) / heightStats.span;
                            return (
                              <rect
                                key={`${r}-${c}`}
                                x={c}
                                y={r}
                                width={1.03}
                                height={1.03}
                                fill={elevationColor(norm)}
                              >
                                <title>{`(${c}, ${r}): ${val.toFixed(3)}m`}</title>
                              </rect>
                            );
                          })
                        )}
                      </svg>
                      <div className="space-y-2 text-xs text-slate-600 dark:text-slate-400">
                        <p>
                          Row-major <span className="font-mono text-slate-800 dark:text-slate-200">heights[]</span> samples are triangulated by{' '}
                          <span className="font-mono text-slate-800 dark:text-slate-200">terrain_entry_to_geometry()</span> with smooth cross-cell normals and LOD0..LOD3 index buckets.
                        </p>
                        <p className="font-mono tabular-nums text-slate-500 dark:text-slate-400">
                          cellSizeX: {primaryTerrain.cellSizeX} · cellSizeZ: {primaryTerrain.cellSizeZ} · samples: {primaryTerrain.heights.length}
                        </p>
                      </div>
                    </div>
                  </div>
                )}

                <div className="overflow-x-auto rounded-lg border border-slate-200 dark:border-slate-800">
                  <table className="w-full text-left border-collapse text-xs">
                    <thead>
                      <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/70 text-slate-500 dark:text-slate-400">
                        <th className="py-2.5 px-3 font-medium">Volume</th>
                        <th className="py-2.5 px-3 font-medium">Category</th>
                        <th className="py-2.5 px-3 font-medium">Position (XYZ)</th>
                        <th className="py-2.5 px-3 font-medium">Half Extents</th>
                        <th className="py-2.5 px-3 font-medium">Physics</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-200 dark:divide-slate-800 font-mono tabular-nums">
                      {parsed.doc.volumes.length === 0 ? (
                        <tr>
                          <td colSpan={5} className="py-4 px-3 text-slate-500 dark:text-slate-400 text-center font-sans">
                            No blocking volumes defined in this document.
                          </td>
                        </tr>
                      ) : (
                        parsed.doc.volumes.map((vol) => (
                          <tr key={vol.id} className="text-slate-700 dark:text-slate-300">
                            <td className="py-2.5 px-3 font-sans font-medium text-slate-900 dark:text-slate-100">
                              {vol.name}
                            </td>
                            <td className="py-2.5 px-3">
                              {vol.category}
                              {vol.isBlend ? ` (blend ${vol.blendAlpha})` : ''}
                            </td>
                            <td className="py-2.5 px-3">
                              [{vol.position.map((n) => n.toFixed(2)).join(', ')}]
                            </td>
                            <td className="py-2.5 px-3">
                              [{vol.halfExtents.join(', ')}]
                            </td>
                            <td className="py-2.5 px-3">
                              {vol.physics.enabled
                                ? `${vol.physics.meshType} · ${vol.physics.mass}kg`
                                : 'static'}
                            </td>
                          </tr>
                        ))
                      )}
                    </tbody>
                  </table>
                </div>
              </>
            ) : (
              <div className="rounded-lg border border-rose-200 dark:border-rose-900/50 bg-rose-50/50 dark:bg-rose-950/20 p-5 text-sm text-rose-700 dark:text-rose-300">
                Fix the JSON syntax or schema format error on the left to preview heightmap elevation and volume records.
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
