import { useEffect, useMemo, useState } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Menu,
  Moon,
  Sun,
  Terminal,
  X,
} from 'lucide-react';
import { DOC_PAGES, type DocPageId } from './data/docsPagesData';
import {
  CoreApiPage,
  ExamplesTerrainPage,
  GeneralOverviewPage,
  InstallRequirementsPage,
  NetworkingPage,
  PhysicsPage,
  PlatformsPage,
  ScriptingPage,
} from './components/PageViews';

function parseHashPage(): DocPageId {
  if (typeof window === 'undefined') return 'general';
  const raw = window.location.hash.replace(/^#\/?/, '').trim() as DocPageId;
  return DOC_PAGES.some((p) => p.id === raw) ? raw : 'general';
}

export default function App() {
  const [darkMode, setDarkMode] = useState<boolean>(true);
  const [activePage, setActivePage] = useState<DocPageId>(parseHashPage);
  const [mobileMenuOpen, setMobileMenuOpen] = useState<boolean>(false);

  useEffect(() => {
    const root = document.documentElement;
    if (darkMode) {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
  }, [darkMode]);

  useEffect(() => {
    const onHashChange = () => {
      setActivePage(parseHashPage());
    };
    window.addEventListener('hashchange', onHashChange);
    window.addEventListener('popstate', onHashChange);
    return () => {
      window.removeEventListener('hashchange', onHashChange);
      window.removeEventListener('popstate', onHashChange);
    };
  }, []);

  const navigateTo = (pageId: DocPageId) => {
    setActivePage(pageId);
    setMobileMenuOpen(false);
    if (window.location.hash !== `#${pageId}`) {
      window.history.pushState(null, '', `#${pageId}`);
    }
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  const currentMeta = useMemo(
    () => DOC_PAGES.find((p) => p.id === activePage) ?? DOC_PAGES[0],
    [activePage]
  );

  const currentIndex = DOC_PAGES.findIndex((p) => p.id === activePage);
  const prevPage = currentIndex > 0 ? DOC_PAGES[currentIndex - 1] : null;
  const nextPage =
    currentIndex >= 0 && currentIndex < DOC_PAGES.length - 1
      ? DOC_PAGES[currentIndex + 1]
      : null;

  const topBarPages: DocPageId[] = ['general', 'install', 'platforms', 'core-api', 'scripting'];

  return (
    <div className="min-h-screen flex flex-col bg-zinc-50 dark:bg-[#070b08] text-zinc-900 dark:text-zinc-100 hacker-grid-bg">
      {/* Compact sticky top bar (48px mobile / 56px desktop -> <8% mobile viewport height) */}
      <header className="sticky top-0 z-30 h-12 sm:h-14 border-b border-zinc-200 dark:border-emerald-950/80 bg-white/95 dark:bg-[#070b08]/95 backdrop-blur">
        <div className="max-w-[1440px] mx-auto h-full px-3.5 sm:px-6 flex items-center justify-between gap-4 sm:gap-8">
          <div className="flex items-center gap-2.5 min-w-0">
            <button
              type="button"
              onClick={() => setMobileMenuOpen((v) => !v)}
              aria-label={mobileMenuOpen ? 'Close documentation menu' : 'Open documentation menu'}
              className="lg:hidden min-h-[36px] min-w-[36px] inline-flex items-center justify-center rounded border border-zinc-200 dark:border-emerald-950/80 text-zinc-700 dark:text-emerald-400 hover:bg-zinc-100 dark:hover:bg-emerald-950/30 cursor-pointer"
            >
              {mobileMenuOpen ? <X className="w-4 h-4" /> : <Menu className="w-4 h-4" />}
            </button>

            <button
              type="button"
              onClick={() => navigateTo('general')}
              className="inline-flex items-center gap-2 font-display font-bold text-sm sm:text-base tracking-tight text-zinc-900 dark:text-emerald-400 whitespace-nowrap shrink-0 cursor-pointer"
            >
              <Terminal className="w-4 h-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
              <span>VOODOO RUST</span>
            </button>
          </div>

          <nav
            aria-label="Primary documentation sections"
            className="hidden md:flex items-center gap-6 text-xs font-mono text-zinc-600 dark:text-zinc-300"
          >
            {topBarPages.map((pid) => {
              const meta = DOC_PAGES.find((p) => p.id === pid)!;
              const isActive = activePage === pid;
              return (
                <button
                  key={pid}
                  type="button"
                  onClick={() => navigateTo(pid)}
                  className={`whitespace-nowrap shrink-0 transition-colors cursor-pointer py-1 border-b-2 ${
                    isActive
                      ? 'text-emerald-700 dark:text-emerald-400 border-emerald-600 dark:border-emerald-400 font-semibold'
                      : 'border-transparent hover:text-zinc-950 dark:hover:text-white'
                  }`}
                >
                  {meta.shortLabel}
                </button>
              );
            })}
          </nav>

          <button
            type="button"
            onClick={() => setDarkMode((prev) => !prev)}
            aria-label={darkMode ? 'Switch to light theme' : 'Switch to dark hacker theme'}
            className="inline-flex items-center gap-1.5 px-2.5 py-1.5 text-xs font-mono rounded border border-zinc-200 dark:border-emerald-900/70 bg-white dark:bg-[#0b120d] text-zinc-800 dark:text-emerald-300 hover:bg-zinc-100 dark:hover:bg-emerald-950/40 transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            {darkMode ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
            <span>{darkMode ? 'Light' : 'Hacker'}</span>
          </button>
        </div>
      </header>

      {/* Mobile slide-down full chapter drawer */}
      {mobileMenuOpen && (
        <div className="lg:hidden border-b border-zinc-200 dark:border-emerald-950/80 bg-white dark:bg-[#09100b] px-3.5 py-3 space-y-1 z-20">
          <div className="text-[11px] font-mono text-zinc-500 dark:text-emerald-500/80 pb-1">
            Documentation Pages
          </div>
          <div className="grid grid-cols-2 gap-1.5">
            {DOC_PAGES.map((page) => {
              const active = page.id === activePage;
              return (
                <button
                  key={page.id}
                  type="button"
                  onClick={() => navigateTo(page.id)}
                  className={`text-left px-2.5 py-2 rounded border text-xs font-mono transition-colors cursor-pointer truncate ${
                    active
                      ? 'border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-500/20 dark:text-emerald-300 font-semibold'
                      : 'border-zinc-200 dark:border-emerald-950/70 text-zinc-700 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-emerald-950/30'
                  }`}
                >
                  {page.index}. {page.shortLabel}
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* Mobile compact horizontal quick-switcher strip (non-sticky so sticky cap stays <= 8%) */}
      <div className="lg:hidden border-b border-zinc-200 dark:border-emerald-950/70 bg-zinc-50/90 dark:bg-[#090f0b]/90 px-3 py-2 overflow-x-auto no-scrollbar">
        <div className="flex items-center gap-1.5 w-max">
          {DOC_PAGES.map((page) => {
            const active = page.id === activePage;
            return (
              <button
                key={page.id}
                type="button"
                onClick={() => navigateTo(page.id)}
                className={`px-2.5 py-1 text-[11px] font-mono rounded border transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                  active
                    ? 'border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-500/20 dark:text-emerald-300 font-semibold'
                    : 'border-zinc-200 dark:border-zinc-800 bg-white dark:bg-[#0b120d] text-zinc-600 dark:text-zinc-300'
                }`}
              >
                {page.index} {page.shortLabel}
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex-1 max-w-[1440px] w-full mx-auto px-3.5 sm:px-6 py-4 sm:py-8 flex flex-col lg:flex-row gap-6 lg:gap-10">
        {/* Desktop Sidebar Directory */}
        <aside className="hidden lg:block lg:w-64 shrink-0">
          <div className="sticky top-20 space-y-5">
            <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] p-3 space-y-1">
              <div className="text-[11px] font-mono text-zinc-500 dark:text-emerald-500/80 px-2 pb-1.5 border-b border-zinc-200 dark:border-emerald-950/60">
                Manual Index · 8 Pages
              </div>
              {DOC_PAGES.map((page) => {
                const active = activePage === page.id;
                return (
                  <button
                    key={page.id}
                    type="button"
                    onClick={() => navigateTo(page.id)}
                    className={`w-full text-left px-2.5 py-2 text-xs rounded transition-colors cursor-pointer flex items-center justify-between gap-2 ${
                      active
                        ? 'bg-emerald-50 dark:bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 font-semibold font-mono'
                        : 'text-zinc-600 dark:text-zinc-300 hover:bg-zinc-100 dark:hover:bg-emerald-950/25 font-mono'
                    }`}
                  >
                    <span className="truncate">
                      <span className="opacity-65 mr-1.5">{page.index}.</span>
                      {page.label}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        </aside>

        {/* Active Page Viewport */}
        <main className="flex-1 min-w-0 max-w-5xl space-y-5 sm:space-y-6">
          {activePage !== 'general' && (
            <div className="border-b border-zinc-200 dark:border-emerald-950/70 pb-3 sm:pb-4 space-y-1">
              <div className="text-[11px] font-mono text-emerald-700 dark:text-emerald-400">
                {currentMeta.index}. {currentMeta.label}
              </div>
              <h1 className="font-display text-xl sm:text-3xl font-bold tracking-tight text-zinc-900 dark:text-zinc-50">
                {currentMeta.title}
              </h1>
              <p className="text-xs sm:text-sm text-zinc-600 dark:text-zinc-400 leading-relaxed max-w-3xl">
                {currentMeta.subtitle}
              </p>
            </div>
          )}

          {activePage === 'general' && <GeneralOverviewPage onNavigate={navigateTo} />}
          {activePage === 'install' && <InstallRequirementsPage />}
          {activePage === 'platforms' && <PlatformsPage />}
          {activePage === 'core-api' && <CoreApiPage />}
          {activePage === 'physics' && <PhysicsPage />}
          {activePage === 'scripting' && <ScriptingPage />}
          {activePage === 'networking' && <NetworkingPage />}
          {activePage === 'examples-terrain' && <ExamplesTerrainPage />}

          {/* Sequential Prev / Next Page Footer */}
          <nav
            aria-label="Page pagination"
            className="pt-4 border-t border-zinc-200 dark:border-emerald-950/70 grid grid-cols-2 gap-3"
          >
            {prevPage ? (
              <button
                type="button"
                onClick={() => navigateTo(prevPage.id)}
                className="min-h-[44px] text-left rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] hover:border-emerald-500/60 px-3 py-2 transition-colors cursor-pointer"
              >
                <div className="text-[10px] font-mono text-zinc-500 dark:text-zinc-400 flex items-center gap-1">
                  <ChevronLeft className="w-3 h-3" />
                  <span>PREVIOUS</span>
                </div>
                <div className="text-xs sm:text-sm font-display font-semibold text-zinc-900 dark:text-emerald-300 truncate mt-0.5">
                  {prevPage.index}. {prevPage.shortLabel}
                </div>
              </button>
            ) : (
              <div />
            )}

            {nextPage ? (
              <button
                type="button"
                onClick={() => navigateTo(nextPage.id)}
                className="min-h-[44px] text-right rounded-lg border border-zinc-200 dark:border-emerald-950/70 bg-white dark:bg-[#0b120d] hover:border-emerald-500/60 px-3 py-2 transition-colors cursor-pointer"
              >
                <div className="text-[10px] font-mono text-zinc-500 dark:text-zinc-400 flex items-center justify-end gap-1">
                  <span>NEXT</span>
                  <ChevronRight className="w-3 h-3" />
                </div>
                <div className="text-xs sm:text-sm font-display font-semibold text-zinc-900 dark:text-emerald-300 truncate mt-0.5">
                  {nextPage.index}. {nextPage.shortLabel}
                </div>
              </button>
            ) : (
              <div />
            )}
          </nav>

          <footer className="pt-4 pb-6 border-t border-zinc-200/70 dark:border-emerald-950/50 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-2 text-[11px] font-mono text-zinc-500 dark:text-zinc-400">
            <span>Voodoo Rust (alias: voodoo) · Pure-Rust WebGPU Documentation</span>
            <div className="flex flex-wrap items-center gap-4">
              <button type="button" onClick={() => navigateTo('general')} className="hover:text-emerald-400 cursor-pointer">
                General
              </button>
              <button type="button" onClick={() => navigateTo('install')} className="hover:text-emerald-400 cursor-pointer">
                Install
              </button>
              <button type="button" onClick={() => navigateTo('platforms')} className="hover:text-emerald-400 cursor-pointer">
                Targets
              </button>
              <button type="button" onClick={() => navigateTo('scripting')} className="hover:text-emerald-400 cursor-pointer">
                Nodes
              </button>
            </div>
          </footer>
        </main>
      </div>
    </div>
  );
}
