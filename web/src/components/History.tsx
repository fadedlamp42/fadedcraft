// the revision timeline: what changed at each step, and restore any of them

import { useMutation, useQuery } from '@tanstack/react-query'
import { ArrowRight, Eye, Minus, Plus, RotateCcw } from 'lucide-react'
import { useState } from 'react'
import { api, type RevisionSummary } from '../api'
import { Badge, Button, Card, ClientBadge, LoaderBadge, VerificationBadge, useToast } from '../ui'

function DiffLine({ packId, from, to }: { packId: string; from: number; to: number }) {
  const diff = useQuery({ queryKey: ['diff', packId, from, to], queryFn: () => api.diff(packId, from, to) })
  if (!diff.data) return null
  return (
    <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs">
      {diff.data.target_changed && <Badge tone="sky">→ {diff.data.target_changed}</Badge>}
      {diff.data.added.map((mod) => (
        <span key={mod.project_id} className="flex items-center gap-1 text-grass-300">
          <Plus className="size-3" /> {mod.title}
        </span>
      ))}
      {diff.data.removed.map((mod) => (
        <span key={mod.project_id} className="flex items-center gap-1 text-red-300">
          <Minus className="size-3" /> {mod.title}
        </span>
      ))}
      {diff.data.changed.map((change) => (
        <span key={change.project_id} className="flex items-center gap-1 text-amber-200">
          <ArrowRight className="size-3" /> {change.title} {change.from} → {change.to}
        </span>
      ))}
    </div>
  )
}

export default function History({
  packId,
  revisions,
  latest,
  onView,
  onChanged,
}: {
  packId: string
  revisions: RevisionSummary[]
  latest: number
  onView: (number: number) => void
  onChanged: () => void
}) {
  const toast = useToast()
  const [restoring, setRestoring] = useState<number | null>(null)
  const restore = useMutation({
    mutationFn: (number: number) => api.commit(packId, { restore_from: number }),
    onMutate: (number) => setRestoring(number),
    onSuccess: (result, number) => {
      setRestoring(null)
      onChanged()
      toast(result.committed ? 'green' : 'neutral', result.committed ? `Restored r${number} as r${result.revision}` : (result.reason ?? 'Nothing to restore'))
    },
  })
  return (
    <Card className="p-2">
      <ol className="relative">
        {revisions.map((revision, index) => (
          <li key={revision.number} className="relative flex gap-4 rounded-xl px-3 py-3 hover:bg-ink-850" data-testid={`revision-${revision.number}`}>
            <div className="flex flex-col items-center">
              <div className={'grid size-9 place-items-center rounded-lg font-pixel text-xs ' + (revision.number === latest ? 'bg-grass-500 text-ink-950' : 'bg-ink-700 text-zinc-300')}>
                r{revision.number}
              </div>
              {index < revisions.length - 1 && <div className="mt-1 w-px flex-1 bg-ink-600" />}
            </div>
            <div className="min-w-0 flex-1 pb-1">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-medium text-zinc-100">{revision.message}</span>
                <LoaderBadge loader={revision.loader} version={revision.game_version} />
                <span className="text-xs text-zinc-500">{revision.mod_count} mods</span>
                <VerificationBadge verification={revision.verification} />
                {revision.verification?.status !== 'running' && <ClientBadge client={revision.verification?.client} />}
              </div>
              <div className="text-xs text-zinc-500">{new Date(revision.created_at).toLocaleString()}</div>
              {index < revisions.length - 1 && <DiffLine packId={packId} from={revisions[index + 1].number} to={revision.number} />}
            </div>
            <div className="flex items-start gap-1">
              <Button size="sm" variant="ghost" onClick={() => onView(revision.number)}>
                <Eye className="size-3.5" /> View
              </Button>
              {revision.number !== latest && (
                <Button size="sm" data-testid={`restore-${revision.number}`} busy={restoring === revision.number} onClick={() => restore.mutate(revision.number)}>
                  <RotateCcw className="size-3.5" /> Restore
                </Button>
              )}
            </div>
          </li>
        ))}
      </ol>
    </Card>
  )
}
