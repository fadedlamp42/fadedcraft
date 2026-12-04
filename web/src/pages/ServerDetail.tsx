// one server: live status and how to join, what is wrong (and the fixes), the
// console, its settings and config files, and its world backups

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { Copy, Trash2, Users } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { api, isDown, type Phase } from '../api'
import ServerDiagnoses, { Repairs } from '../components/server/Diagnoses'
import RestartControl, { ScheduledBanner } from '../components/server/RestartControl'
import ServerBackups from '../components/server/ServerBackups'
import ServerConsole from '../components/server/ServerConsole'
import ForkServer from '../components/server/ForkServer'
import ServerFiles from '../components/server/ServerFiles'
import ServerPresets from '../components/server/ServerPresets'
import ServerSettings from '../components/server/ServerSettings'
import SpawnControl from '../components/server/Spawn'
import UpgradePanel from '../components/server/Upgrade'
import Term from '../components/Term'
import { Badge, Button, Card, LoaderBadge, PhaseBadge, useToast } from '../ui'

const STEPS: { phase: Phase; label: string }[] = [
  { phase: 'preparing', label: 'Container' },
  { phase: 'installing', label: 'Install' },
  { phase: 'starting', label: 'Load mods & world' },
  { phase: 'ready', label: 'Online' },
]

const TABS = ['overview', 'console', 'settings', 'files', 'backups'] as const

export default function ServerDetail() {
  const { id = '' } = useParams()
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const [tab, setTab] = useState<(typeof TABS)[number]>('overview')
  const described = useQuery({ queryKey: ['server', id], queryFn: () => api.server(id), refetchInterval: 2000 })
  const remove = useMutation({
    mutationFn: () => api.deleteServer(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['servers'] })
      navigate('/servers')
    },
  })
  if (described.isError)
    return (
      <div className="text-zinc-400">
        This server no longer exists. <Link className="text-grass-300" to="/servers">Back to servers</Link>
      </div>
    )
  if (!described.data) return <div className="text-zinc-500">Loading…</div>
  const { server, status, addresses, diagnoses } = described.data
  const reached = STEPS.findIndex((step) => step.phase === status.phase)
  const running = !isDown(status.phase)
  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-3">
            <h1 className="text-2xl font-bold tracking-tight break-words text-zinc-50 md:text-3xl">{server.name}</h1>
            <PhaseBadge phase={status.phase} testId="phase" />
          </div>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <LoaderBadge loader={server.loader} version={server.game_version} />
            {server.pack_id && (
              <Link to={`/packs/${server.pack_id}`}>
                <Badge tone="violet">pack r{server.revision}</Badge>
              </Link>
            )}
            <Badge>{server.memory} memory</Badge>
            {server.java_tag && <Badge>{server.java_tag}</Badge>}
            {status.restart_needed && <Badge tone="amber">restart to apply saved changes</Badge>}
          </div>
        </div>
        <div className="flex items-start gap-2">
          <RestartControl described={described.data} />
          <Button variant="danger" busy={remove.isPending} onClick={() => confirm(`Delete ${server.name} and its world? Its backups are kept.`) && remove.mutate()}>
            <Trash2 className="size-4" />
          </Button>
        </div>
      </header>

      {server.preview_of && (
        <Card className="border-violet-500/30 bg-violet-500/5 p-4 text-sm text-zinc-300" data-testid="preview-banner">
          This is a preview: a copy of{' '}
          <Link className="text-violet-300" to={`/servers/${server.preview_of}`}>
            the real server's
          </Link>{' '}
          world on r{server.revision}. Play it freely; the real world is untouched. Move or end it from the real server's page.
        </Card>
      )}

      <ScheduledBanner described={described.data} />

      <div className="flex gap-1 border-b border-ink-700">
        {TABS.map((name) => (
          <button
            key={name}
            data-testid={`server-tab-${name}`}
            onClick={() => setTab(name)}
            className={clsx('-mb-px border-b-2 px-4 py-2 text-sm font-medium capitalize', tab === name ? 'border-grass-400 text-zinc-50' : 'border-transparent text-zinc-400 hover:text-zinc-200')}
          >
            {name}
            {name === 'overview' && diagnoses.length > 0 && <span className="ml-1.5 inline-block size-2 rounded-full bg-red-400" />}
          </button>
        ))}
      </div>

      {tab === 'overview' && (
        <>
          <div className="grid gap-3 md:grid-cols-4">
            <Card className="p-4 md:col-span-2">
              <div className="text-xs text-zinc-500">
                <Term id="join_address">Join addresses</Term>
              </div>
              {addresses.map((entry) => (
                <button
                  key={entry.address}
                  data-testid="join-address"
                  className="mt-1 flex w-full items-center gap-2 text-left font-mono text-lg text-zinc-100 hover:text-grass-300"
                  onClick={() => {
                    navigator.clipboard?.writeText(entry.address)
                    toast('neutral', `Copied ${entry.address}`)
                  }}
                >
                  {entry.address} <Copy className="size-4" />
                  <span className="ml-auto font-sans text-xs text-zinc-500">{entry.label}</span>
                </button>
              ))}
            </Card>
            <Card className="p-4">
              <div className="flex items-center gap-1 text-xs text-zinc-500">
                <Users className="size-3.5" /> Players
              </div>
              <div className="mt-1 text-lg text-zinc-100" data-testid="players">
                {status.ping ? `${status.ping.players_online} / ${status.ping.players_max}` : '–'}
              </div>
              {status.players.length > 0 && <div className="text-xs text-zinc-400">{status.players.join(', ')}</div>}
              {status.phase === 'ready' && <SpawnControl serverId={id} players={status.players} />}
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

          <UpgradePanel described={described.data} />
          {!server.preview_of && <ForkServer server={server} />}
          <Repairs repairs={status.repairs} />
          {status.phase === 'crashed' && diagnoses.length === 0 && (
            <Card className="border-red-500/30 p-4" data-testid="crash">
              <div className="font-semibold text-red-300">{status.reason ?? 'The server stopped unexpectedly'}</div>
              <div className="mt-1 text-sm text-zinc-400">fadedcraft does not recognize this failure yet. The lines below are what the server said.</div>
              {status.error_lines.length > 0 && <pre className="console scrollbar-thin mt-2 max-h-48 overflow-auto text-red-200/80">{status.error_lines.join('\n')}</pre>}
            </Card>
          )}
          <ServerDiagnoses serverId={id} packId={server.pack_id} diagnoses={diagnoses} autofix={server.autofix} />
          <ServerConsole serverId={id} running={running} />
        </>
      )}
      {tab === 'console' && <ServerConsole serverId={id} running={running} />}
      {tab === 'settings' && (
        <div className="flex flex-col gap-4">
          <ServerSettings serverId={id} />
          <ServerPresets serverId={id} serverName={server.name} running={running} />
        </div>
      )}
      {tab === 'files' && <ServerFiles serverId={id} running={running} />}
      {tab === 'backups' && <ServerBackups serverId={id} running={running} />}
    </div>
  )
}
