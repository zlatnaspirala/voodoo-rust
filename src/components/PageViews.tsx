import { useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowRight,
  ChevronDown,
  ChevronRight,
  Download,
  Search,
  Terminal,
  Wrench,
} from 'lucide-react';
import { CRATE_SECTIONS, PLATFORM_BUILDS, type PlatformBuildSpec } from '../data/apiDocsData';
import {
  AUTOMATIC_INSTALL_METHODS,
  CRATE_OVERVIEW,
  DOC_PAGES,
  INSTALL_GUIDES,
  NETWORK_SIGNALS,
  RHI_TIER_MATRIX,
  UNIX_INSTALL_SH,
  WINDOWS_INSTALL_BAT,
  type DocPageId,
  type InstallGuideSection,
} from '../data/docsPagesData';
import { ApiItemCard, KinematicVsPhysicsNotice } from './ApiItemCard';
import { CodeBlock } from './CodeBlock';
import { NodeCatalogTable } from './NodeCatalogTable';
import { TerrainSchemaPlayground } from './TerrainSchemaPlayground';

const QUICKSTART_RUN = `git clone https://github.com/zlatnaspirala/voodoo-rust.git
cd voodoo-rust/voodoo-rust
cargo run -p voodoo-editor --release`;

const PHYSICS_SWITCH_SNIPPET = `use voodoo_physics::world::{BodyDesc, MotionType, PhysicsWorld};

let mut physics = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0));
let gate = physics.add_body(door_eid, door_tf, BodyDesc::box_dynamic(Vec3::new(1.5, 2.0, 0.3), 80.0));

// 1. Switch real Jolt RigidBody -> Kinematic (driven by entity Transform / script)
physics.switch_to_kinematic(door_eid); // or physics.switchToKinematic(door_eid)

// 2. Drive kinematic frame (pushes dynamic crates out of the way in Jolt)
physics.move_kinematic(door_eid, next_pos, next_rot, dt);

// 3. Release back into full RigidBody dynamics (gravity, angular torque, collisions)
physics.switch_to_rigidbody(door_eid); // or physics.switchToRigidbody(door_eid)`;

const NET_SCRIPT_SNIPPET = `// Visual Script or Rust host granular network sync
// Activate full Pos+Rot OR toggle individual channels independently:
net.set_entity_sync(
    hero_slot,
    true,  // emit_pos
    true,  // emit_rot
    false, // emit_scale
    true,  // emit_vertex_anim
    true,  // emit_sprite_anim
    true,  // emit_material
    20.0,  // rate_hz
);

// One-shot delta emits (over WebRTC DataChannel):
net.emit_material(hero_slot, Vec3::new(0.15, 0.95, 0.45), 1.0, 0.75, 0.2, Vec3::ZERO);
net.emit_sprite_anim(hero_slot, true, 8, 8, 12.0, false);`;

interface PageNavProps {
  onNavigate: (page: DocPageId, crateId?: string) => void;
}

export function GeneralOverviewPage({ onNavigate }: PageNavProps) {
  return (
    <div className="space-y-6 sm:space-y-8">
      <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-4 sm:p-6 space-y-4">
        <div className="flex flex-wrap items-center gap-2 text-[11px] font-mono text-emerald-700 dark:text-emerald-400">
          <span>ALIAS: voodoo</span>
          <span aria-hidden="true">/</span>
          <span>RUST EDITION 2024</span>
          <span aria-hidden="true">/</span>
          <span>11 CRATES</span>
          <span aria-hidden="true">/</span>
          <span>WEBGPU + WEBGL2 + NATIVE</span>
        </div>

        <h1 className="font-display text-2xl sm:text-4xl font-bold tracking-tight text-zinc-900 dark:text-zinc-50">
          Voodoo Rust — Architecture &amp; Systems Manual
        </h1>

        <p className="text-xs sm:text-sm text-zinc-600 dark:text-zinc-300 leading-relaxed max-w-3xl">
          General project name <strong>Voodoo Rust</strong> (crate &amp; CLI alias <span className="font-mono text-emerald-700 dark:text-emerald-400">voodoo</span>): single-source pure-Rust 3D scene graph, core non-physics <span className="font-mono text-emerald-700 dark:text-emerald-400">kinematicCustomSystem</span> AABB solver, dual-backend RHI (Vulkan/DX12/Metal/GLES3 + Emscripten WebGPU with WebGL 2.0 Android TV fallback), GPU-driven Forward+ PBR, Jolt Physics + XPBD softbodies, register Visual Script VM, and WebRTC DataChannel replication.
        </p>

        <div className="grid grid-cols-2 sm:grid-cols-4 border border-zinc-200 dark:border-emerald-950/80 rounded divide-y sm:divide-y-0 sm:divide-x divide-zinc-200 dark:divide-emerald-950/70 bg-zinc-50 dark:bg-[#070b08]">
          <div className="p-3">
            <div className="text-[11px] font-mono text-zinc-500 dark:text-zinc-400">Workspace</div>
            <div className="text-base sm:text-lg font-display font-bold tabular-nums text-zinc-900 dark:text-emerald-400">
              11 Crates
            </div>
          </div>
          <div className="p-3">
            <div className="text-[11px] font-mono text-zinc-500 dark:text-zinc-400">Targets</div>
            <div className="text-base sm:text-lg font-display font-bold tabular-nums text-zinc-900 dark:text-emerald-400">
              {PLATFORM_BUILDS.length} OS / Web
            </div>
          </div>
          <div className="p-3">
            <div className="text-[11px] font-mono text-zinc-500 dark:text-zinc-400">GPU Tiers</div>
            <div className="text-base sm:text-lg font-display font-bold text-zinc-900 dark:text-emerald-400">
              Tier 1 – 3
            </div>
          </div>
          <div className="p-3">
            <div className="text-[11px] font-mono text-zinc-500 dark:text-zinc-400">Terrain I/O</div>
            <div className="text-xs sm:text-sm font-mono font-semibold mt-1 text-zinc-900 dark:text-zinc-100 truncate">
              blocking-volumes-v1
            </div>
          </div>
        </div>
      </div>

      <div className="space-y-3">
        <div className="flex items-baseline justify-between gap-2">
          <h2 className="font-display text-base sm:text-xl font-bold text-zinc-900 dark:text-zinc-100">
            01. Quick Boot
          </h2>
          <button
            type="button"
            onClick={() => onNavigate('install')}
            className="text-xs font-mono text-emerald-700 dark:text-emerald-400 hover:underline inline-flex items-center gap-1 cursor-pointer"
          >
            <span>Full Install Guide</span>
            <ArrowRight className="w-3 h-3" />
          </button>
        </div>
        <CodeBlock code={QUICKSTART_RUN} label="bash · quickstart" />
      </div>

      <div className="space-y-3">
        <h2 className="font-display text-base sm:text-xl font-bold text-zinc-900 dark:text-zinc-100">
          02. Documentation Chapters
        </h2>
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5 sm:gap-3">
          {DOC_PAGES.filter((p) => p.id !== 'general').map((page) => (
            <button
              key={page.id}
              type="button"
              onClick={() => onNavigate(page.id)}
              className="text-left rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] hover:border-emerald-500/60 dark:hover:border-emerald-500/50 p-3.5 sm:p-4 transition-colors cursor-pointer group"
            >
              <div className="flex items-center justify-between gap-2 text-[11px] font-mono text-emerald-700 dark:text-emerald-400">
                <span>{page.index}. {page.shortLabel.toUpperCase()}</span>
                <ArrowRight className="w-3.5 h-3.5 opacity-60 group-hover:translate-x-0.5 transition-transform" />
              </div>
              <div className="font-display text-sm sm:text-base font-semibold text-zinc-900 dark:text-zinc-100 mt-1">
                {page.label}
              </div>
              <p className="text-[11px] sm:text-xs text-zinc-600 dark:text-zinc-400 mt-1 line-clamp-2">
                {page.subtitle}
              </p>
            </button>
          ))}
        </div>
      </div>

      <div className="space-y-3">
        <h2 className="font-display text-base sm:text-xl font-bold text-zinc-900 dark:text-zinc-100">
          03. Workspace Crate Map (11 Modules)
        </h2>

        {/* Mobile compact list */}
        <div className="sm:hidden divide-y divide-zinc-200 dark:divide-emerald-950/60 rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d]">
          {CRATE_OVERVIEW.map((row) => (
            <button
              key={row.crateName}
              type="button"
              onClick={() => onNavigate(row.targetPage)}
              className="w-full text-left p-3 space-y-1 hover:bg-zinc-50 dark:hover:bg-emerald-950/20 cursor-pointer block"
            >
              <div className="flex items-center justify-between gap-2 font-mono text-xs">
                <span className="font-semibold text-emerald-700 dark:text-emerald-400">{row.crateName}</span>
                <span className="text-[10px] text-zinc-500 dark:text-zinc-400">{row.layer} →</span>
              </div>
              <p className="text-[11px] text-zinc-600 dark:text-zinc-300 leading-snug">
                {row.responsibility}
              </p>
            </button>
          ))}
        </div>

        {/* Desktop table */}
        <div className="hidden sm:block overflow-x-auto rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d]">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#080d09] text-zinc-500 dark:text-zinc-400 font-mono">
                <th className="py-2.5 px-4 font-medium">Crate</th>
                <th className="py-2.5 px-4 font-medium">Layer</th>
                <th className="py-2.5 px-4 font-medium">Responsibility</th>
                <th className="py-2.5 px-4 font-medium text-right">Open</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-zinc-200 dark:divide-emerald-950/50">
              {CRATE_OVERVIEW.map((row) => (
                <tr key={row.crateName} className="hover:bg-zinc-50/70 dark:hover:bg-emerald-950/15">
                  <td className="py-2.5 px-4 font-mono font-semibold text-emerald-700 dark:text-emerald-400 whitespace-nowrap">
                    {row.crateName}
                  </td>
                  <td className="py-2.5 px-4 font-mono text-zinc-500 dark:text-zinc-400 whitespace-nowrap">
                    {row.layer}
                  </td>
                  <td className="py-2.5 px-4 text-zinc-700 dark:text-zinc-300">
                    {row.responsibility}
                  </td>
                  <td className="py-2.5 px-4 text-right whitespace-nowrap">
                    <button
                      type="button"
                      onClick={() => onNavigate(row.targetPage)}
                      className="font-mono text-[11px] text-emerald-700 dark:text-emerald-400 hover:underline cursor-pointer"
                    >
                      Inspect →
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}

export function InstallRequirementsPage() {
  const [installMode, setInstallMode] = useState<'automatic' | 'manual'>('automatic');
  const [groupFilter, setGroupFilter] = useState<'All' | InstallGuideSection['group']>('All');
  const [showBatSource, setShowBatSource] = useState<boolean>(false);
  const [showShSource, setShowShSource] = useState<boolean>(false);

  const visibleGuides = useMemo(
    () =>
      groupFilter === 'All'
        ? INSTALL_GUIDES
        : INSTALL_GUIDES.filter((g) => g.group === groupFilter),
    [groupFilter]
  );

  const groups: Array<'All' | InstallGuideSection['group']> = [
    'All',
    'Base',
    'Desktop',
    'WebAssembly',
    'Mobile & SBC',
    'Optional C++ Physics',
  ];

  const handleDownloadBat = () => {
    const blob = new Blob([WINDOWS_INSTALL_BAT.replace(/\n/g, '\r\n')], {
      type: 'application/x-bat;charset=utf-8',
    });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = 'install_all.bat';
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    URL.revokeObjectURL(url);
  };

  const handleDownloadSh = () => {
    const blob = new Blob([UNIX_INSTALL_SH], {
      type: 'application/x-sh;charset=utf-8',
    });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = 'install_all.sh';
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    URL.revokeObjectURL(url);
  };

  return (
    <div className="space-y-6">
      {/* Mutually Exclusive Mode Switcher */}
      <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-3 sm:p-4 space-y-3">
        <div className="text-[11px] font-mono text-zinc-500 dark:text-zinc-400 uppercase tracking-wider">
          Step 1: Choose Installation Path (Mutually Exclusive)
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
          <button
            type="button"
            onClick={() => setInstallMode('automatic')}
            className={`p-3 sm:p-4 rounded-md border text-left transition-all cursor-pointer ${
              installMode === 'automatic'
                ? 'border-emerald-500 bg-emerald-50/80 dark:bg-emerald-950/40 text-emerald-900 dark:text-emerald-100 shadow-xs'
                : 'border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/40 text-zinc-700 dark:text-zinc-300 hover:border-zinc-300 dark:hover:border-zinc-700'
            }`}
          >
            <div className="flex items-center gap-2">
              <Terminal className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
              <div className="font-mono text-xs font-semibold uppercase tracking-wider">
                Option A: Automatic 1-Click Installer
              </div>
            </div>
            <div className="text-xs text-zinc-600 dark:text-zinc-400 mt-1.5 leading-relaxed">
              Run <span className="font-mono font-medium">install_all.bat</span> (Windows) or <span className="font-mono font-medium">install_all.sh</span> (Unix). Installs Git, CMake, Python, VS C++ Build Tools, Rust 1.85+, Emscripten, and JoltPhysics C++ automatically.
            </div>
            <div className="mt-2 text-[10px] font-mono text-emerald-700 dark:text-emerald-400 font-semibold">
              ★ Recommended for new environments
            </div>
          </button>

          <button
            type="button"
            onClick={() => setInstallMode('manual')}
            className={`p-3 sm:p-4 rounded-md border text-left transition-all cursor-pointer ${
              installMode === 'manual'
                ? 'border-emerald-500 bg-emerald-50/80 dark:bg-emerald-950/40 text-emerald-900 dark:text-emerald-100 shadow-xs'
                : 'border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-900/40 text-zinc-700 dark:text-zinc-300 hover:border-zinc-300 dark:hover:border-zinc-700'
            }`}
          >
            <div className="flex items-center gap-2">
              <Wrench className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
              <div className="font-mono text-xs font-semibold uppercase tracking-wider">
                Option B: Manual Step-by-Step Setup
              </div>
            </div>
            <div className="text-xs text-zinc-600 dark:text-zinc-400 mt-1.5 leading-relaxed">
              Step-by-step instructions for existing toolchains: individual Rustup targets, native Linux Vulkan/X11 dev packages, Emscripten emsdk, mobile NDKs, and Raspberry Pi OS.
            </div>
            <div className="mt-2 text-[10px] font-mono text-zinc-500 dark:text-zinc-400 font-semibold">
              For custom setups & existing toolchains
            </div>
          </button>
        </div>
      </div>

      {/* Critical Anti-Double-Install Callout */}
      <div className="rounded-lg border border-amber-500/40 bg-amber-50/70 dark:bg-amber-950/20 p-3.5 sm:p-4 flex items-start gap-3">
        <AlertTriangle className="w-5 h-5 text-amber-600 dark:text-amber-400 shrink-0 mt-0.5" />
        <div className="text-xs space-y-1">
          <div className="font-semibold text-amber-800 dark:text-amber-300 font-mono uppercase tracking-wider">
            Important: Choose EITHER Automatic OR Manual (Do Not Do Both!)
          </div>
          <p className="text-zinc-700 dark:text-zinc-300 leading-relaxed">
            Running both the automatic script and manually installing tools will result in a <strong>double installation</strong> and duplicate PATH entries. If you use the automatic script, you do <strong>not</strong> need to follow the manual steps below.
          </p>
        </div>
      </div>

      {/* OPTION A: AUTOMATIC 1-CLICK INSTALLER */}
      {installMode === 'automatic' && (
        <div className="space-y-5">
          {/* Windows 10/11 Batch Card */}
          <div className="rounded-lg border border-emerald-500/40 dark:border-emerald-500/35 bg-emerald-50/70 dark:bg-[#0b170f] p-4 sm:p-5 space-y-4">
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
              <div>
                <div className="text-[11px] font-mono text-emerald-700 dark:text-emerald-400">
                  WINDOWS AUTOMATIC INSTALLER (.BAT)
                </div>
                <h2 className="font-display text-base sm:text-lg font-semibold text-zinc-900 dark:text-zinc-100 mt-0.5">
                  Windows 10 / 11 One-Click Setup (<span className="font-mono">scripts\install_all.bat</span>)
                </h2>
                <p className="text-xs text-zinc-600 dark:text-zinc-300 mt-1">
                  Uses native <span className="font-mono">winget</span> to silently install Git, CMake, Python 3, VS 2022 C++ Build Tools, Rustup + Edition 2024, Emscripten, and builds JoltPhysics C++.
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={handleDownloadBat}
                  className="inline-flex items-center gap-1.5 px-3 py-2 text-xs font-mono font-semibold rounded border border-emerald-600 bg-emerald-600 hover:bg-emerald-700 text-white dark:border-emerald-500 dark:bg-emerald-500 dark:text-zinc-950 dark:hover:bg-emerald-400 transition-colors cursor-pointer whitespace-nowrap"
                >
                  <Download className="w-3.5 h-3.5" />
                  <span>Download install_all.bat</span>
                </button>
                <button
                  type="button"
                  onClick={() => setShowBatSource((v) => !v)}
                  className="px-3 py-2 text-xs font-mono rounded border border-zinc-300 dark:border-emerald-900/70 bg-white dark:bg-[#070b08] text-zinc-800 dark:text-emerald-300 hover:bg-zinc-100 dark:hover:bg-emerald-950/30 transition-colors cursor-pointer whitespace-nowrap"
                >
                  {showBatSource ? 'Hide Source' : 'Inspect .bat Script'}
                </button>
              </div>
            </div>

            <div className="space-y-2">
              <div className="text-xs font-mono text-zinc-700 dark:text-zinc-300 font-semibold">
                Run in Command Prompt or PowerShell:
              </div>
              <CodeBlock
                code={`REM Full Stack (Git, CMake, Python, VS C++ Build Tools, Rust 1.85+, Emscripten, Jolt C++)
scripts\\install_all.bat --all

REM Or Core Desktop Only (Git, CMake, VS C++ Tools, Rust 1.85+ without Emscripten or Jolt)
scripts\\install_all.bat --minimal`}
                label="cmd · scripts/install_all.bat"
              />
            </div>

            <ul className="text-xs text-zinc-600 dark:text-zinc-300 space-y-1 list-disc pl-4">
              <li>Configures <span className="font-mono">JOLT_PHYSICS_DIR</span> environment variable automatically via setx.</li>
              <li>Adds <span className="font-mono">wasm32-unknown-emscripten</span> and <span className="font-mono">aarch64-linux-android</span> Rust compilation targets.</li>
              <li>After completion, open a new terminal and run: <span className="font-mono font-semibold text-emerald-600 dark:text-emerald-400">cargo run -p voodoo-editor --release</span></li>
            </ul>

            {showBatSource && (
              <CodeBlock code={WINDOWS_INSTALL_BAT} label="batch · scripts/install_all.bat" />
            )}
          </div>

          {/* Linux & macOS Shell Card */}
          <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-4 sm:p-5 space-y-4">
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
              <div>
                <div className="text-[11px] font-mono text-emerald-700 dark:text-emerald-400">
                  LINUX & MACOS AUTOMATIC INSTALLER (.SH)
                </div>
                <h2 className="font-display text-base sm:text-lg font-semibold text-zinc-900 dark:text-zinc-100 mt-0.5">
                  Unix Automated Setup (<span className="font-mono">scripts/install_all.sh</span>)
                </h2>
                <p className="text-xs text-zinc-600 dark:text-zinc-300 mt-1">
                  Detects apt, dnf, or Homebrew; installs Vulkan loader, X11/Wayland dev libs, rustup, emsdk, and compiles JoltPhysics C++.
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={handleDownloadSh}
                  className="inline-flex items-center gap-1.5 px-3 py-2 text-xs font-mono font-semibold rounded border border-zinc-300 dark:border-emerald-800 bg-zinc-100 dark:bg-emerald-950/50 hover:bg-zinc-200 dark:hover:bg-emerald-900/50 text-zinc-900 dark:text-emerald-200 transition-colors cursor-pointer whitespace-nowrap"
                >
                  <Download className="w-3.5 h-3.5" />
                  <span>Download install_all.sh</span>
                </button>
                <button
                  type="button"
                  onClick={() => setShowShSource((v) => !v)}
                  className="px-3 py-2 text-xs font-mono rounded border border-zinc-300 dark:border-emerald-900/70 bg-white dark:bg-[#070b08] text-zinc-800 dark:text-emerald-300 hover:bg-zinc-100 dark:hover:bg-emerald-950/30 transition-colors cursor-pointer whitespace-nowrap"
                >
                  {showShSource ? 'Hide Source' : 'Inspect .sh Script'}
                </button>
              </div>
            </div>

            <div className="space-y-2">
              <div className="text-xs font-mono text-zinc-700 dark:text-zinc-300 font-semibold">
                Run in Bash or Zsh:
              </div>
              <CodeBlock
                code={`# Full Stack (apt/dnf/brew packages + rustup + emsdk + JoltPhysics C++)
chmod +x scripts/install_all.sh && ./scripts/install_all.sh --all

# Or Core Desktop Only (no Emscripten or Jolt C++)
chmod +x scripts/install_all.sh && ./scripts/install_all.sh --minimal`}
                label="bash · scripts/install_all.sh"
              />
            </div>

            {showShSource && (
              <CodeBlock code={UNIX_INSTALL_SH} label="bash · scripts/install_all.sh" />
            )}
          </div>
        </div>
      )}

      {/* OPTION B: MANUAL STEP-BY-STEP SETUP */}
      {installMode === 'manual' && (
        <div className="space-y-5">
          <div className="flex flex-wrap gap-1.5">
            {groups.map((grp) => {
              const active = grp === groupFilter;
              return (
                <button
                  key={grp}
                  type="button"
                  onClick={() => setGroupFilter(grp)}
                  className={`px-2.5 py-1.5 text-xs font-mono rounded border transition-colors cursor-pointer whitespace-nowrap shrink-0 ${
                    active
                      ? 'border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-500/20 dark:text-emerald-300'
                      : 'border-zinc-200 dark:border-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-900'
                  }`}
                >
                  {grp}
                </button>
              );
            })}
          </div>

          <div className="space-y-4 sm:space-y-5">
            {visibleGuides.map((guide, idx) => (
              <section
                key={guide.id}
                className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-4 sm:p-5 space-y-3"
              >
                <div className="flex flex-col sm:flex-row sm:items-baseline justify-between gap-1">
                  <h2 className="font-display text-base sm:text-lg font-semibold text-zinc-900 dark:text-zinc-100">
                    {String(idx + 1).padStart(2, '0')}. {guide.title}
                  </h2>
                  <span className="text-[11px] font-mono text-emerald-700 dark:text-emerald-400">
                    {guide.group} · {guide.target}
                  </span>
                </div>
                <p className="text-xs sm:text-sm text-zinc-600 dark:text-zinc-300">
                  {guide.summary}
                </p>
                <ul className="space-y-1 text-xs text-zinc-700 dark:text-zinc-300 list-disc pl-4">
                  {guide.steps.map((step) => (
                    <li key={step}>{step}</li>
                  ))}
                </ul>
                <CodeBlock code={guide.commands} label={`shell · ${guide.id}`} />
              </section>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

export function PlatformsPage() {
  const [activePlatform, setActivePlatform] = useState<PlatformBuildSpec['id']>('linux');

  const selected = useMemo(
    () => PLATFORM_BUILDS.find((p) => p.id === activePlatform) ?? PLATFORM_BUILDS[0],
    [activePlatform]
  );

  return (
    <div className="space-y-6">
      <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-4 sm:p-6 space-y-4">
        <div className="flex flex-wrap gap-1.5">
          {PLATFORM_BUILDS.map((plat) => {
            const active = plat.id === selected.id;
            return (
              <button
                key={plat.id}
                type="button"
                onClick={() => setActivePlatform(plat.id)}
                className={`px-2.5 py-1.5 text-xs font-mono rounded border transition-colors cursor-pointer whitespace-nowrap shrink-0 ${
                  active
                    ? 'border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-500/20 dark:text-emerald-300'
                    : 'border-zinc-200 dark:border-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-900'
                }`}
              >
                {plat.label}
              </button>
            );
          })}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
          <div className="rounded border border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#070b08] p-3 space-y-1">
            <div className="font-mono text-[11px] text-zinc-500 dark:text-zinc-400">
              GPU Backend &amp; RHI Path
            </div>
            <div className="font-mono font-medium text-emerald-700 dark:text-emerald-400">
              {selected.gpuBackend} · {selected.rhiTier}
            </div>
          </div>
          <div className="rounded border border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#070b08] p-3 space-y-1">
            <div className="font-mono text-[11px] text-zinc-500 dark:text-zinc-400">
              SDK Prerequisites
            </div>
            <div className="text-zinc-700 dark:text-zinc-200 leading-snug">
              {selected.prereqs}
            </div>
          </div>
        </div>

        <CodeBlock code={selected.commands} label={`build · ${selected.id}`} />
      </div>

      <div className="space-y-3">
        <h2 className="font-display text-base sm:text-lg font-bold text-zinc-900 dark:text-zinc-100">
          Automatic GPU RenderTier Fallback Matrix
        </h2>

        {/* Mobile stacked cards */}
        <div className="sm:hidden space-y-2.5">
          {RHI_TIER_MATRIX.map((row) => (
            <div
              key={row.tier}
              className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-3 space-y-1.5 text-xs"
            >
              <div className="font-mono font-semibold text-emerald-700 dark:text-emerald-400">
                {row.tier}
              </div>
              <div className="text-[11px] text-zinc-700 dark:text-zinc-200">
                <span className="font-mono text-zinc-500">Backends: </span>
                {row.backends}
              </div>
              <div className="text-[11px] text-zinc-600 dark:text-zinc-300">
                <span className="font-mono text-zinc-500">Pipeline: </span>
                {row.cullPath}
              </div>
              <div className="text-[11px] text-zinc-500 dark:text-zinc-400">
                {row.targets}
              </div>
            </div>
          ))}
        </div>

        {/* Desktop table */}
        <div className="hidden sm:block overflow-x-auto rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d]">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#080d09] text-zinc-500 dark:text-zinc-400 font-mono">
                <th className="py-2.5 px-4 font-medium">RenderTier</th>
                <th className="py-2.5 px-4 font-medium">Backends</th>
                <th className="py-2.5 px-4 font-medium">Culling &amp; Shader Path</th>
                <th className="py-2.5 px-4 font-medium">Target Devices</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-zinc-200 dark:divide-emerald-950/50">
              {RHI_TIER_MATRIX.map((row) => (
                <tr key={row.tier} className="align-top">
                  <td className="py-2.5 px-4 font-mono font-semibold text-emerald-700 dark:text-emerald-400 whitespace-nowrap">
                    {row.tier}
                  </td>
                  <td className="py-2.5 px-4 text-zinc-700 dark:text-zinc-200">{row.backends}</td>
                  <td className="py-2.5 px-4 font-mono text-[11px] text-zinc-600 dark:text-zinc-300">
                    {row.cullPath}
                  </td>
                  <td className="py-2.5 px-4 text-zinc-600 dark:text-zinc-400">{row.targets}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}

const CORE_CRATE_IDS = ['voodoo-core', 'voodoo-rhi', 'voodoo-gltf', 'voodoo-render'];

export function CoreApiPage() {
  const [crateFilter, setCrateFilter] = useState<string>('all');
  const [searchQuery, setSearchQuery] = useState<string>('');

  const scopedSections = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return CRATE_SECTIONS.filter(
      (sec) =>
        CORE_CRATE_IDS.includes(sec.id) &&
        (crateFilter === 'all' || sec.id === crateFilter)
    )
      .map((sec) => {
        if (!q) return sec;
        return {
          ...sec,
          items: sec.items.filter(
            (item) =>
              item.symbol.toLowerCase().includes(q) ||
              item.modulePath.toLowerCase().includes(q) ||
              item.summary.toLowerCase().includes(q) ||
              item.signature.toLowerCase().includes(q) ||
              item.params.some(
                (p) =>
                  p.name.toLowerCase().includes(q) ||
                  p.description.toLowerCase().includes(q)
              )
          ),
        };
      })
      .filter((sec) => sec.items.length > 0);
  }, [crateFilter, searchQuery]);

  return (
    <div className="space-y-5 sm:space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-3 sm:p-4">
        <div className="flex flex-wrap gap-1.5">
          {['all', ...CORE_CRATE_IDS].map((id) => {
            const active = crateFilter === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setCrateFilter(id)}
                className={`px-2.5 py-1.5 text-xs font-mono rounded border transition-colors cursor-pointer whitespace-nowrap shrink-0 ${
                  active
                    ? 'border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-500/20 dark:text-emerald-300'
                    : 'border-zinc-200 dark:border-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-900'
                }`}
              >
                {id === 'all' ? 'All Core Crates' : id}
              </button>
            );
          })}
        </div>

        <div className="relative">
          <Search className="w-3.5 h-3.5 text-zinc-400 dark:text-emerald-500/70 absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
          <input
            type="search"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Filter core symbols..."
            aria-label="Filter Core API"
            className="w-full sm:w-56 pl-8 pr-2.5 py-1.5 text-xs font-mono rounded border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-[#070b08] text-zinc-900 dark:text-zinc-100 placeholder:text-zinc-400 focus:outline-none focus:ring-1 focus:ring-emerald-500"
          />
        </div>
      </div>

      {scopedSections.length === 0 ? (
        <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-6 text-center text-xs space-y-2">
          <p className="text-zinc-600 dark:text-zinc-300">No core symbols matched "{searchQuery}".</p>
          <button
            type="button"
            onClick={() => {
              setSearchQuery('');
              setCrateFilter('all');
            }}
            className="font-mono text-emerald-700 dark:text-emerald-400 hover:underline cursor-pointer"
          >
            Reset filter
          </button>
        </div>
      ) : (
        scopedSections.map((section) => (
          <section key={section.id} className="space-y-4">
            <div className="border-b border-zinc-200 dark:border-emerald-950/70 pb-2">
              <div className="flex flex-wrap items-baseline justify-between gap-2">
                <h2 className="font-mono text-base sm:text-lg font-semibold text-emerald-700 dark:text-emerald-400">
                  {section.crateName}
                </h2>
                <span className="text-[11px] font-mono text-zinc-500 dark:text-zinc-400">
                  {section.targetSupport}
                </span>
              </div>
              <p className="text-xs text-zinc-600 dark:text-zinc-400 mt-0.5">
                {section.responsibility}
              </p>
            </div>
            <div className="space-y-4">
              {section.items.map((item) => (
                <div key={item.id} className="space-y-4">
                  <ApiItemCard item={item} />
                  {item.id === 'kinematic-custom-system' && <KinematicVsPhysicsNotice />}
                </div>
              ))}
            </div>
          </section>
        ))
      )}
    </div>
  );
}

export function PhysicsPage() {
  const physicsSection = CRATE_SECTIONS.find((s) => s.id === 'voodoo-physics-net');
  const physicsItems = physicsSection?.items.filter((i) => i.crateName === 'voodoo-physics') ?? [];

  return (
    <div className="space-y-5 sm:space-y-6">
      <div className="space-y-3">
        <h2 className="font-display text-base sm:text-lg font-bold text-zinc-900 dark:text-zinc-100">
          Runtime Motion Mode Switching (Jolt C++ &amp; Fallback)
        </h2>
        <CodeBlock code={PHYSICS_SWITCH_SNIPPET} label="rust · switchToKinematic / switchToRigidbody" />
      </div>

      <div className="space-y-4">
        {physicsItems.map((item) => (
          <ApiItemCard key={item.id} item={item} />
        ))}
      </div>
    </div>
  );
}

export function ScriptingPage() {
  const graphSection = CRATE_SECTIONS.find((s) => s.id === 'voodoo-graph');

  return (
    <div className="space-y-5 sm:space-y-6">
      {graphSection && (
        <div className="space-y-4">
          {graphSection.items.map((item) => (
            <ApiItemCard key={item.id} item={item} />
          ))}
        </div>
      )}

      <div className="space-y-3">
        <div>
          <h2 className="font-display text-base sm:text-xl font-bold text-zinc-900 dark:text-zinc-100">
            Visual Script &amp; WGSL Node Catalog
          </h2>
          <p className="text-xs sm:text-sm text-zinc-600 dark:text-zinc-400 mt-0.5">
            Every non-Exec input pin embeds an editable <span className="font-mono">PinDefault</span> compiled automatically as a WGSL literal or VM <span className="font-mono">LoadConst</span>.
          </p>
        </div>
        <NodeCatalogTable />
      </div>
    </div>
  );
}

export function NetworkingPage() {
  const netSection = CRATE_SECTIONS.find((s) => s.id === 'voodoo-physics-net');
  const netItems = netSection?.items.filter((i) => i.crateName === 'voodoo-net') ?? [];

  return (
    <div className="space-y-5 sm:space-y-6">
      <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-4 sm:p-5 space-y-3">
        <h2 className="font-display text-base sm:text-lg font-semibold text-zinc-900 dark:text-zinc-100">
          WebSocket Signaling &amp; DataChannel Wire Packets
        </h2>
        <div className="overflow-x-auto rounded border border-zinc-200 dark:border-emerald-950/70">
          <table className="w-full text-left border-collapse text-[11px] sm:text-xs">
            <thead>
              <tr className="border-b border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#080d09] text-zinc-500 dark:text-zinc-400 font-mono">
                <th className="py-2 px-3 font-medium">Packet</th>
                <th className="py-2 px-3 font-medium">Transport</th>
                <th className="py-2 px-3 font-medium">Role</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-zinc-200 dark:divide-emerald-950/50">
              {NETWORK_SIGNALS.map((sig) => (
                <tr key={sig.packet}>
                  <td className="py-2 px-3 font-mono font-medium text-emerald-700 dark:text-emerald-400 whitespace-nowrap">
                    {sig.packet}
                  </td>
                  <td className="py-2 px-3 font-mono text-zinc-600 dark:text-zinc-300 whitespace-nowrap">
                    {sig.channel}
                  </td>
                  <td className="py-2 px-3 text-zinc-600 dark:text-zinc-300">
                    {sig.payload}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      <CodeBlock code={NET_SCRIPT_SNIPPET} label="rust · granular NetEmitMask sync" />

      <div className="space-y-4">
        {netItems.map((item) => (
          <ApiItemCard key={item.id} item={item} />
        ))}
      </div>
    </div>
  );
}

export function ExamplesTerrainPage() {
  const examplesSection = CRATE_SECTIONS.find((s) => s.id === 'examples-suite');
  const demoList = examplesSection?.items[0];
  const [expandedDemo, setExpandedDemo] = useState<string | null>('07_first_person_controller');

  return (
    <div className="space-y-6">
      {demoList && (
        <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-4 sm:p-5 space-y-3">
          <div className="flex flex-col sm:flex-row sm:items-baseline justify-between gap-1">
            <h2 className="font-display text-base sm:text-lg font-semibold text-zinc-900 dark:text-zinc-100">
              {demoList.symbol}
            </h2>
            <span className="text-[11px] font-mono text-emerald-700 dark:text-emerald-400">
              Native + wasm32-unknown-emscripten
            </span>
          </div>
          <p className="text-xs sm:text-sm text-zinc-600 dark:text-zinc-300">
            {demoList.summary}
          </p>

          <div className="divide-y divide-zinc-200 dark:divide-emerald-950/60 rounded border border-zinc-200 dark:border-emerald-950/70">
            {demoList.params.map((ex) => {
              const open = expandedDemo === ex.name;
              return (
                <div key={ex.name} className="bg-zinc-50/50 dark:bg-[#070b08]">
                  <button
                    type="button"
                    onClick={() => setExpandedDemo(open ? null : ex.name)}
                    className="w-full px-3 py-2.5 flex items-center justify-between gap-2 text-left cursor-pointer hover:bg-zinc-100/80 dark:hover:bg-emerald-950/25"
                  >
                    <div className="min-w-0 flex items-center gap-2">
                      {open ? (
                        <ChevronDown className="w-3.5 h-3.5 text-emerald-600 dark:text-emerald-400 shrink-0" />
                      ) : (
                        <ChevronRight className="w-3.5 h-3.5 text-zinc-400 shrink-0" />
                      )}
                      <span className="font-mono text-xs font-medium text-zinc-900 dark:text-zinc-100 truncate">
                        {ex.name}
                      </span>
                    </div>
                    <span className="font-mono text-[10px] text-emerald-700 dark:text-emerald-400 shrink-0">
                      {ex.ty}
                    </span>
                  </button>
                  {open && (
                    <div className="px-3 pb-3 pt-1 space-y-2 border-t border-zinc-200/70 dark:border-emerald-950/50">
                      <p className="text-xs text-zinc-600 dark:text-zinc-300">{ex.description}</p>
                      <CodeBlock
                        code={`cargo run -p voodoo-editor --example ${ex.name}`}
                        label={`run · ${ex.name}`}
                      />
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}

      <TerrainSchemaPlayground />
    </div>
  );
}
