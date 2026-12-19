// talking to Fade: his replies, the change cards he proposes, screenshots the
// person attaches, and the thread it all belongs to. a card does nothing until
// the person taps Apply, which goes through the app's own routes

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { History, MessageSquarePlus, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import type { Components } from 'react-markdown'
import { useLocation } from 'react-router-dom'
import { screenSnapshot, type DriveStep } from '../../fadeDrive'
import { fadeApi, FINISHED, type FadeFailure, type FadeMessage, type FadeTurn } from '../../fadeApi'
import { currentPlayer } from '../../player'
import { CardView } from './FadeCard'
import { CopyButton } from '../CopyButton'
import FadeComposer from './FadeComposer'
import FadeGhost from './FadeGhost'
import { ThreadList, ThreadTitle } from './FadeThreads'
import { imageSource } from './attachImages'
import SpookyReply, { AfterReply, countWords, revealTiming } from './SpookyReply'
import { EMOTICON_POSES, type Pose } from './sprite'

export { enterSends, MAX_MESSAGE_CHARACTERS } from './FadeComposer'

/** this device's open thread; the threads themselves live on the server */
export const CONVERSATION_KEY = 'fade-conversation'
/** Fade names a new thread in the background after his first reply; look again after this long */
const NAMING_DELAY_MS = 6000
/** how often an open chat looks for messages the app wrote into the thread by itself (a finished pre-flight and Fade's answer to it) */
export const THREAD_POLL_MS = 8000

/**
 * what an open chat shows once the thread on the server has changed without this screen sending anything:
 * the server's messages, with the ones past what this screen had seen marked fresh so they animate in.
 * `seen` is the server's messages the last time this screen and the server agreed, one string each; null means
 * "not known yet" (right after this screen's own turn), and then the server's are only recorded.
 */
export function withNewsFromServer(seen: string[] | null, server: FadeMessage[]): { messages: FadeMessage[] | null; seen: string[] } {
  const now = server.map((message) => JSON.stringify(message))
  if (seen === null || (now.length === seen.length && now.every((message, index) => message === seen[index]))) return { messages: null, seen: now }
  return { messages: server.map((message, index) => (index >= seen.length ? { ...message, fresh: true } : message)), seen: now }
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

/** a turn that failed: what broke, plainly, with the raw error one tap away (never a joke: 12-17 looked like an empty wallet) */
export function FailureNote({ sentence, failure }: { sentence: string; failure: FadeFailure }) {
  const [open, setOpen] = useState(false)
  return (
    <div className="max-w-[85%] self-start rounded-2xl border border-red-500/30 bg-red-950/30 px-3 py-2 text-sm text-red-100" data-testid="fade-failure" data-kind={failure.kind}>
      <div>{sentence}</div>
      <button type="button" className="mt-1 min-h-11 text-xs text-red-300 underline" aria-expanded={open} onClick={() => setOpen(!open)} data-testid="fade-failure-details">
        {open ? 'Hide details' : 'Details'}
      </button>
      {open && (
        <pre className="mt-1 max-h-48 overflow-auto rounded-lg bg-ink-950 p-2 text-xs break-all whitespace-pre-wrap text-zinc-300">
          {failure.kind}: {failure.detail}
        </pre>
      )}
    </div>
  )
}

function Screenshots({ images }: { images: string[] }) {
  const [large, setLarge] = useState<number | null>(null)
  return (
    <div className="mb-1 flex flex-wrap gap-1.5" data-testid="fade-message-images">
      {images.map((image, index) => (
        <button key={index} type="button" onClick={() => setLarge(large === index ? null : index)} aria-label={`Screenshot ${index + 1}`}>
          <img src={imageSource(image)} alt={`Screenshot ${index + 1}`} className={clsx('rounded-lg border border-ink-600 object-contain', large === index ? 'max-h-96 w-full' : 'max-h-32')} />
        </button>
      ))}
    </div>
  )
}

export default function FadeChat({ onClose, onDrive, onFace, initialThread, pollMs = THREAD_POLL_MS }: {
  onClose: () => void
  /** the corner takes over: he closes the chat and floats through the steps */
  onDrive?: (steps: DriveStep[]) => void
  /** an emoticon in his reply shows on his face */
  onFace?: (pose: Pose) => void
  /** a thread to open instead of this device's last one (a `?thread=` link) */
  initialThread?: string | null
  /** how often to look for what the app wrote into the thread (stories shorten it) */
  pollMs?: number
}) {
  const location = useLocation()
  const client = useQueryClient()
  const [conversationId, setConversationId] = useState<string | null>(() => initialThread ?? localStorage.getItem(CONVERSATION_KEY))
  const [messages, setMessages] = useState<FadeMessage[]>([])
  const [showThreads, setShowThreads] = useState(false)
  const [mood, setMood] = useState<FadeTurn['mood']>('ok')
  const [face, setFace] = useState<Pose | null>(null)
  const bottom = useRef<HTMLDivElement>(null)
  /** the server's messages when this screen last matched it (see withNewsFromServer) */
  const seenOnServer = useRef<string[] | null>(null)
  /** when this screen's own last turn ended: an answer from the server older than that says nothing about news */
  const ownTurnEndedAt = useRef(0)
  const thread = useQuery({ queryKey: ['fade-thread', conversationId], queryFn: () => fadeApi.thread(conversationId!), enabled: !!conversationId, retry: false })

  /** read a thread back from the log; after that the screen is the source */
  const openThread = (id: string | null) => {
    setShowThreads(false)
    setMood('ok')
    setConversationId(id)
    setMessages([])
    if (!id) {
      localStorage.removeItem(CONVERSATION_KEY)
      return
    }
    localStorage.setItem(CONVERSATION_KEY, id)
    seenOnServer.current = null
    fadeApi.conversation(id).then(
      (answer) => {
        seenOnServer.current = (answer.messages ?? []).map((message) => JSON.stringify(message))
        setMessages(answer.messages ?? [])
      },
      () => {
        localStorage.removeItem(CONVERSATION_KEY)
        setConversationId(null)
      },
    )
  }
  const opening = useRef(conversationId)
  useEffect(() => {
    if (opening.current) openThread(opening.current)
  }, [])
  useEffect(() => {
    if (!showThreads) bottom.current?.scrollIntoView?.({ block: 'end' })
  }, [messages, showThreads])

  const send = useMutation({
    mutationFn: ({ text, images }: { text: string; images: string[] }) => fadeApi.chat(text, conversationId, describePage(location.pathname), screenSnapshot(), images, currentPlayer()),
    onMutate: ({ text, images }) => {
      // this screen is about to add to the thread itself: the server's count is unknown until the turn is over
      seenOnServer.current = null
      setMessages((all) => [...all, { role: 'user', content: text, images: images.length ? images : undefined }])
    },
    onSuccess: (turn) => {
      setMood(turn.mood)
      if (turn.conversation_id !== conversationId) {
        localStorage.setItem(CONVERSATION_KEY, turn.conversation_id)
        setConversationId(turn.conversation_id)
      }
      ownTurnEndedAt.current = Date.now()
      void client.invalidateQueries({ queryKey: ['fade-conversation', turn.conversation_id] })
      const refreshThread = () => {
        void client.invalidateQueries({ queryKey: ['fade-thread', turn.conversation_id] })
        void client.invalidateQueries({ queryKey: ['fade-threads'] })
      }
      refreshThread()
      setTimeout(refreshThread, NAMING_DELAY_MS)
      // cards appear once his words have
      const delayMs = revealTiming(countWords(turn.reply)).totalMs
      const said: FadeMessage = turn.failure ? { role: 'failure', content: turn.reply, failure: turn.failure, fresh: true } : { role: 'assistant', content: turn.reply, fresh: true }
      setMessages((all) => [...all, said, ...turn.cards.map((card) => ({ role: 'card' as const, card, fresh: true, delayMs }))])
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
    onError: (error) => {
      ownTurnEndedAt.current = Date.now()
      setMood('oops')
      // the request itself failed: the app did not answer, so nothing on the server says why
      const failure: FadeFailure = { kind: 'app_unreachable', detail: String(error) }
      setMessages((all) => [...all, { role: 'failure', content: "Couldn't reach fadedcraft: the request failed before Fade could answer. Is it still running?", failure, fresh: true }])
    },
  })
  // the app writes into the thread too (a pre-flight Fade started reports back when it finishes, and he answers):
  // while the chat is open and idle, look for that and show it
  const watching = !!conversationId && !send.isPending && !showThreads
  const onServer = useQuery({ queryKey: ['fade-conversation', conversationId], queryFn: () => fadeApi.conversation(conversationId!), enabled: watching, refetchInterval: pollMs, retry: false })
  useEffect(() => {
    if (!watching || !onServer.data || onServer.isFetching || onServer.dataUpdatedAt <= ownTurnEndedAt.current) return
    const news = withNewsFromServer(seenOnServer.current, onServer.data.messages ?? [])
    seenOnServer.current = news.seen
    if (news.messages) setMessages(news.messages)
  }, [watching, onServer.data, onServer.isFetching, onServer.dataUpdatedAt])
  const applied = (outcome: string) => send.mutate({ text: `Applied: ${outcome}`, images: [] })
  // he is busy when this screen is waiting on him, or when the app started his turn (a pre-flight just finished)
  const thinking = send.isPending || (watching && onServer.data?.thinking === true)
  const pose: Pose = thinking ? 'happy' : mood === 'tired' || mood === 'oops' ? 'sad' : (face ?? 'idle')
  const iconButton = 'grid size-10 shrink-0 place-items-center rounded-lg text-zinc-400 hover:bg-ink-800'
  return (
    <div
      data-testid="fade-chat"
      className="fixed inset-0 z-40 flex h-dvh flex-col border-violet-500/30 bg-ink-900 shadow-2xl md:inset-auto md:right-6 md:bottom-6 md:h-[min(48rem,calc(100dvh-3rem))] md:w-[36rem] md:rounded-2xl md:border"
    >
      <div className="flex items-center gap-2 border-b border-ink-700 px-3 py-2">
        <FadeGhost pose={pose} pixel={2} particles={false} />
        <ThreadTitle thread={thread.data ?? null} threadId={conversationId} />
        <button onClick={() => setShowThreads((shown) => !shown)} className={clsx(iconButton, showThreads && 'bg-ink-800 text-zinc-100')} aria-label="Chats" aria-pressed={showThreads} data-testid="fade-show-threads">
          <History className="size-5" />
        </button>
        <button onClick={() => openThread(null)} className={iconButton} aria-label="New chat" data-testid="fade-new-chat">
          <MessageSquarePlus className="size-5" />
        </button>
        <button onClick={onClose} className={iconButton} aria-label="Close" data-testid="fade-close">
          <X className="size-5" />
        </button>
      </div>
      {showThreads ? (
        <ThreadList currentId={conversationId} onPick={openThread} onNew={() => openThread(null)} />
      ) : (
        <div className="scrollbar-thin flex flex-1 flex-col gap-2 overflow-y-auto p-3">
          {messages.length === 0 && (
            <div className="text-sm text-zinc-400">
              Ask me to find mods, explain what a pack or mod does, figure out why a server crashed, or set up a server. Stuck on a screen? Attach a screenshot.
            </div>
          )}
          {messages.map((message, index) =>
            message.role === 'card' ? (
              message.fresh ? (
                <AfterReply key={index} delayMs={message.delayMs ?? 0}>
                  <CardView card={message.card} onDone={applied} conversationId={conversationId} />
                </AfterReply>
              ) : (
                <CardView key={index} card={message.card} onDone={applied} conversationId={conversationId} />
              )
            ) : message.role === 'failure' ? (
              <FailureNote key={index} sentence={message.content} failure={message.failure} />
            ) : message.role === 'user' && message.content.startsWith(FINISHED) ? (
              // the app's own report, not something the person typed
              <div key={index} className="self-center rounded-full border border-ink-600 px-3 py-1 text-center text-xs text-zinc-400" data-testid="fade-app-report">
                {message.content}
              </div>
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
                  <>
                    {message.images && message.images.length > 0 && <Screenshots images={message.images} />}
                    {message.content}
                  </>
                )}
              </div>
            ),
          )}
          <div ref={bottom} />
        </div>
      )}
      {!showThreads && <FadeComposer busy={send.isPending} onSend={(text, images) => send.mutate({ text, images })} />}
    </div>
  )
}
