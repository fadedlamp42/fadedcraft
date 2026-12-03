// talking to Fade: his replies, and the change cards he proposes. a card does
// nothing until the person taps Apply, which goes through the app's own routes

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { Check, Send, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import Markdown from 'react-markdown'
import { useLocation, useNavigate } from 'react-router-dom'
import { api } from '../../api'
import { bundlesApi } from '../../bundlesApi'
import { screenSnapshot, type DriveStep } from '../../fadeDrive'
import { fadeApi, type FadeCard, type FadeMessage, type FadeTurn } from '../../fadeApi'
import { Button, inputClass, useToast } from '../../ui'
import FadeGhost from './FadeGhost'
import { EMOTICON_POSES, type Pose } from './sprite'

const CONVERSATION_KEY = 'fade-conversation'

/** where the person is, in words Fade can use ("pack abc123" lets him call get_pack) */
export function describePage(pathname: string): string {
  const [, section, id] = pathname.split('/')
  if (section === 'packs' && id) return `the page for pack ${id}`
  if (section === 'servers' && id) return `the page for server ${id}`
  if (section) return `the ${section} page`
  return 'the home page'
}

/** the face an emoticon in his reply asks for (:D, ;), :3 ...), if any */
export function faceFor(reply: string): Pose | null {
  return EMOTICON_POSES.find(([pattern]) => pattern.test(reply))?.[1] ?? null
}

export function CardView({ card, onDone }: { card: FadeCard; onDone?: (outcome: string) => void }) {
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const [state, setState] = useState<'waiting' | 'applied' | 'dismissed'>('waiting')
  const apply = useMutation({
    mutationFn: async () => {
      if (card.kind === 'drive') return 'moved'
      if (card.kind === 'new_pack') {
        const made = await api.createPack({ name: card.name, game_version: card.game_version, loader: card.loader, mods: card.mods, allow_partial: true })
        if (!made.created || !made.id) throw new Error('the pack could not be made')
        const leftOutIds = made.proposal.resolution.unavailable.map((entry) => entry.project_id)
        for (const bundleId of card.bundle_ids) await bundlesApi.recordUse(made.id, bundleId, leftOutIds)
        navigate(`/packs/${made.id}`)
        return `made the pack ${card.name} (id ${made.id}, r${made.revision}, ${made.proposal.lockfile.mods.length} mods)`
      }
      if (card.kind === 'verify') {
        await api.verify(card.pack_id, card.revision)
        navigate(`/packs/${card.pack_id}`)
        return `started the pre-flight of ${card.pack_name} r${card.revision}`
      }
      if (card.kind === 'new_server') {
        const hosted = await api.createServer({ name: card.name, pack_id: card.pack_id, revision: card.revision, memory: card.memory ?? undefined })
        navigate(`/servers/${hosted.server.id}`)
        return `started the server ${hosted.server.name} (id ${hosted.server.id}) at ${hosted.addresses.map((entry) => entry.address).join(' / ')}`
      }
      if (card.kind === 'bundle_change') {
        const saved = card.bundle_id
          ? await bundlesApi.update(card.bundle_id, card.name, card.description, card.project_ids)
          : await bundlesApi.create(card.name, card.description, card.project_ids)
        return `Saved the bundle ${saved.name}`
      }
      if (card.kind === 'pack_change') {
        const result = await api.commit(card.pack_id, { add: card.edit.add, remove: card.edit.remove, message: card.edit.message ?? undefined })
        if (!result.committed) throw new Error(result.reason ?? 'the pack could not take that change')
        return `Saved as r${result.revision}`
      }
      const result = await api.saveSettings(card.server_id, { properties: card.properties, then: 'save' })
      return result.outcome
    },
    onSuccess: (outcome) => {
      setState('applied')
      toast('green', outcome)
      queryClient.invalidateQueries()
      onDone?.(outcome)
    },
    onError: (error) => toast('red', String(error)),
  })
  if (card.kind === 'drive')
    return (
      <div className="self-start rounded-xl border border-ink-600 px-3 py-1.5 text-xs text-zinc-400" data-testid="fade-card-drive">
        Floating you there: {card.steps.map((step) => step.go_to ?? step.click ?? step.type_into).filter(Boolean).join(' → ')}
      </div>
    )
  return (
    <div className="rounded-xl border border-violet-500/30 bg-violet-500/5 p-3 text-sm" data-testid={`fade-card-${card.kind}`}>
      <div className="text-zinc-200">{card.reason}</div>
      {card.kind === 'pack_change' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          {card.added.length > 0 && <div className="text-grass-300">+ {card.added.join(', ')}</div>}
          {card.removed.length > 0 && <div className="text-red-300">− {card.removed.join(', ')}</div>}
        </div>
      )}
      {card.kind === 'new_pack' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          <div className="text-zinc-300">
            New pack {card.name}: {card.loader} {card.game_version}, {card.mod_count} mods with what they need
          </div>
          {card.left_out.length > 0 && <div className="text-amber-300">left out (no file for this version): {card.left_out.join(', ')}</div>}
        </div>
      )}
      {card.kind === 'verify' && <div className="mt-1.5 text-xs text-zinc-300">Pre-flight {card.pack_name} r{card.revision}: a throwaway server boots it to prove it starts (a minute or few)</div>}
      {card.kind === 'new_server' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          <div className="text-zinc-300">
            Host {card.name} from {card.pack_name} r{card.revision}
            {card.memory ? ` with ${card.memory}` : ''}
          </div>
          <div className={card.preflight === 'passed' ? 'text-grass-300' : 'text-amber-300'} data-testid="card-preflight">
            {card.preflight === 'passed' ? 'Passed its pre-flight' : card.preflight === 'running' ? 'Pre-flight still running' : card.preflight === 'failed' ? 'Failed its pre-flight: it may crash' : 'Not pre-flighted yet: it may crash'}
          </div>
        </div>
      )}
      {card.kind === 'bundle_change' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          <div className="text-zinc-300">{card.bundle_id ? `Bundle ${card.name}` : `New bundle ${card.name}`}</div>
          {card.added.length > 0 && <div className="text-grass-300">+ {card.added.join(', ')}</div>}
          {card.removed.length > 0 && <div className="text-red-300">− {card.removed.join(', ')}</div>}
        </div>
      )}
      {card.kind === 'server_settings' && (
        <div className="mt-1.5 font-mono text-xs text-zinc-300">
          {card.server_name}: {card.properties.map(([key, value]) => `${key}=${value}`).join(', ')}
        </div>
      )}
      {state === 'waiting' ? (
        <div className="mt-2 flex gap-2">
          <Button size="sm" variant="primary" busy={apply.isPending} onClick={() => apply.mutate()} data-testid="fade-apply">
            <Check className="size-3.5" /> Apply
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setState('dismissed')}>
            No thanks
          </Button>
        </div>
      ) : (
        <div className="mt-2 text-xs text-zinc-500">{state === 'applied' ? 'Applied.' : 'Left as it was.'}</div>
      )}
    </div>
  )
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
      setMessages((all) => [...all, { role: 'assistant', content: turn.reply }, ...turn.cards.map((card) => ({ role: 'card' as const, card }))])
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
            <CardView key={index} card={message.card} onDone={(outcome) => send.mutate(`Applied: ${outcome}`)} />
          ) : (
            <div
              key={index}
              className={clsx(
                'max-w-[85%] rounded-2xl px-3 py-2 text-sm',
                message.role === 'user' ? 'self-end bg-grass-500/15 whitespace-pre-wrap text-zinc-100' : 'self-start bg-ink-800 text-zinc-200',
              )}
            >
              {message.role === 'assistant' ? (
                // his replies use light markdown (bold mod names, short lists); raw html is never rendered
                <Markdown components={{ p: ({ children }) => <p className="mb-1.5 last:mb-0">{children}</p>, ul: ({ children }) => <ul className="ml-4 list-disc">{children}</ul> }}>
                  {message.content}
                </Markdown>
              ) : (
                message.content
              )}
            </div>
          ),
        )}
        <div ref={bottom} />
      </div>
      <form
        className="flex gap-2 border-t border-ink-700 p-3"
        onSubmit={(event) => {
          event.preventDefault()
          submit()
        }}
      >
        <input data-testid="fade-input" className={inputClass + ' flex-1'} placeholder="Ask Fade…" value={draft} maxLength={2000} onChange={(event) => setDraft(event.target.value)} />
        <Button variant="primary" type="submit" disabled={!draft.trim()} busy={send.isPending} aria-label="Send" data-testid="fade-send">
          <Send className="size-4" />
        </Button>
      </form>
    </div>
  )
}
