// every bundle (a reusable set of mods packs are built from), and the form
// that starts a new one; its mods are added on the bundle's own page

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Layers, Plus } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { bundlesApi } from '../bundlesApi'
import Term from '../components/Term'
import { Badge, Button, Card, Empty, ModIcon, inputClass, useToast } from '../ui'
import { useTitle } from '../title'

export default function Bundles() {
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const bundles = useQuery({ queryKey: ['bundles'], queryFn: bundlesApi.list })
  useTitle('Bundles')
  const [naming, setNaming] = useState(false)
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const create = useMutation({
    mutationFn: () => bundlesApi.create(name, description, []),
    onSuccess: (bundle) => {
      queryClient.invalidateQueries({ queryKey: ['bundles'] })
      navigate(`/bundles/${bundle.id}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-zinc-50 md:text-3xl">Bundles</h1>
          <p className="mt-1 max-w-2xl text-sm text-zinc-400">
            A <Term id="bundle">bundle</Term> is a reusable set of mods, like "Always" (performance and inventory), "Home" (building and farming) or "Creatures". Put it in
            any pack from the pack's Bundles tab; each pack still picks the files for its own version, so changing a bundle never touches a world.
          </p>
        </div>
        <Button variant="primary" data-testid="new-bundle" onClick={() => setNaming(true)}>
          <Plus className="size-4" /> New bundle
        </Button>
      </header>
      {naming && (
        <Card className="flex flex-col gap-3 p-4" data-testid="new-bundle-form">
          <input className={inputClass} placeholder="Name, e.g. Creatures" value={name} maxLength={60} onChange={(event) => setName(event.target.value)} data-testid="new-bundle-name" />
          <input className={inputClass} placeholder="What it is for (optional)" value={description} onChange={(event) => setDescription(event.target.value)} />
          <div className="flex gap-2">
            <Button variant="primary" disabled={!name.trim()} busy={create.isPending} onClick={() => create.mutate()} data-testid="create-bundle">
              Create and add mods
            </Button>
            <Button variant="ghost" onClick={() => setNaming(false)}>
              Cancel
            </Button>
          </div>
        </Card>
      )}
      {bundles.data?.length === 0 && !naming && (
        <Empty icon={<Layers className="size-8" />} title="No bundles yet">
          Make one here, or turn some of a pack's mods into a bundle from that pack's Bundles tab.
        </Empty>
      )}
      <div className="grid gap-3 md:grid-cols-2">
        {bundles.data?.map((bundle) => (
          <Link key={bundle.id} to={`/bundles/${bundle.id}`} data-testid={`bundle-card-${bundle.name}`}>
            <Card className="flex h-full flex-col gap-3 p-4 transition-colors hover:border-violet-500/40">
              <div className="flex items-center gap-2">
                <Layers className="size-4 text-violet-300" />
                <span className="font-semibold text-zinc-50">{bundle.name}</span>
                <Badge>{bundle.mods.length} mods</Badge>
                {bundle.used_by.length > 0 && <Badge tone="violet">in {bundle.used_by.length} pack{bundle.used_by.length === 1 ? '' : 's'}</Badge>}
              </div>
              {bundle.description && <div className="text-sm text-zinc-400">{bundle.description}</div>}
              <div className="flex flex-wrap gap-1.5">
                {bundle.mods.slice(0, 10).map((mod) => (
                  <ModIcon key={mod.project_id} url={mod.icon_url} title={mod.title} size={28} />
                ))}
                {bundle.mods.length > 10 && <span className="self-center text-xs text-zinc-500">+{bundle.mods.length - 10}</span>}
              </div>
            </Card>
          </Link>
        ))}
      </div>
    </div>
  )
}
