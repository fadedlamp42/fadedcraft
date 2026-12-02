// can this mod join this pack? asked before anything is written, and answered in
// plain words: yes (and what it brings along), already there, or exactly why not

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { AlertTriangle, Check, Plus } from 'lucide-react'
import { api } from '../api'
import { Badge, Button, useToast } from '../ui'
import Term from './Term'

/// turn a resolver reason into a sentence a new player can act on
export function plainReason(reason: string) {
  const noVersion = reason.match(/^no version for (\S+) on (\S+)$/)
  if (noVersion) return `its author has not released a build for ${noVersion[2]} on Minecraft ${noVersion[1]} yet`
  if (reason.startsWith('project not found')) return 'it no longer exists on Modrinth'
  if (reason.includes('no downloadable file')) return 'its build has no file to download'
  return reason
}

export default function FitPanel({ projectId, title, packId }: { projectId: string; title: string; packId: string }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const fit = useQuery({ queryKey: ['fit', projectId, packId], queryFn: () => api.fit(projectId, packId) })
  const add = useMutation({
    mutationFn: () => api.commit(packId, { add: [projectId] }),
    onSuccess: (result) => {
      ;['packs', 'pack', 'revision', 'fit'].forEach((key) => queryClient.invalidateQueries({ queryKey: [key] }))
      if (result.committed) toast('green', `Added ${title} as r${result.revision}`)
      else toast('red', result.reason ?? `Could not add ${title}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  if (fit.isLoading) return <div className="text-sm text-zinc-500">Checking whether it fits…</div>
  if (fit.isError) return <div className="text-sm text-red-300">{String(fit.error)}</div>
  const answer = fit.data!
  if (answer.already)
    return (
      <Badge tone="green">
        <Check className="size-3" /> already in this pack
      </Badge>
    )
  if (!answer.fits)
    return (
      <div className="rounded-lg border border-red-500/30 bg-red-950/20 p-3 text-sm text-red-200" data-testid="fit-refused">
        <div className="mb-1 flex items-center gap-2 font-semibold text-red-300">
          <AlertTriangle className="size-4" /> {title} cannot be added to this pack
        </div>
        {answer.unavailable?.map((entry) => (
          <div key={entry.project_id}>
            {entry.project_id === projectId ? title : `${entry.title} (which ${title} needs)`}: {plainReason(entry.reason)}.
          </div>
        ))}
        {answer.conflicts?.map((conflict) => (
          <div key={conflict.project_id + conflict.incompatible_with}>
            {conflict.title} says it does not work together with {conflict.incompatible_with_title}.
          </div>
        ))}
        <div className="mt-2 text-xs text-red-200/70">Nothing was changed. A pack only ever holds mods that resolve together.</div>
      </div>
    )
  return (
    <div className="flex flex-wrap items-center gap-3" data-testid="fit-ok">
      <Button variant="primary" data-testid="drawer-add" busy={add.isPending} onClick={() => add.mutate()}>
        <Plus className="size-4" /> Add {title}
      </Button>
      <span className="text-xs text-zinc-400">
        {answer.brings && answer.brings.length > 0 ? (
          <>
            also brings its <Term id="dependency">dependencies</Term>: {answer.brings.join(', ')}
          </>
        ) : (
          'fits as is'
        )}
        {answer.changes_others && answer.changes_others.length > 0 && <> · moves {answer.changes_others.map((change) => change.title).join(', ')} to a compatible build</>}
      </span>
    </div>
  )
}
