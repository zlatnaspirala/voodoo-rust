import { useEffect, useMemo, useState } from 'react';
import { Check, Copy, Moon, Search, Sun } from 'lucide-react';
import {
  CRATE_SECTIONS,
  PLATFORM_BUILDS,
  type PlatformBuildSpec,
} from './data/apiDocsData';
import { CodeBlock } from './components/CodeBlock';
import { NodeCatalogTable } from './components/NodeCatalogTable';
import { TerrainSchemaPlayground } from './components/TerrainSchemaPlayground';

const QUICKSTART_COMMAND = 'cargo run -p lord-editor --release';

export default function App() {
  const [darkMode, setDarkMode] = useState<boolean>(false);
  const [searchQuery, setSearchQuery] = useState<string>('');
  const [activeCrateId, setActiveCrateId] = useState<string>('all');
  const [activePlatform, setActivePlatform] = useState<PlatformBuildSpec['id']>('linux');
  const [copiedQuickstart, setCopiedQuickstart] = useState<boolean>(false);

  useEffect(() => {
    const root = document.documentElement;
    if (darkMode) {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
  }, [darkMode]);

  const filteredSections = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return CRATE_SECTIONS.filter((sec) => activeCrateId === 'all' || sec.id === activeCrateId)
      .map((sec) => {
        if (!q) return sec;
        const matchingItems = sec.items.filter(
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
        );
        return { ...sec, items: matchingItems };
      })
      .filter((sec) => sec.items.length > 0);
  }, [searchQuery, activeCrateId]);

  const selectedPlatform = useMemo(
    () => PLATFORM_BUILDS.find((p) => p.id === activePlatform) ?? PLATFORM_BUILDS[0],
    [activePlatform]
  );

  const handleCopyQuickstart = () => {
    navigator.clipboard.writeText(QUICKSTART_COMMAND);
    setCopiedQuickstart(true);
    setTimeout(() => setCopiedQuickstart(false), 1500);
  };

  const totalMatches = filteredSections.reduce((sum, s) => sum + s.items.length, 0);

  return (
    <div className="min-h-screen flex flex-col bg-white dark:bg-slate-950 text-slate-900 dark:text-slate-100">
      <header className="sticky top-0 z-30 h-16 border-b border-slate-200 dark:border-slate-800 bg-white/95 dark:bg-slate-950/95 backdrop-blur">
        <div className="max-w-[1440px] mx-auto h-full px-6 sm:px-8 flex items-center justify-between gap-8">
          <a
            href="#overview"
            className="font-display font-bold text-base tracking-tight text-slate-900 dark:text-slate-100 whitespace-nowrap shrink-0"
          >
            Lord of the Engines
          </a>

          <nav
            aria-label="Primary documentation navigation"
            className="hidden md:flex items-center gap-8 text-sm font-medium text-slate-600 dark:text-slate-300"
          >
            <a href="#overview" className="hover:text-slate-950 dark:hover:text-white whitespace-nowrap shrink-0 transition-colors">
              Overview
            </a>
            <a href="#crates" className="hover:text-slate-950 dark:hover:text-white whitespace-nowrap shrink-0 transition-colors">
              Crate API
            </a>
            <a href="#nodes" className="hover:text-slate-950 dark:hover:text-white whitespace-nowrap shrink-0 transition-colors">
              Node Catalog
            </a>
            <a href="#terrain-json" className="hover:text-slate-950 dark:hover:text-white whitespace-nowrap shrink-0 transition-colors">
              Terrain JSON
            </a>
            <a href="#platforms" className="hover:text-slate-950 dark:hover:text-white whitespace-nowrap shrink-0 transition-colors">
              Platforms
            </a>
          </nav>

          <button
            type="button"
            onClick={handleCopyQuickstart}
            className="inline-flex items-center gap-2 px-3.5 py-2 text-xs sm:text-sm font-medium rounded-lg bg-blue-600 hover:bg-blue-700 text-white transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            {copiedQuickstart ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
            <span>{copiedQuickstart ? 'Copied Command' : 'Copy Run Command'}</span>
          </button>
        </div>
      </header>

      <div className="flex-1 max-w-[1440px] w-full mx-auto px-6 sm:px-8 py-8 flex flex-col lg:flex-row gap-10">
        <aside className="lg:w-64 shrink-0">
          <div className="lg:sticky lg:top-24 space-y-6">
            <div className="flex items-center justify-between gap-2 pb-4 border-b border-slate-200 dark:border-slate-800">
              <span className="text-xs font-medium text-slate-500 dark:text-slate-400">
                API Reference · v0.1
              </span>
              <button
                type="button"
                onClick={() => setDarkMode((prev) => !prev)}
                aria-label={darkMode ? 'Switch to light theme' : 'Switch to dark theme'}
                className="inline-flex items-center gap-1.5 px-2.5 py-1.5 text-xs font-medium rounded-lg border border-slate-200 dark:border-slate-800 text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-900 transition-colors cursor-pointer"
              >
                {darkMode ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
                <span>{darkMode ? 'Light' : 'Dark'}</span>
              </button>
            </div>

            <div className="space-y-2">
              <div className="relative">
                <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="search"
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  placeholder="Search structs, traits, API..."
                  aria-label="Search Crate API"
                  className="w-full pl-8 pr-3 py-2 text-xs rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900 text-slate-900 dark:text-slate-100 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-blue-600"
                />
              </div>
              {searchQuery && (
                <div className="flex items-center justify-between text-xs text-slate-500 dark:text-slate-400">
                  <span className="tabular-nums">{totalMatches} matching items</span>
                  <button
                    type="button"
                    onClick={() => setSearchQuery('')}
                    className="text-blue-600 dark:text-blue-400 hover:underline cursor-pointer"
                  >
                    Reset
                  </button>
                </div>
              )}
            </div>

            <div className="space-y-1.5">
              <div className="text-xs font-semibold text-slate-500 dark:text-slate-400 px-2 pb-1">
                Filter Crate Scope
              </div>
              <button
                type="button"
                onClick={() => setActiveCrateId('all')}
                className={`w-full text-left px-2.5 py-1.5 text-xs rounded-lg transition-colors cursor-pointer flex items-center justify-between ${
                  activeCrateId === 'all'
                    ? 'bg-blue-50 dark:bg-blue-950/50 text-blue-700 dark:text-blue-300 font-medium'
                    : 'text-slate-600 dark:text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-900'
                }`}
              >
                <span>All Crates & Examples</span>
                <span className="font-mono tabular-nums">{CRATE_SECTIONS.length}</span>
              </button>
              {CRATE_SECTIONS.map((section) => {
                const active = activeCrateId === section.id;
                return (
                  <button
                    key={section.id}
                    type="button"
                    onClick={() => setActiveCrateId(section.id)}
                    className={`w-full text-left px-2.5 py-1.5 text-xs rounded-lg transition-colors cursor-pointer flex items-center justify-between ${
                      active
                        ? 'bg-blue-50 dark:bg-blue-950/50 text-blue-700 dark:text-blue-300 font-medium'
                        : 'text-slate-600 dark:text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-900'
                    }`}
                  >
                    <span className="font-mono truncate">{section.crateName}</span>
                    <span className="font-mono tabular-nums text-[11px] opacity-75">
                      {section.items.length}
                    </span>
                  </button>
                );
              })}
            </div>

            <div className="pt-3 border-t border-slate-200 dark:border-slate-800 space-y-1.5 text-xs">
              <div className="font-semibold text-slate-500 dark:text-slate-400 px-2 pb-1">
                Quick Sections
              </div>
              <a href="#platforms" className="block px-2.5 py-1 text-slate-600 dark:text-slate-400 hover:text-slate-950 dark:hover:text-white">
                Platform Build Matrix
              </a>
              <a href="#nodes" className="block px-2.5 py-1 text-slate-600 dark:text-slate-400 hover:text-slate-950 dark:hover:text-white">
                Visual Script & WGSL Nodes
              </a>
              <a href="#terrain-json" className="block px-2.5 py-1 text-slate-600 dark:text-slate-400 hover:text-slate-950 dark:hover:text-white">
                blocking-volumes-v1 Inspector
              </a>
            </div>
          </div>
        </aside>

        <main className="flex-1 min-w-0 max-w-5xl space-y-16">
          <section id="overview" className="space-y-8 scroll-mt-24">
            <div className="space-y-3">
              <p className="text-xs font-mono text-blue-600 dark:text-blue-400">
                lord-of-the-engines · Rust Workspace API
              </p>
              <h1 className="font-display text-3xl sm:text-4xl font-bold tracking-tight text-slate-900 dark:text-slate-100">
                Single-Source WebGPU Engine &amp; Visual Scripting API
              </h1>
              <p className="text-base text-slate-600 dark:text-slate-300 max-w-3xl leading-relaxed">
                Modular pure-Rust 3D scene graph, dual-backend RHI (wgpu + Emscripten emdawnwebgpu), GPU-driven Forward+ rendering, procedural morph factory, register-based visual scripting, Jolt Physics, and <span className="font-mono text-sm">blocking-volumes-v1</span> terrain exchange.
              </p>
            </div>

            <div className="grid grid-cols-2 sm:grid-cols-4 border border-slate-200 dark:border-slate-800 rounded-xl divide-y sm:divide-y-0 sm:divide-x divide-slate-200 dark:divide-slate-800 bg-slate-50/70 dark:bg-slate-900/40">
              <div className="p-4">
                <div className="text-xs text-slate-500 dark:text-slate-400">Workspace</div>
                <div className="text-lg font-display font-semibold tabular-nums mt-0.5">11 Crates</div>
              </div>
              <div className="p-4">
                <div className="text-xs text-slate-500 dark:text-slate-400">Target Platforms</div>
                <div className="text-lg font-display font-semibold tabular-nums mt-0.5">6 Targets</div>
              </div>
              <div className="p-4">
                <div className="text-xs text-slate-500 dark:text-slate-400">GPU Pipeline</div>
                <div className="text-lg font-display font-semibold mt-0.5">Tier 1 &amp; Tier 2</div>
              </div>
              <div className="p-4">
                <div className="text-xs text-slate-500 dark:text-slate-400">Terrain Exchange</div>
                <div className="text-sm font-mono font-semibold mt-1">blocking-volumes-v1</div>
              </div>
            </div>

            <div id="platforms" className="scroll-mt-24 rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900/50 p-6 space-y-5">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                <div>
                  <h2 className="font-display text-lg font-semibold text-slate-900 dark:text-slate-100">
                    Platform Build Targets
                  </h2>
                  <p className="text-sm text-slate-600 dark:text-slate-400">
                    One shared Rust codebase compiled natively or via Emscripten WebGPU, Android NDK, and iOS XCFramework.
                  </p>
                </div>
              </div>

              <div className="flex flex-wrap gap-2">
                {PLATFORM_BUILDS.map((plat) => {
                  const active = plat.id === selectedPlatform.id;
                  return (
                    <button
                      key={plat.id}
                      type="button"
                      onClick={() => setActivePlatform(plat.id)}
                      className={`px-3 py-1.5 text-xs font-medium rounded-lg border transition-colors cursor-pointer ${
                        active
                          ? 'border-blue-600 bg-blue-600 text-white'
                          : 'border-slate-200 dark:border-slate-700 text-slate-700 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
                      }`}
                    >
                      {plat.label}
                    </button>
                  );
                })}
              </div>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-4 text-xs">
                <div className="rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/60 p-3.5 space-y-1">
                  <div className="text-slate-500 dark:text-slate-400">GPU Backend &amp; RHI Path</div>
                  <div className="font-mono font-medium text-slate-900 dark:text-slate-100">
                    {selectedPlatform.gpuBackend} · {selectedPlatform.rhiTier}
                  </div>
                </div>
                <div className="rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/60 p-3.5 space-y-1">
                  <div className="text-slate-500 dark:text-slate-400">SDK Prerequisites</div>
                  <div className="text-slate-700 dark:text-slate-200">{selectedPlatform.prereqs}</div>
                </div>
              </div>

              <CodeBlock code={selectedPlatform.commands} label={`shell · ${selectedPlatform.id}`} />
            </div>
          </section>

          <section id="crates" className="space-y-10 scroll-mt-24">
            <div className="border-b border-slate-200 dark:border-slate-800 pb-4">
              <h2 className="font-display text-2xl font-bold tracking-tight text-slate-900 dark:text-slate-100">
                Crate &amp; Module API Reference
              </h2>
              <p className="text-sm text-slate-600 dark:text-slate-400 mt-1">
                Public structs, traits, GPU passes, and progressive examples exported across the workspace.
              </p>
            </div>

            {filteredSections.length === 0 ? (
              <div className="rounded-xl border border-slate-200 dark:border-slate-800 p-8 text-center space-y-2">
                <p className="text-sm text-slate-600 dark:text-slate-300">
                  No API symbols matched "{searchQuery}".
                </p>
                <button
                  type="button"
                  onClick={() => {
                    setSearchQuery('');
                    setActiveCrateId('all');
                  }}
                  className="text-xs font-medium text-blue-600 dark:text-blue-400 hover:underline cursor-pointer"
                >
                  Clear search and crate filters
                </button>
              </div>
            ) : (
              filteredSections.map((section) => (
                <div key={section.id} id={section.id} className="space-y-5 scroll-mt-24">
                  <div className="space-y-1">
                    <div className="flex flex-wrap items-baseline justify-between gap-2">
                      <h3 className="font-mono text-lg font-semibold text-slate-900 dark:text-slate-100">
                        {section.crateName}
                      </h3>
                      <span className="text-xs text-slate-500 dark:text-slate-400">
                        {section.targetSupport}
                      </span>
                    </div>
                    <p className="text-sm text-slate-600 dark:text-slate-400">
                      {section.responsibility}
                    </p>
                  </div>

                  <div className="space-y-6">
                    {section.items.map((item) => (
                      <article
                        key={item.id}
                        className="rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900/50 p-6 space-y-4"
                      >
                        <div className="flex flex-col sm:flex-row sm:items-baseline justify-between gap-1.5">
                          <h4 className="font-display text-base font-semibold text-slate-900 dark:text-slate-100">
                            {item.symbol}
                          </h4>
                          <span className="text-xs font-mono text-slate-500 dark:text-slate-400">
                            {item.kind} · {item.modulePath}
                          </span>
                        </div>

                        <p className="text-sm text-slate-600 dark:text-slate-300 leading-relaxed">
                          {item.summary}
                        </p>

                        <CodeBlock code={item.signature} label={`rust · ${item.crateName}`} />

                        {item.params.length > 0 && (
                          <div className="overflow-x-auto rounded-lg border border-slate-200 dark:border-slate-800">
                            <table className="w-full text-left border-collapse text-xs">
                              <thead>
                                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/70 text-slate-500 dark:text-slate-400">
                                  <th className="py-2 px-3 font-medium">Field / Item</th>
                                  <th className="py-2 px-3 font-medium">Type / Role</th>
                                  <th className="py-2 px-3 font-medium">Description</th>
                                </tr>
                              </thead>
                              <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
                                {item.params.map((param) => (
                                  <tr key={param.name}>
                                    <td className="py-2 px-3 font-mono font-medium text-slate-900 dark:text-slate-100 whitespace-nowrap">
                                      {param.name}
                                    </td>
                                    <td className="py-2 px-3 font-mono text-blue-600 dark:text-blue-400 whitespace-nowrap tabular-nums">
                                      {param.ty}
                                    </td>
                                    <td className="py-2 px-3 text-slate-600 dark:text-slate-300">
                                      {param.description}
                                    </td>
                                  </tr>
                                ))}
                              </tbody>
                            </table>
                          </div>
                        )}

                        {item.example && (
                          <CodeBlock code={item.example} label="usage example" />
                        )}
                      </article>
                    ))}
                  </div>
                </div>
              ))
            )}
          </section>

          <section id="nodes" className="space-y-5 scroll-mt-24">
            <div className="border-b border-slate-200 dark:border-slate-800 pb-4">
              <h2 className="font-display text-2xl font-bold tracking-tight text-slate-900 dark:text-slate-100">
                Visual Script &amp; WGSL Node Catalog
              </h2>
              <p className="text-sm text-slate-600 dark:text-slate-400 mt-1">
                Every non-Exec input pin embeds an editable <span className="font-mono text-xs">PinDefault</span> compiled automatically as a WGSL literal or VM <span className="font-mono text-xs">LoadConst</span> when left unwired.
              </p>
            </div>
            <NodeCatalogTable />
          </section>

          <section id="terrain-json" className="space-y-5 scroll-mt-24">
            <div className="border-b border-slate-200 dark:border-slate-800 pb-4">
              <h2 className="font-display text-2xl font-bold tracking-tight text-slate-900 dark:text-slate-100">
                Terrain &amp; Blocking Volumes JSON Schema
              </h2>
              <p className="text-sm text-slate-600 dark:text-slate-400 mt-1">
                Live validation and elevation visualizer for <span className="font-mono text-xs">blocking-volumes-v1</span> documents exported from <span className="font-mono text-xs">the-beast-block</span> or <span className="font-mono text-xs">lord_gltf::terrain_json</span>.
              </p>
            </div>
            <TerrainSchemaPlayground />
          </section>

          <footer className="pt-8 border-t border-slate-200 dark:border-slate-800 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4 text-xs text-slate-500 dark:text-slate-400 pb-8">
            <span>
              Lord of the Engines · Pure-Rust WebGPU Architecture &amp; API Reference
            </span>
            <div className="flex items-center gap-6">
              <a href="#overview" className="hover:text-slate-900 dark:hover:text-slate-200">Overview</a>
              <a href="#crates" className="hover:text-slate-900 dark:hover:text-slate-200">Crates</a>
              <a href="#nodes" className="hover:text-slate-900 dark:hover:text-slate-200">Nodes</a>
              <a href="#terrain-json" className="hover:text-slate-900 dark:hover:text-slate-200">Terrain JSON</a>
            </div>
          </footer>
        </main>
      </div>
    </div>
  );
}
