// the message box under Fade's chat: words, plus up to three screenshots
// (picked with the picture button, pasted, or dropped). screenshots are
// shrunk here before sending (attachImages.ts)

import { ImagePlus, Send, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { Button } from '../../ui'
import { MAX_IMAGES, onlyImages, shrinkImage } from './attachImages'

/** the server keeps the first 2,000 characters of a message */
export const MAX_MESSAGE_CHARACTERS = 2000
/** the composer grows with its text up to about this many lines, then scrolls */
const MAX_COMPOSER_LINES = 6

/**
 * what Enter does in the composer: send, or start a new line. Shift+Enter is
 * always a new line; on a touch screen the keyboard's return key adds a line
 * and the send button sends, since phones have no Shift.
 */
export function enterSends(key: { key: string; shiftKey: boolean; isComposing?: boolean }, touch: boolean): boolean {
  return key.key === 'Enter' && !key.shiftKey && !key.isComposing && !touch
}

export default function FadeComposer({ busy, onSend }: { busy: boolean; onSend: (text: string, images: string[]) => void }) {
  const [draft, setDraft] = useState('')
  const [images, setImages] = useState<string[]>([])
  const [problem, setProblem] = useState<string | null>(null)
  const composer = useRef<HTMLTextAreaElement>(null)
  const picker = useRef<HTMLInputElement>(null)
  const touch = typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches === true
  // grow with the text, up to MAX_COMPOSER_LINES
  useEffect(() => {
    const area = composer.current
    if (!area) return
    area.style.height = 'auto'
    const line = parseFloat(getComputedStyle(area).lineHeight) || 20
    area.style.height = `${Math.min(area.scrollHeight, line * MAX_COMPOSER_LINES + 16)}px`
  }, [draft])

  const attach = async (files: File[]) => {
    const room = MAX_IMAGES - images.length
    if (!files.length) return
    setProblem(files.length > room ? `Up to ${MAX_IMAGES} pictures per message.` : null)
    try {
      const shrunk = await Promise.all(files.slice(0, Math.max(room, 0)).map(shrinkImage))
      setImages((current) => [...current, ...shrunk].slice(0, MAX_IMAGES))
    } catch {
      setProblem("That picture couldn't be read. Try a PNG or JPEG screenshot.")
    }
  }
  const submit = () => {
    const text = draft.trim()
    if ((!text && !images.length) || busy) return
    onSend(text, images)
    setDraft('')
    setImages([])
    setProblem(null)
  }
  return (
    <form
      className="flex flex-col gap-1 border-t border-ink-700 p-3"
      onSubmit={(event) => {
        event.preventDefault()
        submit()
      }}
      onDragOver={(event) => event.preventDefault()}
      onDrop={(event) => {
        event.preventDefault()
        void attach(onlyImages(event.dataTransfer.files))
      }}
    >
      {images.length > 0 && (
        <div className="flex gap-2 pb-1" data-testid="fade-attached">
          {images.map((image, index) => (
            <div key={index} className="relative">
              <img src={image} alt={`Screenshot ${index + 1}`} className="h-16 w-16 rounded-lg border border-ink-600 object-cover" />
              <button
                type="button"
                aria-label={`Remove screenshot ${index + 1}`}
                data-testid="fade-remove-image"
                onClick={() => setImages((current) => current.filter((_, position) => position !== index))}
                className="absolute -top-2 -right-2 grid size-7 place-items-center rounded-full bg-ink-700 text-zinc-200 shadow"
              >
                <X className="size-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}
      <div className="flex items-end gap-2">
        <input
          ref={picker}
          type="file"
          accept="image/*"
          multiple
          hidden
          data-testid="fade-image-input"
          onChange={(event) => {
            void attach(onlyImages(event.target.files))
            event.target.value = ''
          }}
        />
        <Button type="button" variant="ghost" aria-label="Attach a screenshot" data-testid="fade-attach" disabled={images.length >= MAX_IMAGES} onClick={() => picker.current?.click()}>
          <ImagePlus className="size-4" />
        </Button>
        <textarea
          ref={composer}
          data-testid="fade-input"
          rows={1}
          enterKeyHint={touch ? 'enter' : 'send'}
          className="scrollbar-thin min-h-10 flex-1 resize-none rounded-lg border border-ink-600 bg-ink-800 px-3 py-2 text-sm leading-5 text-zinc-100 outline-none placeholder:text-zinc-500 focus:border-grass-500 focus:ring-2 focus:ring-grass-500/20"
          placeholder={touch ? 'Ask Fade…' : 'Ask Fade… (Shift+Enter for a new line, paste a screenshot)'}
          value={draft}
          maxLength={MAX_MESSAGE_CHARACTERS}
          onChange={(event) => setDraft(event.target.value)}
          onPaste={(event) => {
            const pasted = onlyImages(event.clipboardData.files)
            if (!pasted.length) return
            event.preventDefault()
            void attach(pasted)
          }}
          onKeyDown={(event) => {
            if (enterSends(event, touch)) {
              event.preventDefault()
              submit()
            }
          }}
        />
        <Button variant="primary" type="submit" disabled={!draft.trim() && !images.length} busy={busy} aria-label="Send" data-testid="fade-send">
          <Send className="size-4" />
        </Button>
      </div>
      {problem && (
        <div className="text-[11px] text-amber-300" data-testid="fade-attach-problem">
          {problem}
        </div>
      )}
      {draft.length > MAX_MESSAGE_CHARACTERS - 200 && (
        <div className="text-right text-[11px] text-zinc-500" data-testid="fade-counter">
          {draft.length}/{MAX_MESSAGE_CHARACTERS}
        </div>
      )}
    </form>
  )
}
