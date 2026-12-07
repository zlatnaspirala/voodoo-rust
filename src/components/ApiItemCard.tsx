import { useState } from 'react';
import { ChevronDown, ChevronRight } from 'lucide-react';
import type { ApiItem } from '../data/apiDocsData';
import { CodeBlock } from './CodeBlock';

export function KinematicVsPhysicsNotice({ compact = false }: { compact?: boolean }) {
  return (
    <div className="rounded-lg border border-amber-500/40 dark:border-amber-500/35 bg-amber-50/70 dark:bg-[#141108] p-3.5 sm:p-5 space-y-3">
      <div className="flex flex-col sm:flex-row sm:items-baseline justify-between gap-1">
        <h4 className="font-display text-sm sm:text-base font-semibold text-zinc-900 dark:text-amber-300">
          Core Note: <span className="font-mono">kinematicCustomSystem</span> is NOT Real Physics
        </h4>
        <span className="text-[11px] font-mono text-amber-700 dark:text-amber-400/90">
          voodoo-core (AABB) vs. voodoo-physics (Jolt / Ammo / Bullet)
        </span>
      </div>
      <p className="text-xs sm:text-sm text-zinc-700 dark:text-zinc-300 leading-relaxed">
        <span className="font-mono font-medium">KinematicCustomSystem</span> (<span className="font-mono">scene.kinematic</span>) lives inside{' '}
        <span className="font-mono">voodoo-core</span> for zero-dependency AABB slide, stair step-ups, and triggers. Unlike{' '}
        <strong>Jolt Physics</strong>, <strong>Ammo.js</strong>, or <strong>Bullet</strong> in <span className="font-mono">voodoo-physics</span>, it has zero mass, inertia tensors, torques, stacking, or rigid-body <span className="font-mono">switchToKinematic</span> / <span className="font-mono">switchToRigidbody</span> transitions.
      </p>

      {!compact && (
        <>
          {/* Compact mobile comparison cards */}
          <div className="sm:hidden space-y-2 text-[11px]">
            <div className="rounded border border-amber-300/60 dark:border-amber-900/60 bg-white/80 dark:bg-[#0c0a05] p-2.5 space-y-1">
              <div className="font-mono font-semibold text-zinc-900 dark:text-amber-200">
                kinematicCustomSystem (voodoo-core)
              </div>
              <div className="text-zinc-600 dark:text-zinc-300">
                Axis-separated AABB slide, stair step-up, TriggerZone overlaps, slab raycast. Zero physics deps. Best for arcade players, ortho-2D sprites &amp; SBCs.
              </div>
            </div>
            <div className="rounded border border-amber-300/60 dark:border-amber-900/60 bg-white/80 dark:bg-[#0c0a05] p-2.5 space-y-1">
              <div className="font-mono font-semibold text-zinc-900 dark:text-emerald-300">
                Jolt / Ammo / Bullet (voodoo-physics)
              </div>
              <div className="text-zinc-600 dark:text-zinc-300">
                Full rigid-body solver, convex hulls, ragdoll joints, XPBD softbodies, and runtime <span className="font-mono">switchToKinematic</span> / <span className="font-mono">switchToRigidbody</span>.
              </div>
            </div>
          </div>

          {/* Desktop matrix */}
          <div className="hidden sm:block overflow-x-auto rounded border border-amber-300/60 dark:border-amber-900/60 bg-white/80 dark:bg-[#090804]">
            <table className="w-full text-left border-collapse text-xs">
              <thead>
                <tr className="border-b border-amber-200 dark:border-amber-900/60 text-zinc-500 dark:text-zinc-400 font-mono">
                  <th className="py-2 px-3 font-medium">Capability</th>
                  <th className="py-2 px-3 font-medium text-zinc-900 dark:text-amber-200">kinematicCustomSystem (voodoo-core)</th>
                  <th className="py-2 px-3 font-medium text-zinc-900 dark:text-emerald-300">Jolt Physics (voodoo-physics)</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-amber-100 dark:divide-amber-900/40 text-zinc-700 dark:text-zinc-300">
                <tr>
                  <td className="py-2 px-3 font-medium">Simulation</td>
                  <td className="py-2 px-3">Axis-separated AABB slide &amp; slab raycast</td>
                  <td className="py-2 px-3">Rigid-body impulses, gravity, inertia &amp; XPBD softbody</td>
                </tr>
                <tr>
                  <td className="py-2 px-3 font-medium">Mode Switching</td>
                  <td className="py-2 px-3">StaticBlocker / TriggerZone / Mover roles</td>
                  <td className="py-2 px-3"><span className="font-mono">switchToKinematic()</span> ↔ <span className="font-mono">switchToRigidbody()</span></td>
                </tr>
                <tr>
                  <td className="py-2 px-3 font-medium">Best For</td>
                  <td className="py-2 px-3">Arcade chars, UI blockers, ortho-2D, low-power SBCs</td>
                  <td className="py-2 px-3">Crates, vehicles, ragdolls, cloth &amp; interactive platforms</td>
                </tr>
              </tbody>
            </table>
          </div>
        </>
      )}
    </div>
  );
}

export function ApiItemCard({ item }: { item: ApiItem }) {
  const [showParams, setShowParams] = useState(true);

  return (
    <article className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-4 sm:p-6 space-y-3.5 sm:space-y-4">
      <div className="flex flex-col sm:flex-row sm:items-baseline justify-between gap-1">
        <h4 className="font-display text-base sm:text-lg font-semibold text-zinc-900 dark:text-zinc-100">
          {item.symbol}
        </h4>
        <span className="text-[11px] font-mono text-emerald-700 dark:text-emerald-400 break-all">
          {item.kind} · {item.modulePath}
        </span>
      </div>

      <p className="text-xs sm:text-sm text-zinc-600 dark:text-zinc-300 leading-relaxed">
        {item.summary}
      </p>

      <CodeBlock code={item.signature} label={`rust · ${item.crateName}`} />

      {item.params.length > 0 && (
        <div className="space-y-2">
          <button
            type="button"
            onClick={() => setShowParams((v) => !v)}
            className="sm:hidden inline-flex items-center gap-1.5 text-[11px] font-mono text-emerald-700 dark:text-emerald-400 py-1 cursor-pointer"
          >
            {showParams ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
            <span>{showParams ? 'Hide fields & parameters' : `Show ${item.params.length} fields`}</span>
          </button>

          {showParams && (
            <>
              {/* Mobile stacked rows */}
              <div className="sm:hidden divide-y divide-zinc-200 dark:divide-emerald-950/50 rounded border border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#070b08]">
                {item.params.map((param) => (
                  <div key={param.name} className="p-2.5 space-y-0.5 text-[11px]">
                    <div className="flex items-baseline justify-between gap-2 font-mono">
                      <span className="font-semibold text-zinc-900 dark:text-zinc-100">{param.name}</span>
                      <span className="text-emerald-700 dark:text-emerald-400 truncate">{param.ty}</span>
                    </div>
                    <p className="text-zinc-600 dark:text-zinc-300 leading-snug">
                      {param.description}
                    </p>
                  </div>
                ))}
              </div>

              {/* Desktop table */}
              <div className="hidden sm:block overflow-x-auto rounded border border-zinc-200 dark:border-emerald-950/70">
                <table className="w-full text-left border-collapse text-xs">
                  <thead>
                    <tr className="border-b border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#080d09] text-zinc-500 dark:text-zinc-400 font-mono">
                      <th className="py-2 px-3 font-medium">Field / Item</th>
                      <th className="py-2 px-3 font-medium">Type / Role</th>
                      <th className="py-2 px-3 font-medium">Description</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-zinc-200 dark:divide-emerald-950/50">
                    {item.params.map((param) => (
                      <tr key={param.name} className="hover:bg-zinc-50/70 dark:hover:bg-emerald-950/15">
                        <td className="py-2 px-3 font-mono font-medium text-zinc-900 dark:text-zinc-100 whitespace-nowrap">
                          {param.name}
                        </td>
                        <td className="py-2 px-3 font-mono text-emerald-700 dark:text-emerald-400 whitespace-nowrap tabular-nums">
                          {param.ty}
                        </td>
                        <td className="py-2 px-3 text-zinc-600 dark:text-zinc-300">
                          {param.description}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </div>
      )}

      {item.example && <CodeBlock code={item.example} label="usage example" />}
    </article>
  );
}
