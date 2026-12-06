import { useMemo, useState } from 'react';
import { Search } from 'lucide-react';
import { NODE_CATALOG } from '../data/apiDocsData';

type GraphFilter = 'All' | 'VisualScript' | 'ShaderGraph';

export function NodeCatalogTable() {
  const [graphFilter, setGraphFilter] = useState<GraphFilter>('All');
  const [categoryFilter, setCategoryFilter] = useState<string>('All');
  const [query, setQuery] = useState<string>('');

  const categories = useMemo(() => {
    const scoped =
      graphFilter === 'All'
        ? NODE_CATALOG
        : NODE_CATALOG.filter((n) => n.graph === graphFilter);
    return ['All', ...Array.from(new Set(scoped.map((n) => n.category)))];
  }, [graphFilter]);

  const filteredNodes = useMemo(() => {
    const q = query.trim().toLowerCase();
    return NODE_CATALOG.filter((node) => {
      if (graphFilter !== 'All' && node.graph !== graphFilter) return false;
      if (categoryFilter !== 'All' && node.category !== categoryFilter) return false;
      if (!q) return true;
      const inInputs = node.inputs.some(
        (pin) =>
          pin.name.toLowerCase().includes(q) ||
          pin.ty.toLowerCase().includes(q) ||
          pin.defaultVal.toLowerCase().includes(q)
      );
      return (
        node.title.toLowerCase().includes(q) ||
        node.kind.toLowerCase().includes(q) ||
        node.category.toLowerCase().includes(q) ||
        inInputs
      );
    });
  }, [graphFilter, categoryFilter, query]);

  const handleGraphChange = (next: GraphFilter) => {
    setGraphFilter(next);
    setCategoryFilter('All');
  };

  return (
    <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] overflow-hidden">
      <div className="p-3 sm:p-4 border-b border-zinc-200 dark:border-emerald-950/70 flex flex-col lg:flex-row lg:items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1.5">
          {(['All', 'VisualScript', 'ShaderGraph'] as GraphFilter[]).map((mode) => {
            const active = graphFilter === mode;
            return (
              <button
                key={mode}
                type="button"
                onClick={() => handleGraphChange(mode)}
                className={`px-2.5 py-1.5 text-xs font-mono rounded border transition-colors cursor-pointer whitespace-nowrap shrink-0 ${
                  active
                    ? 'border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-500/20 dark:text-emerald-300'
                    : 'border-zinc-200 dark:border-zinc-800 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-zinc-900'
                }`}
              >
                {mode === 'All' ? 'All Graphs' : mode === 'VisualScript' ? 'Visual Script VM' : 'WGSL ShaderGraph'}
              </button>
            );
          })}
        </div>

        <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-2">
          <label className="sr-only" htmlFor="node-category-select">
            Filter node category
          </label>
          <select
            id="node-category-select"
            value={categoryFilter}
            onChange={(e) => setCategoryFilter(e.target.value)}
            className="px-2.5 py-1.5 text-xs font-mono rounded border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-[#070b08] text-zinc-800 dark:text-zinc-200 focus:outline-none focus:ring-1 focus:ring-emerald-500"
          >
            {categories.map((cat) => (
              <option key={cat} value={cat}>
                Category: {cat}
              </option>
            ))}
          </select>

          <div className="relative">
            <Search className="w-3.5 h-3.5 text-zinc-400 dark:text-emerald-500/70 absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter nodes or defaults..."
              aria-label="Filter node catalog"
              className="w-full sm:w-56 pl-8 pr-2.5 py-1.5 text-xs font-mono rounded border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-[#070b08] text-zinc-900 dark:text-zinc-100 placeholder:text-zinc-400 focus:outline-none focus:ring-1 focus:ring-emerald-500"
            />
          </div>
        </div>
      </div>

      {/* Compact mobile stacked rows */}
      <div className="md:hidden divide-y divide-zinc-200 dark:divide-emerald-950/60">
        {filteredNodes.length === 0 ? (
          <div className="p-6 text-center text-xs text-zinc-500 dark:text-zinc-400">
            No nodes match "{query}".{' '}
            <button
              type="button"
              onClick={() => {
                setQuery('');
                setCategoryFilter('All');
                setGraphFilter('All');
              }}
              className="text-emerald-600 dark:text-emerald-400 hover:underline font-mono cursor-pointer"
            >
              Reset
            </button>
          </div>
        ) : (
          filteredNodes.map((node) => (
            <div key={`${node.graph}-${node.kind}-${node.title}`} className="p-3 space-y-1.5">
              <div className="flex items-baseline justify-between gap-2">
                <div className="font-medium text-xs text-zinc-900 dark:text-zinc-100">
                  {node.title}
                </div>
                <span className="font-mono text-[10px] text-emerald-700 dark:text-emerald-400 shrink-0">
                  {node.graph === 'VisualScript' ? 'VM' : 'WGSL'} · {node.category}
                </span>
              </div>
              <div className="font-mono text-[11px] text-zinc-500 dark:text-zinc-400 break-all">
                {node.kind}
              </div>
              <div className="grid grid-cols-1 gap-1 pt-1 text-[11px] font-mono">
                {node.inputs.length > 0 && (
                  <div className="text-zinc-600 dark:text-zinc-300">
                    <span className="text-zinc-400">in: </span>
                    {node.inputs
                      .map((p) => `${p.name}:${p.ty}${p.defaultVal !== '-' ? `=${p.defaultVal}` : ''}`)
                      .join(', ')}
                  </div>
                )}
                {node.outputs.length > 0 && (
                  <div className="text-zinc-600 dark:text-zinc-300">
                    <span className="text-zinc-400">out: </span>
                    {node.outputs.map((p) => `${p.name}:${p.ty}`).join(', ')}
                  </div>
                )}
              </div>
            </div>
          ))
        )}
      </div>

      {/* Desktop table */}
      <div className="hidden md:block overflow-x-auto">
        <table className="w-full text-left border-collapse text-xs">
          <thead>
            <tr className="border-b border-zinc-200 dark:border-emerald-950/70 bg-zinc-50 dark:bg-[#080d09] text-zinc-500 dark:text-zinc-400 font-mono">
              <th className="py-2.5 px-4 font-medium">Node Title &amp; Rust Kind</th>
              <th className="py-2.5 px-4 font-medium">Graph · Category</th>
              <th className="py-2.5 px-4 font-medium">Input Pins (Editable PinDefault)</th>
              <th className="py-2.5 px-4 font-medium">Output Pins</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-zinc-200 dark:divide-emerald-950/50">
            {filteredNodes.length === 0 ? (
              <tr>
                <td colSpan={4} className="py-10 px-4 text-center text-zinc-500 dark:text-zinc-400">
                  No nodes match "{query}".{' '}
                  <button
                    type="button"
                    onClick={() => {
                      setQuery('');
                      setCategoryFilter('All');
                      setGraphFilter('All');
                    }}
                    className="text-emerald-600 dark:text-emerald-400 hover:underline font-medium cursor-pointer"
                  >
                    Clear filters
                  </button>
                </td>
              </tr>
            ) : (
              filteredNodes.map((node) => (
                <tr key={`${node.graph}-${node.kind}-${node.title}`} className="align-top hover:bg-zinc-50/80 dark:hover:bg-emerald-950/20">
                  <td className="py-2.5 px-4">
                    <div className="font-medium text-zinc-900 dark:text-zinc-100">{node.title}</div>
                    <div className="font-mono text-[11px] text-zinc-500 dark:text-zinc-400 mt-0.5">{node.kind}</div>
                  </td>
                  <td className="py-2.5 px-4 whitespace-nowrap text-zinc-600 dark:text-emerald-400/90 font-mono text-[11px]">
                    {node.graph === 'VisualScript' ? 'ScriptVM' : 'WGSL'} · {node.category}
                  </td>
                  <td className="py-2.5 px-4 font-mono text-[11px] tabular-nums">
                    {node.inputs.length === 0 ? (
                      <span className="text-zinc-400">None</span>
                    ) : (
                      <ul className="space-y-0.5">
                        {node.inputs.map((pin) => (
                          <li key={pin.name} className="text-zinc-700 dark:text-zinc-300">
                            <span className="text-zinc-900 dark:text-zinc-100 font-medium">{pin.name}</span>
                            <span className="text-zinc-400"> : {pin.ty}</span>
                            {pin.defaultVal !== '-' && (
                              <span className="text-emerald-600 dark:text-emerald-400"> = {pin.defaultVal}</span>
                            )}
                          </li>
                        ))}
                      </ul>
                    )}
                  </td>
                  <td className="py-2.5 px-4 font-mono text-[11px]">
                    {node.outputs.length === 0 ? (
                      <span className="text-zinc-400">Terminal Output</span>
                    ) : (
                      <ul className="space-y-0.5">
                        {node.outputs.map((pin) => (
                          <li key={pin.name} className="text-zinc-700 dark:text-zinc-300">
                            <span className="text-zinc-900 dark:text-zinc-100">{pin.name}</span>
                            <span className="text-zinc-400"> : {pin.ty}</span>
                          </li>
                        ))}
                      </ul>
                    )}
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
