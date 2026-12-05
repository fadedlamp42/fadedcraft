// one bundle: rename it, add mods from Modrinth, take mods out, see which packs
// use it. changing a bundle changes no pack: packs offer "bring in" for mods it
// gained, through an ordinary revision

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Layers, Plus, Search, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { api } from '../api'
import { bundlesApi, type Bundle } from '../bundlesApi'
import { useOpenMod } from '../components/ModDrawer'
import { Badge, Button, Card, ModIcon, inputClass, useToast } from '../ui'
import { useTitle } from '../title'

function AddMods({ bundle, onSave }: { bundle: Bundle; onSave: (projectIds: string[]) => void }) {
  const [query, setQuery] = useState('')
  const [submitted, setSubmitted] = useState('')
  const results = useQuery({
    queryKey: ['bundle-search', submitted],
    queryFn: () => api.search({ query: submitted, project_type: 'mod', limit: 8 }),
    enabled: submitted.length > 0,
  })
  const inBundle = bundle.mods.map((mod) => mod.project_id)
  return (
    <Card className="flex flex-col gap-3 p-4">
      <form
        className="flex gap-2"
        onSubmit={(event) => {
          event.preventDefault()
          setSubmitted(query.trim())
        }}
      >
        <input className={inputClass + ' flex-1'} placeholder="Search Modrinth for mods to add" value={query} onChange={(event) => setQuery(event.target.value)} data-testid="bundle-search" />
        <Button type="submit" aria-label="Search">
          <Search className="size-4" />
        </Button>
      </form>
      <div className="text-xs text-zinc-500">Any version and loader: each pack that uses the bundle takes the file that fits it, and leaves out mods with none.</div>
      {results.data?.hits.map((hit) => (
        <div key={hit.project_id} className="flex items-center gap-3">
          <ModIcon url={hit.icon_url} title={hit.title} size={32} />
          <div className="min-w-0 flex-1">
            <div className="truncate font-medium text-zinc-100">{hit.title}</div>
            <div className="truncate text-xs text-zinc-400">{hit.description}</div>
          </div>
          {inBundle.includes(hit.project_id) ? (
            <Badge tone="green">in bundle</Badge>
          ) : (
            <Button size="sm" onClick={() => onSave([...inBundle, hit.project_id])} data-testid={`add-${hit.slug}`}>
              <Plus className="size-3.5" /> Add
            </Button>
          )}
        </div>
      ))}
    </Card>
  )
}

export default function BundleDetail() {
  const { id = '' } = useParams()
  const navigate = useNavigate()
  const toast = useToast()
  const openMod = useOpenMod()
  const queryClient = useQueryClient()
  const bundle = useQuery({ queryKey: ['bundle', id], queryFn: () => bundlesApi.get(id) })
  useTitle(bundle.data?.name)
  const save = useMutation({
    mutationFn: ({ name, description, projectIds }: { name: string; description: string; projectIds: string[] }) => bundlesApi.update(id, name, description, projectIds),
    onSuccess: (next) => {
      queryClient.setQueryData(['bundle', id], next)
      queryClient.invalidateQueries({ queryKey: ['bundles'] })
    },
    onError: (error) => toast('red', String(error)),
  })
  const remove = useMutation({
    mutationFn: () => bundlesApi.remove(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['bundles'] })
      navigate('/bundles')
    },
  })
  if (bundle.isError)
    return (
      <div className="text-zinc-400">
        This bundle no longer exists. <Link className="text-grass-300" to="/bundles">Back to bundles</Link>
      </div>
    )
  if (!bundle.data) return <div className="text-zinc-500">Loading…</div>
  const current = bundle.data
  const ids = current.mods.map((mod) => mod.project_id)
  const saveMods = (projectIds: string[]) => save.mutate({ name: current.name, description: current.description, projectIds })
  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2 text-xs text-zinc-500">
            <Layers className="size-3.5" /> <Link to="/bundles">Bundles</Link>
          </div>
          <h1 className="mt-1 text-2xl font-bold tracking-tight break-words text-zinc-50 md:text-3xl" data-testid="bundle-title">
            {current.name}
          </h1>
          {current.description && <div className="mt-1 text-sm text-zinc-400">{current.description}</div>}
        </div>
        <div className="flex gap-2">
          <Button
            variant="ghost"
            onClick={() => {
              const name = prompt('Rename the bundle', current.name)
              if (name?.trim()) save.mutate({ name, description: current.description, projectIds: ids })
            }}
          >
            Rename
          </Button>
          <Button variant="danger" aria-label="Delete bundle" busy={remove.isPending} onClick={() => confirm(`Delete ${current.name}? Packs keep their mods.`) && remove.mutate()}>
            <Trash2 className="size-4" />
          </Button>
        </div>
      </header>

      <Card className="p-4 text-sm" data-testid="used-by">
        {current.used_by.length ? (
          <>
            Used by{' '}
            {current.used_by.map((pack, index) => (
              <span key={pack.pack_id}>
                {index > 0 && ', '}
                <Link className="text-violet-300 hover:text-violet-200" to={`/packs/${pack.pack_id}`}>
                  {pack.name}
                </Link>
              </span>
            ))}
            . Mods added here show up there as "Bring in"; nothing changes in a pack until someone does.
          </>
        ) : (
          <span className="text-zinc-400">No pack uses this bundle yet. Add it from a pack's Bundles tab.</span>
        )}
      </Card>

      <Card className="divide-y divide-ink-700" data-testid="bundle-mods">
        {current.mods.length === 0 && <div className="p-6 text-center text-sm text-zinc-400">No mods yet. Search below to add some.</div>}
        {current.mods.map((mod) => (
          <div key={mod.project_id} className="flex items-center gap-3 px-4 py-2">
            <ModIcon url={mod.icon_url} title={mod.title} size={32} />
            <button className="min-w-0 flex-1 truncate text-left font-medium text-zinc-100 hover:text-grass-300" onClick={() => openMod(mod.project_id)} data-testid={`open-${mod.project_id}`}>
              {mod.title}
            </button>
            <Button size="sm" variant="ghost" aria-label={`Take ${mod.title} out`} onClick={() => saveMods(ids.filter((other) => other !== mod.project_id))} data-testid={`take-out-${mod.project_id}`}>
              <Trash2 className="size-3.5" />
            </Button>
          </div>
        ))}
      </Card>

      <AddMods bundle={current} onSave={saveMods} />
    </div>
  )
}
