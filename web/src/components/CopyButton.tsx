// copying that never pretends. browsers only allow the clipboard on https or
// localhost, and fadedcraft is served over plain http on the tailnet, where
// `navigator.clipboard` is undefined and the old `?.writeText` silently did
// nothing while a toast said "Copied". here, when the clipboard cannot be used,
// the text opens as a selected block to copy by hand instead.

import { clsx } from 'clsx'
import { Copy } from 'lucide-react'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { copyText } from '../clipboard'
import { useToast } from '../ui'

const touchScreen = () => typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches

/** the text, selected, with how to copy it on this device */
export function CopyBlock({ text, onClose }: { text: string; onClose: () => void }) {
  const area = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    area.current?.focus()
    area.current?.select()
  }, [])
  const rows = Math.min(8, text.split('\n').length)
  return (
    <div
      data-testid="copy-block"
      className="mt-2 w-full rounded-lg border border-amber-500/30 bg-ink-950 p-2"
      // the block often sits inside a link or a clickable card: using it must not navigate
      onClick={(event) => {
        event.preventDefault()
        event.stopPropagation()
      }}
    >
      <textarea
        ref={area}
        readOnly
        rows={rows}
        value={text}
        onFocus={(event) => event.currentTarget.select()}
        className="w-full resize-none bg-transparent font-mono text-xs text-zinc-100 outline-none"
      />
      <div className="mt-1 flex items-center gap-2 text-[11px] text-zinc-400">
        <span className="flex-1">
          This page is not https, so the browser blocks copying. {touchScreen() ? 'Press and hold the text to copy it.' : 'It is selected: press Ctrl+C (Cmd+C on a Mac).'}
        </span>
        <button className="text-zinc-300 hover:text-zinc-100" onClick={onClose}>
          Done
        </button>
      </div>
    </div>
  )
}

/**
 * a button that copies `text`: on https it copies and says so; on http it opens
 * the text as a selected block instead. `children` is what the button shows.
 */
export function CopyButton({
  text,
  children,
  className,
  testId,
  label,
}: {
  text: string
  children?: ReactNode
  className?: string
  testId?: string
  /** what the toast calls it ("the log"); defaults to the text itself */
  label?: string
}) {
  const toast = useToast()
  const [manual, setManual] = useState(false)
  return (
    <>
      <button
        type="button"
        data-testid={testId}
        className={className}
        onClick={async (event) => {
          event.preventDefault()
          event.stopPropagation()
          if (await copyText(text)) {
            toast('neutral', `Copied ${label ?? text}`)
            return
          }
          setManual(true)
        }}
      >
        {children ?? (
          <span className={clsx('flex items-center gap-1 text-xs text-zinc-500 hover:text-zinc-300')}>
            <Copy className="size-3.5" /> copy
          </span>
        )}
      </button>
      {manual && <CopyBlock text={text} onClose={() => setManual(false)} />}
    </>
  )
}
