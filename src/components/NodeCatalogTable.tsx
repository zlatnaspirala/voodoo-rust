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
    <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900/50 overflow-hidden">
      <div className="p-5 border-b border-slate-200 dark:border-slate-800 flex flex-col lg:flex-row lg:items-center justify-between gap-4">
        <div className="flex flex-wrap items-center gap-2">
          {(['All', 'VisualScript', 'ShaderGraph'] as GraphFilter[]).map((mode) => {
            const active = graphFilter === mode;
            return (
              <button
                key={mode}
                type="button"
                onClick={() => handleGraphChange(mode)}
                className={`px-3 py-1.5 text-xs font-medium rounded-lg border transition-colors cursor-pointer ${
                  active
                    ? 'border-blue-600 bg-blue-600 text-white'
                    : 'border-slate-200 dark:border-slate-700 text-slate-700 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
                }`}
              >
                {mode === 'All' ? 'All Graphs' : mode === 'VisualScript' ? 'Visual Script VM' : 'WGSL ShaderGraph'}
              </button>
            );
          })}
        </div>

        <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-2.5">
          <label className="sr-only" htmlFor="node-category-select">
            Filter node category
          </label>
          <select
            id="node-category-select"
            value={categoryFilter}
            onChange={(e) => setCategoryFilter(e.target.value)}
            className="px-3 py-1.5 text-xs rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-950 text-slate-800 dark:text-slate-200 focus:outline-none focus:ring-2 focus:ring-blue-600"
          >
            {categories.map((cat) => (
              <option key={cat} value={cat}>
                Category: {cat}
              </option>
            ))}
          </select>

          <div className="relative">
            <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter nodes or pin defaults..."
              aria-label="Filter node catalog"
              className="w-full sm:w-60 pl-8 pr-3 py-1.5 text-xs rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-950 text-slate-900 dark:text-slate-100 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-blue-600"
            />
          </div>
        </div>
      </div>

      <div className="overflow-x-auto">
        <table className="w-full text-left border-collapse text-xs sm:text-[13px]">
          <thead>
            <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-950/70 text-slate-500 dark:text-slate-400">
              <th className="py-3 px-4 font-medium">Node Title & Rust Kind</th>
              <th className="py-3 px-4 font-medium">Graph · Category</th>
              <th className="py-3 px-4 font-medium">Input Pins (Editable PinDefault)</th>
              <th className="py-3 px-4 font-medium">Output Pins</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
            {filteredNodes.length === 0 ? (
              <tr>
                <td colSpan={4} className="py-10 px-4 text-center text-slate-500 dark:text-slate-400">
                  No nodes match "{query}".{' '}
                  <button
                    type="button"
                    onClick={() => {
                      setQuery('');
                      setCategoryFilter('All');
                      setGraphFilter('All');
                    }}
                    className="text-blue-600 dark:text-blue-400 hover:underline font-medium cursor-pointer"
                  >
                    Clear filters
                  </button>
                </td>
              </tr>
            ) : (
              filteredNodes.map((node) => (
                <tr key={`${node.graph}-${node.kind}-${node.title}`} className="align-top hover:bg-slate-50/70 dark:hover:bg-slate-900/40">
                  <td className="py-3 px-4">
                    <div className="font-medium text-slate-900 dark:text-slate-100">{node.title}</div>
                    <div className="font-mono text-xs text-slate-500 dark:text-slate-400 mt-0.5">{node.kind}</div>
                  </td>
                  <td className="py-3 px-4 whitespace-nowrap text-slate-600 dark:text-slate-300 font-mono text-xs">
                    {node.graph === 'VisualScript' ? 'ScriptVM' : 'WGSL'} · {node.category}
                  </td>
                  <td className="py-3 px-4 font-mono text-xs tabular-nums">
                    {node.inputs.length === 0 ? (
                      <span className="text-slate-400">None</span>
                    ) : (
                      <ul className="space-y-1">
                        {node.inputs.map((pin) => (
                          <li key={pin.name} className="text-slate-700 dark:text-slate-300">
                            <span className="text-slate-900 dark:text-slate-100 font-medium">{pin.name}</span>
                            <span className="text-slate-400"> : {pin.ty}</span>
                            {pin.defaultVal !== '-' && (
                              <span className="text-blue-600 dark:text-blue-400"> = {pin.defaultVal}</span>
                            )}
                          </li>
                        ))}
                      </ul>
                    )}
                  </td>
                  <td className="py-3 px-4 font-mono text-xs">
                    {node.outputs.length === 0 ? (
                      <span className="text-slate-400">Terminal Output</span>
                    ) : (
                      <ul className="space-y-1">
                        {node.outputs.map((pin) => (
                          <li key={pin.name} className="text-slate-700 dark:text-slate-300">
                            <span className="text-slate-900 dark:text-slate-100">{pin.name}</span>
                            <span className="text-slate-400"> : {pin.ty}</span>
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
