// the bundles a pack is built from: use one (its mods go in through the usual
// proposal), see what a bundle gained since, leave a bundle out, and make a new
// bundle from mods already in this pack (how Aged's sub-packs become reusable)

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Layers, Plus } from 'lucide-react'
import { useState } from 'react'
import { api, type Lockfile } from '../api'
import { bundlesApi, type Bundle } from '../bundlesApi'
import { Badge, Button, Card, inputClass, selectClass, useToast } from '../ui'

export default function PackBundles({ packId, lockfile, editable, onChanged }: { packId: string; lockfile: Lockfile; editable: boolean; onChanged: () => void }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const all = useQuery({ queryKey: ['bundles'], queryFn: bundlesApi.list })
  const used = useQuery({ queryKey: ['pack-bundles', packId], queryFn: () => bundlesApi.ofPack(packId) })
  const [choice, setChoice] = useState('')
  const [making, setMaking] = useState(false)
  const [name, setName] = useState('')
  const [picked, setPicked] = useState<string[]>([])
  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['pack-bundles', packId] })
    queryClient.invalidateQueries({ queryKey: ['bundles'] })
    onChanged()
  }
  // a bundle's mods enter the pack as an ordinary revision; the bundle is remembered only once that lands
  const bringIn = useMutation({
    mutationFn: async ({ bundle, projectIds, excluded }: { bundle: Bundle; projectIds: string[]; excluded: string[] }) => {
      // a bundle spans versions: mods with no file for this pack's version are left out, and remembered as left out
      const result = await api.commit(packId, { add: projectIds, message: `bundle ${bundle.name}`, allow_partial: true })
      const resolution = result.proposal?.resolution ?? { unavailable: [], conflicts: [] }
      if (!result.committed && result.reason !== 'nothing changed') {
        const problems = [...resolution.unavailable.map((entry) => `${entry.title}: ${entry.reason}`), ...resolution.conflicts.map((entry) => `${entry.title} refuses ${entry.incompatible_with_title}`)]
        throw new Error(problems.join('; ') || result.reason || 'the pack could not take this bundle')
      }
      const leftOut = resolution.unavailable.filter((entry) => projectIds.includes(entry.project_id))
      await bundlesApi.recordUse(packId, bundle.id, [...excluded, ...leftOut.map((entry) => entry.project_id)])
      const note = leftOut.length ? `; left out ${leftOut.map((entry) => entry.title).join(', ')} (no file for this pack)` : ''
      return (result.committed ? `${bundle.name} → r${result.revision}` : `${bundle.name} was already all here`) + note
    },
    onSuccess: (outcome) => {
      toast('green', outcome)
      setChoice('')
      refresh()
    },
    onError: (error) => toast('red', String(error)),
  })
  const stop = useMutation({ mutationFn: (bundleId: string) => bundlesApi.stopUsing(packId, bundleId), onSuccess: refresh })
  const create = useMutation({
    mutationFn: () => bundlesApi.create(name, '', picked),
    onSuccess: async (bundle) => {
      await bundlesApi.recordUse(packId, bundle.id, [])
      toast('green', `Made the bundle ${bundle.name}`)
      setMaking(false)
      setName('')
      setPicked([])
      refresh()
    },
    onError: (error) => toast('red', String(error)),
  })
  const usedIds = used.data?.map((entry) => entry.bundle.id) ?? []
  const available = (all.data ?? []).filter((bundle) => !usedIds.includes(bundle.id))
  const chosenBundle = available.find((bundle) => bundle.id === choice)
  return (
    <div className="flex flex-col gap-3" data-testid="pack-bundles">
      <div className="text-sm text-zinc-400">
        Bundles are reusable sets of mods, like "Always" or "Home", that you can put in any pack. Each pack still locks its own files, so a bundle changing never
        touches a world.
      </div>
      {used.data?.map(({ bundle, excluded, missing }) => (
        <Card key={bundle.id} className="flex flex-col gap-2 p-4" data-testid={`bundle-${bundle.name}`}>
          <div className="flex flex-wrap items-center gap-2">
            <Layers className="size-4 text-violet-300" />
            <span className="font-semibold text-zinc-100">{bundle.name}</span>
            <Badge>{bundle.mods.length} mods</Badge>
            {excluded.length > 0 && <Badge tone="amber">{excluded.length} left out</Badge>}
            {editable && (
              <Button size="sm" variant="ghost" className="ml-auto" onClick={() => stop.mutate(bundle.id)}>
                Forget bundle
              </Button>
            )}
          </div>
          <div className="text-xs text-zinc-400">{bundle.mods.map((mod) => (excluded.includes(mod.project_id) ? `${mod.title} (left out)` : mod.title)).join(', ')}</div>
          {editable && missing.length > 0 && (
            <Button size="sm" busy={bringIn.isPending} onClick={() => bringIn.mutate({ bundle, projectIds: missing.map((mod) => mod.project_id), excluded })}>
              <Plus className="size-3.5" /> Bring in {missing.map((mod) => mod.title).join(', ')}
            </Button>
          )}
        </Card>
      ))}
      {editable && (
        <Card className="flex flex-col gap-3 p-4">
          {available.length > 0 && (
            <div className="flex flex-wrap items-center gap-2">
              <select data-testid="bundle-choice" className={selectClass + ' flex-1'} value={choice} onChange={(event) => setChoice(event.target.value)}>
                <option value="">Use a bundle…</option>
                {available.map((bundle) => (
                  <option key={bundle.id} value={bundle.id}>
                    {bundle.name} ({bundle.mods.length} mods)
                  </option>
                ))}
              </select>
              <Button
                variant="primary"
                data-testid="use-bundle"
                disabled={!chosenBundle}
                busy={bringIn.isPending}
                onClick={() => chosenBundle && bringIn.mutate({ bundle: chosenBundle, projectIds: chosenBundle.mods.map((mod) => mod.project_id), excluded: [] })}
              >
                Add its mods
              </Button>
            </div>
          )}
          {!making ? (
            <Button variant="ghost" data-testid="make-bundle" onClick={() => setMaking(true)}>
              <Layers className="size-4" /> Make a bundle from mods in this pack
            </Button>
          ) : (
            <div className="flex flex-col gap-2" data-testid="bundle-form">
              <input className={inputClass} placeholder="Bundle name, e.g. Creatures" value={name} maxLength={60} onChange={(event) => setName(event.target.value)} data-testid="bundle-name" />
              <div className="flex max-h-64 flex-col overflow-y-auto">
                {lockfile.mods
                  .filter((mod) => !mod.required_by)
                  .map((mod) => (
                    <label key={mod.project_id} className="flex items-center gap-3 text-sm text-zinc-200">
                      <input
                        type="checkbox"
                        checked={picked.includes(mod.project_id)}
                        onChange={(event) => setPicked((all) => (event.target.checked ? [...all, mod.project_id] : all.filter((id) => id !== mod.project_id)))}
                      />
                      {mod.title}
                    </label>
                  ))}
              </div>
              <div className="flex gap-2">
                <Button variant="primary" disabled={!name.trim() || !picked.length} busy={create.isPending} onClick={() => create.mutate()} data-testid="save-bundle">
                  Save bundle ({picked.length})
                </Button>
                <Button variant="ghost" onClick={() => setMaking(false)}>
                  Cancel
                </Button>
              </div>
            </div>
          )}
        </Card>
      )}
    </div>
  )
}
