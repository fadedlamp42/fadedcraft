// a word with a dotted underline that explains itself on hover or tap.
// the explanation renders in a portal at the end of <body>, positioned against the
// viewport: cards use backdrop-blur, which makes each card its own stacking
// context, so a popover rendered inside one was painted under the next card no
// matter its z-index (2026-12-01). in the portal nothing on the page can cover it.

import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { GLOSSARY } from '../glossary'

const POPOVER_WIDTH = 288
const MARGIN = 8

export default function Term({ id, children }: { id: keyof typeof GLOSSARY | string; children?: ReactNode }) {
  const entry = GLOSSARY[id]
  const anchor = useRef<HTMLSpanElement>(null)
  const [open, setOpen] = useState(false)
  const [position, setPosition] = useState({ top: 0, left: 0 })
  useLayoutEffect(() => {
    if (!open || !anchor.current) return
    const box = anchor.current.getBoundingClientRect()
    // keep the popover on screen: clamp to the viewport's right edge
    const left = Math.max(MARGIN, Math.min(box.left, window.innerWidth - POPOVER_WIDTH - MARGIN))
    setPosition({ top: box.bottom + MARGIN, left })
  }, [open])
  if (!entry) return <>{children}</>
  return (
    <span
      ref={anchor}
      data-testid={`term-${id}`}
      className="cursor-help underline decoration-zinc-500 decoration-dotted underline-offset-4"
      onMouseEnter={() => setOpen(true)}
      onMouseLeave={() => setOpen(false)}
      onClick={() => setOpen((value) => !value)}
    >
      {children ?? entry.term}
      {open &&
        createPortal(
          <span
            role="tooltip"
            data-testid="term-popover"
            style={{ top: position.top, left: position.left, width: POPOVER_WIDTH }}
            className="fixed z-[1000] block rounded-xl border border-ink-600 bg-ink-850 p-3 text-left text-xs leading-relaxed font-normal text-zinc-300 shadow-2xl"
          >
            <span className="mb-1 block font-semibold text-zinc-100">{entry.term}</span>
            {entry.short}
            {entry.long && <span className="mt-1 block text-zinc-400">{entry.long}</span>}
          </span>,
          document.body,
        )}
    </span>
  )
}
