// Fade's threads in the chat: the list drawer (newest first, a new chat, a
// link to the open one) and the title in the header, which a tap renames.
// threads live on the server (fade_threads.rs), so every device sees them

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { MessageSquarePlus } from 'lucide-react'
import { useEffect, useState } from 'react'
import { fadeApi, type FadeThread } from '../../fadeApi'
import { Button } from '../../ui'
import { CopyButton } from '../CopyButton'

/** what a thread is called in the list and the header */
export function threadName(thread: Pick<FadeThread, 'title' | 'opening'> | null | undefined): string {
  if (thread?.title) return thread.title
  if (thread?.opening) return thread.opening.length > 40 ? `${thread.opening.slice(0, 40).trimEnd()}…` : thread.opening
  return 'New chat'
}

/** "just now", "5 min ago", "3 h ago", "2 days ago", or the date */
export function whenUsed(iso: string, now: Date = new Date()): string {
  const minutes = Math.floor((now.getTime() - new Date(iso).getTime()) / 60_000)
  if (minutes < 1) return 'just now'
  if (minutes < 60) return `${minutes} min ago`
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)} h ago`
  if (minutes < 7 * 24 * 60) return `${Math.floor(minutes / (24 * 60))} day${minutes < 2 * 24 * 60 ? '' : 's'} ago`
  return new Date(iso).toLocaleDateString()
}

/** a link that opens this thread in fadedcraft on any device */
export function threadLink(id: string): string {
  return `${window.location.origin}/?thread=${encodeURIComponent(id)}`
}

export function ThreadList({ currentId, onPick, onNew }: { currentId: string | null; onPick: (id: string) => void; onNew: () => void }) {
  const threads = useQuery({ queryKey: ['fade-threads'], queryFn: fadeApi.threads })
  return (
    <div className="flex flex-1 flex-col gap-2 overflow-y-auto p-3 scrollbar-thin" data-testid="fade-threads">
      <div className="flex items-center gap-2">
        <Button variant="primary" onClick={onNew} data-testid="fade-new-chat-in-list">
          <MessageSquarePlus className="size-4" /> New chat
        </Button>
        {currentId && <CopyButton text={threadLink(currentId)} label="link to this chat" testId="fade-thread-link" />}
      </div>
      {threads.isLoading && <div className="text-sm text-zinc-500">Looking for old chats…</div>}
      {threads.data?.threads.length === 0 && <div className="text-sm text-zinc-500">No chats yet.</div>}
      {threads.data?.threads.map((thread) => (
        <button
          key={thread.id}
          onClick={() => onPick(thread.id)}
          data-testid="fade-thread"
          className={clsx(
            'flex min-h-11 flex-col items-start rounded-xl border px-3 py-2 text-left',
            thread.id === currentId ? 'border-violet-500/50 bg-violet-500/10' : 'border-ink-700 bg-ink-800 hover:border-ink-600',
          )}
        >
          <span className="text-sm text-zinc-100">{threadName(thread)}</span>
          <span className="text-[11px] text-zinc-500">
            {whenUsed(thread.last_active_at)} · {thread.messages} message{thread.messages === 1 ? '' : 's'}
          </span>
        </button>
      ))}
    </div>
  )
}

/** the open thread's name in the header; tap to rename (a renamed thread keeps its name for good) */
export function ThreadTitle({ thread, threadId }: { thread: FadeThread | null; threadId: string | null }) {
  const client = useQueryClient()
  const [editing, setEditing] = useState(false)
  const [text, setText] = useState('')
  useEffect(() => setEditing(false), [threadId])
  const rename = useMutation({
    mutationFn: (title: string) => fadeApi.renameThread(threadId!, title),
    onSuccess: (renamed) => {
      client.setQueryData(['fade-thread', renamed.id], renamed)
      void client.invalidateQueries({ queryKey: ['fade-threads'] })
      setEditing(false)
    },
  })
  if (editing && threadId) {
    return (
      <form
        className="flex-1"
        onSubmit={(event) => {
          event.preventDefault()
          if (text.trim()) rename.mutate(text.trim())
        }}
      >
        <input
          autoFocus
          data-testid="fade-rename-input"
          value={text}
          maxLength={80}
          onChange={(event) => setText(event.target.value)}
          onBlur={() => (text.trim() && text.trim() !== thread?.title ? rename.mutate(text.trim()) : setEditing(false))}
          onKeyDown={(event) => event.key === 'Escape' && setEditing(false)}
          className="w-full rounded-md border border-ink-600 bg-ink-800 px-2 py-1 text-sm text-zinc-100 outline-none focus:border-violet-500"
        />
      </form>
    )
  }
  return (
    <button
      className="min-w-0 flex-1 text-left disabled:cursor-default"
      disabled={!threadId}
      data-testid="fade-thread-title"
      title={threadId ? 'Tap to rename' : undefined}
      onClick={() => {
        setText(thread?.title ?? '')
        setEditing(true)
      }}
    >
      <div className="font-pixel text-zinc-50">Fade</div>
      <div className="truncate text-[11px] text-zinc-400">{threadName(thread)}</div>
    </button>
  )
}
