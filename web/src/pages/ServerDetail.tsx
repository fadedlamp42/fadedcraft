// one server: live status, its console streamed over sse, and start/stop/delete

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { Activity, Copy, Play, Square, Trash2, Users } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { api, type Phase } from '../api'
import { Badge, Button, Card, LoaderBadge, PhaseBadge, useToast } from '../ui'

const STEPS: { phase: Phase; label: string }[] = [
  { phase: 'preparing', label: 'Container' },
  { phase: 'installing', label: 'Install' },
  { phase: 'starting', label: 'Load mods & world' },
  { phase: 'ready', label: 'Online' },
]

function lineClass(line: string) {
  if (/ERROR|Exception|FATAL|crash/i.test(line)) return 'text-red-300'
  if (/WARN/.test(line)) return 'text-amber-200/90'
  if (/Done \(|joined the game/.test(line)) return 'text-grass-300'
  if (line.startsWith('[init]') || line.startsWith('[fadedcraft]') || line.includes('mc-image-helper')) return 'text-sky-300/80'
  return 'text-zinc-400'
}

function Console({ serverId }: { serverId: string }) {
  const [lines, setLines] = useState<string[]>([])
  const bottom = useRef<HTMLDivElement>(null)
  const [follow, setFollow] = useState(true)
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
  return (
    <Card className="overflow-hidden">
      <div className="flex items-center justify-between border-b border-ink-700 px-4 py-2 text-xs text-zinc-400">
        <span className="flex items-center gap-2">
          <Activity className="size-3.5 text-grass-400" /> console · {lines.length} lines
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
    </Card>
  )
}

export default function ServerDetail() {
  const { id = '' } = useParams()
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const described = useQuery({ queryKey: ['server', id], queryFn: () => api.server(id), refetchInterval: 2000 })
  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['server', id] })
    queryClient.invalidateQueries({ queryKey: ['servers'] })
  }
  const stop = useMutation({ mutationFn: () => api.stopServer(id), onSuccess: refresh })
  const start = useMutation({ mutationFn: () => api.startServer(id), onSuccess: refresh })
  const remove = useMutation({
    mutationFn: () => api.deleteServer(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['servers'] })
      navigate('/servers')
    },
  })
  if (described.isError) return <div className="text-zinc-400">This server no longer exists. <Link className="text-grass-300" to="/servers">Back to servers</Link></div>
  if (!described.data) return <div className="text-zinc-500">Loading…</div>
  const { server, status, address } = described.data
  const reached = STEPS.findIndex((step) => step.phase === status.phase)
  const running = !['stopped', 'crashed'].includes(status.phase)
  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-3">
            <h1 className="text-3xl font-bold tracking-tight text-zinc-50">{server.name}</h1>
            <PhaseBadge phase={status.phase} />
          </div>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <LoaderBadge loader={server.loader} version={server.game_version} />
            {server.pack_id && (
              <Link to={`/packs/${server.pack_id}`}>
                <Badge tone="violet">pack r{server.revision}</Badge>
              </Link>
            )}
            <Badge>{server.memory} memory</Badge>
          </div>
        </div>
        <div className="flex gap-2">
          {running ? (
            <Button data-testid="stop" busy={stop.isPending} onClick={() => stop.mutate()}>
              <Square className="size-4" /> Stop
            </Button>
          ) : (
            <Button data-testid="start" variant="primary" busy={start.isPending} onClick={() => start.mutate()}>
              <Play className="size-4" /> Start
            </Button>
          )}
          <Button variant="danger" busy={remove.isPending} onClick={() => confirm(`Delete ${server.name} and its world?`) && remove.mutate()}>
            <Trash2 className="size-4" /> Delete
          </Button>
        </div>
      </header>

      <div className="grid gap-3 md:grid-cols-4">
        <Card className="p-4 md:col-span-2">
          <div className="text-xs text-zinc-500">Join address</div>
          <button
            className="mt-1 flex items-center gap-2 font-mono text-lg text-zinc-100 hover:text-grass-300"
            onClick={() => {
              navigator.clipboard?.writeText(address)
              toast('neutral', `Copied ${address}`)
            }}
          >
            {address} <Copy className="size-4" />
          </button>
        </Card>
        <Card className="p-4">
          <div className="flex items-center gap-1 text-xs text-zinc-500">
            <Users className="size-3.5" /> Players
          </div>
          <div className="mt-1 text-lg text-zinc-100" data-testid="players">
            {status.ping ? `${status.ping.players_online} / ${status.ping.players_max}` : '–'}
          </div>
          {status.players.length > 0 && <div className="text-xs text-zinc-400">{status.players.join(', ')}</div>}
        </Card>
        <Card className="p-4">
          <div className="text-xs text-zinc-500">Server list ping</div>
          <div className="mt-1 text-lg text-zinc-100" data-testid="ping">
            {status.ping ? `${status.ping.latency_ms} ms` : 'no answer'}
          </div>
          {status.ping && <div className="truncate text-xs text-zinc-400">{status.ping.motd}</div>}
        </Card>
      </div>

      <Card className="flex items-center gap-2 p-4">
        {STEPS.map((step, index) => (
          <div key={step.phase} className="flex flex-1 items-center gap-2">
            <div
              className={clsx(
                'grid size-7 place-items-center rounded-full text-xs font-bold',
                status.phase === 'crashed' && index === Math.max(reached, 0) ? 'bg-red-500 text-ink-950' : index <= reached ? 'bg-grass-500 text-ink-950' : 'bg-ink-700 text-zinc-400',
              )}
            >
              {index + 1}
            </div>
            <span className={clsx('text-sm', index <= reached ? 'text-zinc-100' : 'text-zinc-500')}>{step.label}</span>
            {index < STEPS.length - 1 && <div className={clsx('h-px flex-1', index < reached ? 'bg-grass-500' : 'bg-ink-600')} />}
          </div>
        ))}
        {status.boot_seconds !== null && <Badge tone="green">Done in {status.boot_seconds.toFixed(2)}s</Badge>}
      </Card>

      {status.phase === 'crashed' && (
        <Card className="border-red-500/30 p-4" data-testid="crash">
          <div className="font-semibold text-red-300">{status.reason ?? 'The server stopped unexpectedly'}</div>
          {status.error_lines.length > 0 && <pre className="console scrollbar-thin mt-2 max-h-48 overflow-auto text-red-200/80">{status.error_lines.join('\n')}</pre>}
        </Card>
      )}

      <Console serverId={id} />
    </div>
  )
}
