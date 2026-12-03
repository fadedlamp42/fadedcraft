// "Add to" on a mod's page: any pack (with its fit check), any bundle, or a new
// pack or new bundle made right there with this mod already in it

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Check, Layers, Plus } from 'lucide-react'
import { useState } from 'react'
import { api, MOD_LOADERS, type Loader } from '../api'
import { bundlesApi } from '../bundlesApi'
import { useTargetPack } from '../target'
import { Button, inputClass, selectClass, useToast } from '../ui'
import FitPanel from './FitPanel'
import TargetPicker from './TargetPicker'

const NEW_PACK = '+pack'
const NEW_BUNDLE = '+bundle'
const BUNDLE = 'bundle:'

/** the newest full release a mod was built for ("1.21.1"), skipping snapshots */
export function newestRelease(gameVersions: string[]): string | undefined {
  return [...gameVersions].reverse().find((version) => /^\d+\.\d+(\.\d+)?$/.test(version))
}

function NewPack({ project, onMade }: { project: { id: string; title: string; loaders: string[]; game_versions: string[] }; onMade: (id: string) => void }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const loaders = MOD_LOADERS.filter((loader) => project.loaders.includes(loader))
  const [name, setName] = useState('')
  const [loader, setLoader] = useState<Loader>(loaders[0] ?? 'fabric')
  const [gameVersion, setGameVersion] = useState(newestRelease(project.game_versions) ?? '1.21.1')
  const create = useMutation({
    mutationFn: () => api.createPack({ name: name.trim(), game_version: gameVersion, loader, mods: [project.id] }),
    onSuccess: (result) => {
      if (!result.created || !result.id) {
        const reasons = result.proposal.resolution.unavailable.map((entry) => `${entry.title}: ${entry.reason}`)
        toast('red', reasons.join('; ') || `${project.title} does not fit ${loader} ${gameVersion}`)
        return
      }
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      toast('green', `Made ${name.trim()} with ${project.title} in it`)
      onMade(result.id)
    },
    onError: (error) => toast('red', String(error)),
  })
  return (
    <div className="flex flex-col gap-3" data-testid="drawer-new-pack">
      <input className={inputClass} placeholder="Pack name, e.g. Aged" value={name} onChange={(event) => setName(event.target.value)} data-testid="drawer-new-pack-name" />
      <TargetPicker
        loaders={loaders.length ? loaders : MOD_LOADERS}
        loader={loader}
        gameVersion={gameVersion}
        onChange={(nextLoader, nextVersion) => {
          setLoader(nextLoader)
          setGameVersion(nextVersion)
        }}
      />
      <Button variant="primary" disabled={!name.trim()} busy={create.isPending} onClick={() => create.mutate()} data-testid="drawer-create-pack">
        <Plus className="size-4" /> Make the pack with {project.title}
      </Button>
    </div>
  )
}

export default function AddTo({ project }: { project: { id: string; title: string; loaders: string[]; game_versions: string[] } }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const [target, setTarget] = useTargetPack()
  const [choice, setChoice] = useState(target)
  const [bundleName, setBundleName] = useState('')
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const bundles = useQuery({ queryKey: ['bundles'], queryFn: bundlesApi.list })
  const chosenBundle = choice.startsWith(BUNDLE) ? bundles.data?.find((bundle) => bundle.id === choice.slice(BUNDLE.length)) : undefined
  const inBundle = chosenBundle?.mods.some((mod) => mod.project_id === project.id) ?? false
  const choose = (value: string) => {
    setChoice(value)
    // a pack choice is remembered app-wide (discover filters by it); bundles and the "new" choices are not packs
    if (!value.startsWith(BUNDLE) && value !== NEW_PACK && value !== NEW_BUNDLE) setTarget(value)
  }
  const addToBundle = useMutation({
    mutationFn: () =>
      bundlesApi.update(chosenBundle!.id, chosenBundle!.name, chosenBundle!.description, [...chosenBundle!.mods.map((mod) => mod.project_id), project.id]),
    onSuccess: (bundle) => {
      queryClient.invalidateQueries({ queryKey: ['bundles'] })
      toast('green', `Added ${project.title} to ${bundle.name}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  const newBundle = useMutation({
    mutationFn: () => bundlesApi.create(bundleName, '', [project.id]),
    onSuccess: (bundle) => {
      queryClient.invalidateQueries({ queryKey: ['bundles'] })
      toast('green', `Made the bundle ${bundle.name} with ${project.title}`)
      setBundleName('')
      setChoice(BUNDLE + bundle.id)
    },
    onError: (error) => toast('red', String(error)),
  })
  return (
    <div className="flex flex-col gap-3 rounded-xl border border-ink-700 bg-ink-850 p-4" data-testid="add-to">
      <div className="flex flex-wrap items-center gap-2 text-sm text-zinc-300">
        <span>Add to</span>
        <select className={selectClass + ' h-9 min-w-0 flex-1'} value={choice} onChange={(event) => choose(event.target.value)} data-testid="drawer-target">
          <option value="">pick a pack or bundle</option>
          {!!packs.data?.length && (
            <optgroup label="Packs">
              {packs.data.map((pack) => (
                <option key={pack.id} value={pack.id}>
                  {pack.name} ({pack.latest?.loader} {pack.latest?.game_version})
                </option>
              ))}
            </optgroup>
          )}
          {!!bundles.data?.length && (
            <optgroup label="Bundles">
              {bundles.data.map((bundle) => (
                <option key={bundle.id} value={BUNDLE + bundle.id}>
                  {bundle.name} ({bundle.mods.length} mods)
                </option>
              ))}
            </optgroup>
          )}
          <optgroup label="Make one">
            <option value={NEW_PACK}>+ New pack with this mod</option>
            <option value={NEW_BUNDLE}>+ New bundle with this mod</option>
          </optgroup>
        </select>
      </div>
      {choice && !choice.startsWith(BUNDLE) && choice !== NEW_PACK && choice !== NEW_BUNDLE && <FitPanel projectId={project.id} title={project.title} packId={choice} />}
      {chosenBundle &&
        (inBundle ? (
          <div className="flex items-center gap-2 text-sm text-grass-300" data-testid="already-in-bundle">
            <Check className="size-4" /> {project.title} is in {chosenBundle.name}
          </div>
        ) : (
          <Button variant="primary" busy={addToBundle.isPending} onClick={() => addToBundle.mutate()} data-testid="drawer-add-to-bundle">
            <Layers className="size-4" /> Add to {chosenBundle.name}
          </Button>
        ))}
      {choice === NEW_PACK && <NewPack project={project} onMade={(id) => choose(id)} />}
      {choice === NEW_BUNDLE && (
        <div className="flex flex-wrap gap-2" data-testid="drawer-new-bundle">
          <input className={inputClass + ' min-w-0 flex-1'} placeholder="Bundle name, e.g. Creatures" maxLength={60} value={bundleName} onChange={(event) => setBundleName(event.target.value)} data-testid="drawer-new-bundle-name" />
          <Button variant="primary" disabled={!bundleName.trim()} busy={newBundle.isPending} onClick={() => newBundle.mutate()} data-testid="drawer-create-bundle">
            <Layers className="size-4" /> Make bundle
          </Button>
        </div>
      )}
    </div>
  )
}
