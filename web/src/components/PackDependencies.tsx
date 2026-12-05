// a revision's dependency graph: what each mod needs and what needs it, read from
// each build on Modrinth (an imported pack marks every mod as chosen, so the mods
// list alone cannot say this). a mod another mod requires cannot leave on its own,
// so removals here take what needs it, or what only it needed, after a confirm.

import { useMutation, useQuery } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { GitBranch, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { api, type DependencyNode } from '../api'
import { Badge, Button, Card, useToast } from '../ui'

type Removal = { node: DependencyNode; mode: 'dependents' | 'dependencies'; leaving: string[] }

function Names({ ids, titles, empty }: { ids: string[]; titles: Record<string, string>; empty: string }) {
  if (ids.length === 0) return <span className="text-zinc-500">{empty}</span>
  return <span className="text-zinc-300">{ids.map((id) => titles[id] ?? id).join(', ')}</span>
}

export default function PackDependencies({ packId, revision, editable, onChanged }: { packId: string; revision: number; editable: boolean; onChanged: () => void }) {
  const toast = useToast()
  const [filter, setFilter] = useState('')
  const [showAll, setShowAll] = useState(false)
  const [pending, setPending] = useState<Removal | null>(null)
  const graph = useQuery({ queryKey: ['dependencies', packId, revision], queryFn: () => api.dependencies(packId, revision) })
  const remove = useMutation({
    mutationFn: (removal: Removal) =>
      api.commit(packId, {
        remove: [removal.node.project_id],
        remove_dependents: removal.mode === 'dependents',
        remove_exclusive_dependencies: removal.mode === 'dependencies',
      }),
    onSuccess: (result) => {
      setPending(null)
      onChanged()
      toast(result.committed ? 'green' : 'red', result.committed ? `${result.proposal.message} → r${result.revision}` : (result.reason ?? 'Nothing removed'))
    },
    onError: (error) => toast('red', String(error)),
  })

  if (graph.isLoading) return <Card className="p-4 text-sm text-zinc-400">Reading every mod&apos;s dependencies from Modrinth…</Card>
  if (!graph.data) return <Card className="p-4 text-sm text-red-300">Could not read the dependencies: {String(graph.error)}</Card>
  const { mods, titles } = graph.data
  const linked = mods.filter((node) => node.needs.length > 0 || node.needed_by.length > 0)
  const query = filter.trim().toLowerCase()
  const shown = (showAll || query ? mods : linked).filter((node) => !query || node.title.toLowerCase().includes(query))
  const ask = (node: DependencyNode, mode: Removal['mode']) =>
    setPending({ node, mode, leaving: [node.project_id, ...(mode === 'dependents' ? node.dependents : node.exclusive_dependencies)] })

  return (
    <div className="flex flex-col gap-3" data-testid="dependencies">
      <div className="text-sm text-zinc-400">
        {linked.length} of {mods.length} mods need another mod or are needed by one. A mod another mod needs cannot be removed alone; remove it with what needs it.
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <input
          data-testid="dependencies-filter"
          className="h-10 min-w-0 flex-1 rounded-lg border border-ink-600 bg-ink-800 px-3 text-sm text-zinc-100"
          placeholder="Find a mod"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
        <label className="flex items-center gap-2 text-sm text-zinc-300">
          <input type="checkbox" checked={showAll} onChange={(event) => setShowAll(event.target.checked)} /> show mods with no links
        </label>
      </div>

      {pending && (
        <Card className="border-red-500/30 p-4" data-testid="removal-confirm">
          <div className="font-semibold text-zinc-100">
            {pending.mode === 'dependents' ? `Remove ${pending.node.title} and what needs it?` : `Remove ${pending.node.title} and its dependencies?`}
          </div>
          <div className="mt-1 text-sm text-zinc-400">These {pending.leaving.length} mods leave together, as one new revision you can restore from History:</div>
          <ul className="mt-2 flex flex-wrap gap-1">
            {pending.leaving.map((id) => (
              <li key={id}>
                <Badge tone="red">{titles[id] ?? id}</Badge>
              </li>
            ))}
          </ul>
          <div className="mt-3 flex gap-2">
            <Button variant="primary" data-testid="confirm-removal" busy={remove.isPending} onClick={() => remove.mutate(pending)}>
              <Trash2 className="size-3.5" /> Remove {pending.leaving.length}
            </Button>
            <Button variant="ghost" onClick={() => setPending(null)}>
              Cancel
            </Button>
          </div>
        </Card>
      )}

      <Card className="divide-y divide-ink-700">
        {shown.length === 0 && <div className="p-6 text-center text-sm text-zinc-400">No mods match.</div>}
        {shown.map((node) => (
          <div key={node.project_id} className={clsx('flex flex-col gap-2 px-4 py-3 md:flex-row md:items-center', node.switched_off && 'opacity-60')} data-testid={`dependency-${node.project_id}`}>
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <GitBranch className="size-4 text-zinc-500" />
                <span className="font-medium text-zinc-100">{node.title}</span>
                {node.switched_off && <Badge>switched off: what it needs does not count</Badge>}
              </div>
              <div className="mt-1 text-xs">
                <span className="text-zinc-500">needs </span>
                <Names ids={node.needs} titles={titles} empty="nothing" />
              </div>
              <div className="text-xs">
                <span className="text-zinc-500">needed by </span>
                <Names ids={node.needed_by} titles={titles} empty="nothing" />
              </div>
            </div>
            {editable && (
              <div className="flex flex-wrap gap-2">
                <Button size="sm" data-testid={`remove-with-dependents-${node.project_id}`} onClick={() => ask(node, 'dependents')}>
                  Remove{node.dependents.length > 0 ? ` with ${node.dependents.length} that need it` : ''}
                </Button>
                {node.exclusive_dependencies.length > 0 && (
                  <Button size="sm" variant="ghost" data-testid={`remove-with-dependencies-${node.project_id}`} onClick={() => ask(node, 'dependencies')}>
                    Remove with {node.exclusive_dependencies.length} it alone needs
                  </Button>
                )}
              </div>
            )}
          </div>
        ))}
      </Card>
    </div>
  )
}
