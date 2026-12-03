// fork a server: a new server set up like this one (settings, server
// settings, edited configs), on any pack revision, with a copy of this
// world or a fresh one. the way around an upgrade that would break the
// world: this server stays exactly as it is.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { GitFork } from 'lucide-react'
import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { api, type Server, type WorldChoice } from '../../api'
import { Button, Card, inputClass, selectClass, useToast } from '../../ui'

export default function ForkServer({ server }: { server: Server }) {
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const [packId, setPackId] = useState(server.pack_id ?? '')
  const [revision, setRevision] = useState<number | null>(null)
  const [world, setWorld] = useState<WorldChoice>('copy')
  const [name, setName] = useState('')
  const pack = packs.data?.find((candidate) => candidate.id === packId)
  const latest = pack?.latest_revision ?? 0
  const chosenRevision = revision ?? latest
  const fork = useMutation({
    mutationFn: () => api.forkServer(server.id, { name: name.trim() || `${server.name} (r${chosenRevision})`, pack_id: packId, revision: chosenRevision, world }),
    onSuccess: (forked) => {
      queryClient.invalidateQueries({ queryKey: ['servers'] })
      toast('green', `${forked.server.name} is starting on port ${forked.server.port}; ${server.name} is unchanged`)
      navigate(`/servers/${forked.server.id}`)
    },
    onError: (error) => toast('red', String(error).replace(/^Error: /, '')),
  })
  if (!server.pack_id) return null
  return (
    <Card className="flex flex-col gap-4 p-5" data-testid="fork-server">
      <div>
        <div className="flex items-center gap-2 text-lg font-semibold text-zinc-50">
          <GitFork className="size-5" /> Fork this server
        </div>
        <p className="mt-1 text-sm text-zinc-400">
          A new server set up like this one (memory, server settings, edited configs) on any pack revision. Use it when an update would break this world: {server.name} stays exactly as it is.
        </p>
      </div>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <select data-testid="fork-pack" className={selectClass} value={packId} onChange={(event) => { setPackId(event.target.value); setRevision(null) }}>
          {packs.data?.map((candidate) => (
            <option key={candidate.id} value={candidate.id}>
              {candidate.name} ({candidate.latest?.game_version})
            </option>
          ))}
        </select>
        <select data-testid="fork-revision" className={selectClass} value={chosenRevision} onChange={(event) => setRevision(Number(event.target.value))}>
          {Array.from({ length: latest }, (_, index) => latest - index).map((number) => (
            <option key={number} value={number}>
              r{number}
              {number === latest ? ' (latest)' : ''}
              {packId === server.pack_id && number === server.revision ? ' (this server)' : ''}
            </option>
          ))}
        </select>
        <input data-testid="fork-name" className={inputClass} placeholder={`${server.name} (r${chosenRevision})`} value={name} onChange={(event) => setName(event.target.value)} />
        <div className="flex rounded-lg border border-ink-600 bg-ink-800 p-0.5" role="radiogroup" aria-label="World">
          {(['copy', 'fresh'] as const).map((value) => (
            <button
              key={value}
              role="radio"
              aria-checked={world === value}
              data-testid={`fork-world-${value}`}
              onClick={() => setWorld(value)}
              className={'h-10 flex-1 rounded-md px-3 text-sm font-semibold ' + (world === value ? 'bg-grass-500 text-ink-950' : 'text-zinc-400')}
            >
              {value === 'copy' ? 'Copy this world' : 'Fresh world'}
            </button>
          ))}
        </div>
      </div>
      <div className="flex justify-end">
        <Button data-testid="fork-start" variant="primary" disabled={!packId || latest === 0} busy={fork.isPending} onClick={() => fork.mutate()}>
          <GitFork className="size-4" /> Fork and start
        </Button>
      </div>
    </Card>
  )
}
