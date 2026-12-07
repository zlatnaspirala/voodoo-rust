import { useState } from 'react';
import { Check, Copy, Terminal } from 'lucide-react';

interface CodeBlockProps {
  code: string;
  label?: string;
}

export function CodeBlock({ code, label }: CodeBlockProps) {
  const [copied, setCopied] = useState(false);

  const handleCopy = () => {
    navigator.clipboard.writeText(code);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div className="rounded-lg border border-zinc-200 dark:border-emerald-950/80 bg-zinc-950 dark:bg-[#050806] text-zinc-100 overflow-hidden">
      <div className="flex items-center justify-between px-3 py-1.5 sm:px-4 sm:py-2 border-b border-zinc-800 dark:border-emerald-950/70 bg-zinc-900/90 dark:bg-[#09100b]">
        <span className="inline-flex items-center gap-1.5 text-[11px] font-mono text-emerald-400 truncate">
          <Terminal className="w-3 h-3 shrink-0" />
          <span className="truncate">{label ?? 'shell'}</span>
        </span>
        <button
          type="button"
          onClick={handleCopy}
          className="inline-flex items-center gap-1.5 px-2.5 py-1 text-[11px] font-mono text-zinc-200 hover:text-emerald-300 bg-zinc-800/80 dark:bg-emerald-950/60 hover:bg-zinc-700 dark:hover:bg-emerald-900/60 rounded transition-colors whitespace-nowrap shrink-0 cursor-pointer"
        >
          {copied ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
          <span>{copied ? 'COPIED' : 'COPY'}</span>
        </button>
      </div>
      <pre className="p-3 sm:p-4 text-[11px] sm:text-[12.5px] leading-relaxed overflow-x-auto font-mono text-zinc-200">
        <code>{code}</code>
      </pre>
    </div>
  );
}
