// talking to Fade: his replies, and the change cards he proposes. a card does
// nothing until the person taps Apply, which goes through the app's own routes

import { useMutation } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { Send, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import type { Components } from 'react-markdown'
import { useLocation } from 'react-router-dom'
import { screenSnapshot, type DriveStep } from '../../fadeDrive'
import { fadeApi, type FadeMessage, type FadeTurn } from '../../fadeApi'
import { CardView } from './FadeCard'
import { Button } from '../../ui'
import { CopyButton } from '../CopyButton'
import FadeGhost from './FadeGhost'
import SpookyReply, { AfterReply, countWords, revealTiming } from './SpookyReply'
import { EMOTICON_POSES, type Pose } from './sprite'

const CONVERSATION_KEY = 'fade-conversation'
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

/** where the person is, in words Fade can use ("pack abc123" lets him call get_pack) */
export function describePage(pathname: string): string {
  const [, section, id] = pathname.split('/')
  if (section === 'packs' && id) return `the page for pack ${id}`
  if (section === 'servers' && id) return `the page for server ${id}`
  if (section) return `the ${section} page`
  return 'the home page'
}

/** his replies use light markdown (bold mod names, short lists); raw html is never rendered */
const replyComponents: Components = {
  p: ({ children }) => <p className="mb-1.5 last:mb-0">{children}</p>,
  ul: ({ children }) => <ul className="ml-4 list-disc">{children}</ul>,
}

/** the face an emoticon in his reply asks for (:D, ;), :3 ...), if any */
export function faceFor(reply: string): Pose | null {
  return EMOTICON_POSES.find(([pattern]) => pattern.test(reply))?.[1] ?? null
}

export default function FadeChat({ onClose, onDrive, onFace }: {
  onClose: () => void
  /** the corner takes over: he closes the chat and floats through the steps */
  onDrive?: (steps: DriveStep[]) => void
  /** an emoticon in his reply shows on his face */
  onFace?: (pose: Pose) => void
}) {
  const location = useLocation()
  const [conversationId, setConversationId] = useState<string | null>(() => localStorage.getItem(CONVERSATION_KEY))
  const [messages, setMessages] = useState<FadeMessage[]>([])
  const [draft, setDraft] = useState('')
  const [mood, setMood] = useState<FadeTurn['mood']>('ok')
  const [face, setFace] = useState<Pose | null>(null)
  const bottom = useRef<HTMLDivElement>(null)
  const composer = useRef<HTMLTextAreaElement>(null)
  const touch = typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches === true
  // grow with the text, up to MAX_COMPOSER_LINES
  useEffect(() => {
    const area = composer.current
    if (!area) return
    area.style.height = 'auto'
    const line = parseFloat(getComputedStyle(area).lineHeight) || 20
    area.style.height = `${Math.min(area.scrollHeight, line * MAX_COMPOSER_LINES + 16)}px`
  }, [draft])
  // the conversation is read back from the log once, when the chat opens; after that the screen is the source
  const initialConversation = useRef(conversationId)
  useEffect(() => {
    const id = initialConversation.current
    if (!id) return
    fadeApi.conversation(id).then((answer) => setMessages(answer.messages ?? []), () => setConversationId(null))
  }, [])
  useEffect(() => {
    bottom.current?.scrollIntoView?.({ block: 'end' })
  }, [messages])
  const send = useMutation({
    mutationFn: (text: string) => fadeApi.chat(text, conversationId, describePage(location.pathname), screenSnapshot()),
    onMutate: (text) => setMessages((all) => [...all, { role: 'user', content: text }]),
    onSuccess: (turn) => {
      setMood(turn.mood)
      if (turn.conversation_id !== conversationId) {
        localStorage.setItem(CONVERSATION_KEY, turn.conversation_id)
        setConversationId(turn.conversation_id)
      }
      // cards appear once his words have
      const delayMs = revealTiming(countWords(turn.reply)).totalMs
      setMessages((all) => [...all, { role: 'assistant', content: turn.reply, fresh: true }, ...turn.cards.map((card) => ({ role: 'card' as const, card, fresh: true, delayMs }))])
      const madeFace = faceFor(turn.reply)
      if (madeFace) {
        setFace(madeFace)
        onFace?.(madeFace)
        setTimeout(() => setFace(null), 2500)
      }
      const driving = turn.cards.find((card) => card.kind === 'drive')
      // a beat to read his reply, then he takes over
      if (driving && driving.kind === 'drive') setTimeout(() => onDrive?.(driving.steps), 900)
    },
    onError: () => {
      setMood('oops')
      setMessages((all) => [...all, { role: 'assistant', content: "Oops, I couldn't reach my ghost brain. Is fadedcraft still running?" }])
    },
  })
  const pose: Pose = send.isPending ? 'happy' : mood === 'tired' || mood === 'oops' ? 'sad' : (face ?? 'idle')
  const submit = () => {
    const text = draft.trim()
    if (!text || send.isPending) return
    setDraft('')
    send.mutate(text)
  }
  return (
    <div
      data-testid="fade-chat"
      className="fixed inset-x-0 bottom-0 z-40 flex h-[78vh] flex-col rounded-t-2xl border border-violet-500/30 bg-ink-900 shadow-2xl md:inset-x-auto md:right-6 md:bottom-6 md:h-[34rem] md:w-[24rem] md:rounded-2xl"
    >
      <div className="flex items-center gap-3 border-b border-ink-700 px-4 py-2">
        <FadeGhost pose={pose} pixel={2} particles={false} />
        <div className="flex-1">
          <div className="font-pixel text-zinc-50">Fade</div>
          <div className="text-[11px] text-zinc-500">{send.isPending ? 'thinking…' : 'proposes; you tap Apply'}</div>
        </div>
        <button onClick={onClose} className="grid size-10 place-items-center rounded-lg text-zinc-400 hover:bg-ink-800" aria-label="Close" data-testid="fade-close">
          <X className="size-5" />
        </button>
      </div>
      <div className="scrollbar-thin flex flex-1 flex-col gap-2 overflow-y-auto p-3">
        {messages.length === 0 && (
          <div className="text-sm text-zinc-400">
            Hi! Ask me to find mods, explain what a pack does, figure out why a server crashed, or set up a new server.
          </div>
        )}
        {messages.map((message, index) =>
          message.role === 'card' ? (
            message.fresh ? (
              <AfterReply key={index} delayMs={message.delayMs ?? 0}>
                <CardView card={message.card} onDone={(outcome) => send.mutate(`Applied: ${outcome}`)} />
              </AfterReply>
            ) : (
              <CardView key={index} card={message.card} onDone={(outcome) => send.mutate(`Applied: ${outcome}`)} />
            )
          ) : (
            <div
              key={index}
              className={clsx(
                'max-w-[85%] rounded-2xl px-3 py-2 text-sm',
                message.role === 'user' ? 'self-end bg-grass-500/15 whitespace-pre-wrap text-zinc-100' : 'self-start bg-ink-800 text-zinc-200',
              )}
            >
              {message.role === 'assistant' ? (
                <>
                  <SpookyReply content={message.content} fresh={message.fresh === true} components={replyComponents} />
                  <div className="mt-1 flex justify-end">
                    <CopyButton text={message.content} label="Fade's reply" testId="fade-copy" />
                  </div>
                </>
              ) : (
                message.content
              )}
            </div>
          ),
        )}
        <div ref={bottom} />
      </div>
      <form
        className="flex flex-col gap-1 border-t border-ink-700 p-3"
        onSubmit={(event) => {
          event.preventDefault()
          submit()
        }}
      >
        <div className="flex items-end gap-2">
          <textarea
            ref={composer}
            data-testid="fade-input"
            rows={1}
            enterKeyHint={touch ? 'enter' : 'send'}
            className="scrollbar-thin min-h-10 flex-1 resize-none rounded-lg border border-ink-600 bg-ink-800 px-3 py-2 text-sm leading-5 text-zinc-100 outline-none placeholder:text-zinc-500 focus:border-grass-500 focus:ring-2 focus:ring-grass-500/20"
            placeholder={touch ? 'Ask Fade…' : 'Ask Fade… (Shift+Enter for a new line)'}
            value={draft}
            maxLength={MAX_MESSAGE_CHARACTERS}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (enterSends(event, touch)) {
                event.preventDefault()
                submit()
              }
            }}
          />
          <Button variant="primary" type="submit" disabled={!draft.trim()} busy={send.isPending} aria-label="Send" data-testid="fade-send">
            <Send className="size-4" />
          </Button>
        </div>
        {draft.length > MAX_MESSAGE_CHARACTERS - 200 && (
          <div className="text-right text-[11px] text-zinc-500" data-testid="fade-counter">
            {draft.length}/{MAX_MESSAGE_CHARACTERS}
          </div>
        )}
      </form>
    </div>
  )
}
