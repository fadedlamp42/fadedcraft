// the server's live log (streamed over sse) with a line to type commands into

import { useMutation } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { Activity, CornerDownLeft } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { api } from '../../api'
import { Card, useToast } from '../../ui'
import Term from '../Term'

function lineClass(line: string) {
  if (line.startsWith('[console]')) return 'text-violet-300'
  if (/ERROR|Exception|FATAL|crash/i.test(line)) return 'text-red-300'
  if (/WARN/.test(line)) return 'text-amber-200/90'
  if (/Done \(|joined the game/.test(line)) return 'text-grass-300'
  if (line.startsWith('[init]') || line.startsWith('[fadedcraft]') || line.includes('mc-image-helper')) return 'text-sky-300/80'
  return 'text-zinc-400'
}

const SUGGESTIONS = ['list', 'say Hello everyone', 'op ', 'whitelist add ', 'time set day', 'weather clear', 'save-all']

export default function ServerConsole({ serverId, running }: { serverId: string; running: boolean }) {
  const [lines, setLines] = useState<string[]>([])
  const bottom = useRef<HTMLDivElement>(null)
  const [follow, setFollow] = useState(true)
  const [command, setCommand] = useState('')
  const [history, setHistory] = useState<string[]>([])
  const [cursor, setCursor] = useState(-1)
  const toast = useToast()
  useEffect(() => {
    let cancelled = false
    api.logs(serverId).then((result) => !cancelled && setLines(result.lines))
    const source = new EventSource(`/api/servers/${serverId}/logs/stream`)
    source.onmessage = (event) => setLines((all) => [...all.slice(-2500), event.data])
    return () => {
      cancelled = true
      source.close()
    }
  }, [serverId])
  useEffect(() => {
    if (follow) bottom.current?.scrollIntoView({ block: 'end' })
  }, [lines, follow])
  const send = useMutation({
    mutationFn: (text: string) => api.command(serverId, text),
    onSuccess: (_, text) => {
      setHistory((all) => [text, ...all.filter((entry) => entry !== text)].slice(0, 30))
      setCommand('')
      setCursor(-1)
    },
    onError: (error) => toast('red', String(error)),
  })
  return (
    <Card className="overflow-hidden">
      <div className="flex items-center justify-between border-b border-ink-700 px-4 py-2 text-xs text-zinc-400">
        <span className="flex items-center gap-2">
          <Activity className="size-3.5 text-grass-400" /> <Term id="console">console</Term> · {lines.length} lines
        </span>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={follow} onChange={(event) => setFollow(event.target.checked)} /> follow
        </label>
      </div>
      <div data-testid="console" className="console scrollbar-thin h-[480px] overflow-auto bg-ink-950 px-4 py-3">
        {lines.map((line, index) => (
          <div key={index} className={clsx('whitespace-pre-wrap', lineClass(line))}>
            {line}
          </div>
        ))}
        <div ref={bottom} />
      </div>
      <form
        className="flex items-center gap-2 border-t border-ink-700 bg-ink-900 px-3 py-2"
        onSubmit={(event) => {
          event.preventDefault()
          if (command.trim()) send.mutate(command)
        }}
      >
        <span className="font-mono text-sm text-grass-400">&gt;</span>
        <input
          data-testid="command"
          className="flex-1 bg-transparent font-mono text-sm text-zinc-100 outline-none placeholder:text-zinc-600"
          placeholder={running ? 'type a command, e.g. list, say hi, op YourName' : 'start the server to type commands'}
          disabled={!running || send.isPending}
          value={command}
          list="console-suggestions"
          onChange={(event) => setCommand(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'ArrowUp' && history.length) {
              const next = Math.min(cursor + 1, history.length - 1)
              setCursor(next)
              setCommand(history[next])
              event.preventDefault()
            }
            if (event.key === 'ArrowDown' && cursor >= 0) {
              const next = cursor - 1
              setCursor(next)
              setCommand(next < 0 ? '' : history[next])
              event.preventDefault()
            }
          }}
        />
        <datalist id="console-suggestions">
          {SUGGESTIONS.map((entry) => (
            <option key={entry} value={entry} />
          ))}
        </datalist>
        <button type="submit" disabled={!running} className="rounded-md p-1.5 text-zinc-400 hover:bg-ink-800 hover:text-zinc-100 disabled:opacity-40" aria-label="send">
          <CornerDownLeft className="size-4" />
        </button>
      </form>
    </Card>
  )
}
