// every pack, and the form that makes a new one

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Boxes, Plus } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { api, MOD_LOADERS, loaderLabel, type Loader } from '../api'
import { Button, Card, Empty, LoaderBadge, VerificationBadge, inputClass, selectClass, useToast } from '../ui'
import { useTargetPack } from './Discover'

function NewPack({ onDone }: { onDone: () => void }) {
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const [, setTarget] = useTargetPack()
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const [gameVersion, setGameVersion] = useState('1.21.1')
  const [loader, setLoader] = useState<Loader>('fabric')
  const versions = useQuery({ queryKey: ['game-versions'], queryFn: api.gameVersions, staleTime: Infinity })
  const create = useMutation({
    mutationFn: () => api.createPack({ name, description, game_version: gameVersion, loader }),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      if (result.created && result.id) {
        setTarget(result.id)
        toast('green', `Created ${name}: now pick its mods`)
        onDone()
        navigate('/discover')
      }
    },
    onError: (error) => toast('red', String(error)),
  })
  return (
    <Card className="flex flex-col gap-4 p-5">
      <div className="text-lg font-semibold text-zinc-50">New pack</div>
      <div className="grid grid-cols-2 gap-3">
        <input data-testid="pack-name" className={inputClass} placeholder="Name, e.g. Cozy Survival" value={name} onChange={(event) => setName(event.target.value)} />
        <input className={inputClass} placeholder="Description (optional)" value={description} onChange={(event) => setDescription(event.target.value)} />
        <select data-testid="pack-version" className={selectClass} value={gameVersion} onChange={(event) => setGameVersion(event.target.value)}>
          {versions.data?.slice(0, 60).map((version) => (
            <option key={version.version}>{version.version}</option>
          ))}
        </select>
        <select data-testid="pack-loader" className={selectClass} value={loader} onChange={(event) => setLoader(event.target.value as Loader)}>
          {MOD_LOADERS.map((name) => (
            <option key={name} value={name}>
              {loaderLabel(name)}
            </option>
          ))}
        </select>
      </div>
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button data-testid="create-pack" variant="primary" disabled={!name.trim()} busy={create.isPending} onClick={() => create.mutate()}>
          Create pack
        </Button>
      </div>
    </Card>
  )
}

export default function Packs() {
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs, refetchInterval: 5000 })
  const [creating, setCreating] = useState(false)
  return (
    <div className="flex flex-col gap-6">
      <header className="flex items-end justify-between">
        <div>
          <h1 className="text-3xl font-bold tracking-tight text-zinc-50">Packs</h1>
          <p className="mt-1 text-sm text-zinc-400">Every change is a new immutable revision. Verify one to boot it on a real server.</p>
        </div>
        <Button data-testid="new-pack" variant="primary" onClick={() => setCreating(true)}>
          <Plus className="size-4" /> New pack
        </Button>
      </header>
      {creating && <NewPack onDone={() => setCreating(false)} />}
      {packs.data?.length === 0 && !creating && (
        <Empty icon={<Boxes className="size-10" />} title="No packs yet">
          A pack is a Minecraft version, a loader, and a set of mods pinned to exact files. Make one, then add mods from Discover.
        </Empty>
      )}
      <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
        {packs.data?.map((pack) => (
          <Link key={pack.id} to={`/packs/${pack.id}`} data-testid={`pack-${pack.name}`}>
            <Card className="flex h-full flex-col gap-3 p-5 transition-colors hover:border-grass-500/40">
              <div className="flex items-start justify-between gap-2">
                <div className="text-lg font-semibold text-zinc-50">{pack.name}</div>
                <span className="font-pixel text-xs text-zinc-500">r{pack.latest_revision}</span>
              </div>
              {pack.description && <p className="line-clamp-2 text-sm text-zinc-400">{pack.description}</p>}
              <div className="mt-auto flex flex-wrap items-center gap-2">
                {pack.latest && <LoaderBadge loader={pack.latest.loader} version={pack.latest.game_version} />}
                <span className="text-xs text-zinc-400">{pack.latest?.mod_count ?? 0} mods</span>
                <span className="ml-auto">
                  <VerificationBadge verification={pack.latest?.verification ?? null} />
                </span>
              </div>
              {pack.latest && <div className="truncate text-xs text-zinc-500">latest: {pack.latest.message}</div>}
            </Card>
          </Link>
        ))}
      </div>
    </div>
  )
}
