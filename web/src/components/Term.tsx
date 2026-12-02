// a word with a dotted underline that explains itself on hover or tap

import { useState, type ReactNode } from 'react'
import { GLOSSARY } from '../glossary'

export default function Term({ id, children }: { id: keyof typeof GLOSSARY | string; children?: ReactNode }) {
  const entry = GLOSSARY[id]
  const [open, setOpen] = useState(false)
  if (!entry) return <>{children}</>
  return (
    <span
      className="relative inline-block cursor-help underline decoration-zinc-500 decoration-dotted underline-offset-4"
      onMouseEnter={() => setOpen(true)}
      onMouseLeave={() => setOpen(false)}
      onClick={() => setOpen((value) => !value)}
    >
      {children ?? entry.term}
      {open && (
        <span className="absolute top-full left-0 z-40 mt-2 block w-72 rounded-xl border border-ink-600 bg-ink-850 p-3 text-left text-xs leading-relaxed font-normal text-zinc-300 no-underline shadow-2xl">
          <span className="mb-1 block font-semibold text-zinc-100">{entry.term}</span>
          {entry.short}
          {entry.long && <span className="mt-1 block text-zinc-400">{entry.long}</span>}
        </span>
      )}
    </span>
  )
}
