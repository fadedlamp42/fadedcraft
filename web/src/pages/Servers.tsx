// hosted servers, and the form that starts one from a pack revision or a plain version

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Copy, Plus, Server as ServerIcon, Users } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { api, SERVER_LOADERS, loaderLabel, type DescribedServer, type Loader } from '../api'
import { presetSummary } from '../components/server/ServerPresets'
import TargetPicker from '../components/TargetPicker'
import { Badge, Button, Card, Empty, LoaderBadge, PhaseBadge, inputClass, selectClass, useToast } from '../ui'

function NewServer({ onDone }: { onDone: () => void }) {
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const [source, setSource] = useState<'pack' | 'plain'>('pack')
  const [packId, setPackId] = useState('')
  const [name, setName] = useState('')
  const [gameVersion, setGameVersion] = useState('1.21.1')
  const [loader, setLoader] = useState<Loader>('vanilla')
  const [memory, setMemory] = useState('3G')
  const presets = useQuery({ queryKey: ['presets'], queryFn: api.presets })
  const [presetId, setPresetId] = useState('')
  const preset = presets.data?.find((candidate) => candidate.id === presetId)
  const selectedPack = packs.data?.find((pack) => pack.id === packId) ?? packs.data?.[0]
  const create = useMutation({
    mutationFn: () =>
      source === 'pack' && selectedPack
        ? api.createServer({ name: name || selectedPack.name, pack_id: selectedPack.id, memory, preset_id: preset?.id })
        : api.createServer({ name: name || `${loaderLabel(loader)} ${gameVersion}`, game_version: gameVersion, loader, memory, preset_id: preset?.id }),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['servers'] })
      onDone()
      navigate(`/servers/${result.server.id}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  return (
    <Card className="flex flex-col gap-4 p-5">
      <div className="flex items-center gap-3">
        <div className="text-lg font-semibold text-zinc-50">New server</div>
        <div className="flex rounded-lg border border-ink-600 bg-ink-800 p-0.5">
          {(['pack', 'plain'] as const).map((value) => (
            <button key={value} onClick={() => setSource(value)} className={'h-8 rounded-md px-3 text-xs font-semibold ' + (source === value ? 'bg-grass-500 text-ink-950' : 'text-zinc-400')}>
              {value === 'pack' ? 'From a pack' : 'Plain version'}
            </button>
          ))}
        </div>
      </div>
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <input className={inputClass} placeholder="Name" value={name} onChange={(event) => setName(event.target.value)} />
        {source === 'pack' ? (
          <select className={selectClass + ' col-span-2'} value={selectedPack?.id ?? ''} onChange={(event) => setPackId(event.target.value)}>
            {packs.data?.map((pack) => (
              <option key={pack.id} value={pack.id}>
                {pack.name} r{pack.latest_revision} ({pack.latest?.loader} {pack.latest?.game_version})
              </option>
            ))}
          </select>
        ) : (
          <div className="col-span-2 lg:col-span-4">
            <TargetPicker
              loaders={SERVER_LOADERS}
              loader={loader}
              gameVersion={gameVersion}
              testIds={{ version: 'server-version', loader: 'server-loader' }}
              onChange={(nextLoader, nextVersion) => {
                setLoader(nextLoader)
                setGameVersion(nextVersion)
              }}
            />
          </div>
        )}
        {(presets.data?.length ?? 0) > 0 && (
          <select data-testid="server-preset" className={selectClass} value={presetId} onChange={(event) => setPresetId(event.target.value)}>
            <option value="">Default settings</option>
            {presets.data?.map((candidate) => (
              <option key={candidate.id} value={candidate.id}>
                Preset: {candidate.name}
              </option>
            ))}
          </select>
        )}
        {!preset && (
          <select className={selectClass} value={memory} onChange={(event) => setMemory(event.target.value)}>
            {['2G', '3G', '4G', '6G', '8G'].map((value) => (
              <option key={value} value={value}>
                {value} memory
              </option>
            ))}
          </select>
        )}
      </div>
      {preset && (
        <div className="text-xs text-zinc-400" data-testid="server-preset-summary">
          Starts with {presetSummary(preset)}
        </div>
      )}
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button data-testid="start-server" variant="primary" busy={create.isPending} onClick={() => create.mutate()}>
          Start server
        </Button>
      </div>
    </Card>
  )
}

export function ServerCard({ entry }: { entry: DescribedServer }) {
  const toast = useToast()
  const { server, status } = entry
  return (
    <Link to={`/servers/${server.id}`} data-testid={`server-${server.name}`}>
      <Card className="flex h-full flex-col gap-3 p-5 transition-colors hover:border-grass-500/40">
        <div className="flex items-start justify-between gap-2">
          <div className="font-semibold text-zinc-50">{server.name}</div>
          <PhaseBadge phase={status.phase} />
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <LoaderBadge loader={server.loader} version={server.game_version} />
          {server.revision && <Badge>r{server.revision}</Badge>}
          {server.preview_of && <Badge tone="violet">preview</Badge>}
          {server.ephemeral && <Badge tone="amber">verification</Badge>}
        </div>
        <button
          className="flex items-center justify-between rounded-lg bg-ink-950 px-3 py-2 font-mono text-sm text-zinc-300 hover:text-grass-300"
          onClick={(event) => {
            event.preventDefault()
            navigator.clipboard?.writeText(entry.address)
            toast('neutral', `Copied ${entry.address}`)
          }}
        >
          {entry.address} <Copy className="size-3.5" />
        </button>
        <div className="flex items-center gap-4 text-xs text-zinc-400">
          <span className="flex items-center gap-1">
            <Users className="size-3.5" /> {status.ping ? `${status.ping.players_online}/${status.ping.players_max}` : '–'}
          </span>
          {status.ping && <span>{status.ping.latency_ms} ms</span>}
          {status.boot_seconds !== null && <span>booted in {status.boot_seconds.toFixed(1)}s</span>}
        </div>
        {status.reason && <div className="text-xs text-red-300">{status.reason}</div>}
      </Card>
    </Link>
  )
}

export default function Servers() {
  const servers = useQuery({ queryKey: ['servers'], queryFn: api.servers, refetchInterval: 3000 })
  const [creating, setCreating] = useState(false)
  return (
    <div className="flex flex-col gap-6">
      <header className="flex items-end justify-between">
        <div>
          <h1 className="text-3xl font-bold tracking-tight text-zinc-50">Servers</h1>
          <p className="mt-1 text-sm text-zinc-400">Each server is a docker container. "Online" means its log said Done and it answered a server list ping.</p>
        </div>
        <Button data-testid="new-server" variant="primary" onClick={() => setCreating(true)}>
          <Plus className="size-4" /> New server
        </Button>
      </header>
      {creating && <NewServer onDone={() => setCreating(false)} />}
      {servers.data?.length === 0 && !creating && (
        <Empty icon={<ServerIcon className="size-10" />} title="No servers running">
          Host any pack revision, or a plain Vanilla, Paper, Fabric, Forge or NeoForge server on any version.
        </Empty>
      )}
      <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
        {servers.data?.map((entry) => (
          <ServerCard key={entry.server.id} entry={entry} />
        ))}
      </div>
    </div>
  )
}
