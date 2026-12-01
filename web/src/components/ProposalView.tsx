// what an edit would do, before it is written: added, removed, changed, and what cannot be had

import { AlertTriangle, ArrowRight, Minus, Plus } from 'lucide-react'
import type { Proposal } from '../api'
import { Badge, Button, Card } from '../ui'

export default function ProposalView({
  title,
  proposal,
  onCommit,
  onCancel,
  committing,
  allowPartial,
}: {
  title: string
  proposal: Proposal
  onCommit: () => void
  onCancel: () => void
  committing?: boolean
  allowPartial?: boolean
}) {
  const { diff, resolution } = proposal
  const blocked = resolution.unavailable.length > 0 || resolution.conflicts.length > 0
  const empty = !diff.target_changed && !diff.added.length && !diff.removed.length && !diff.changed.length
  return (
    <Card data-testid="proposal" className="flex flex-col gap-4 p-5">
      <div className="flex items-center justify-between">
        <div className="text-lg font-semibold text-zinc-50">{title}</div>
        <code className="rounded bg-ink-800 px-2 py-1 text-xs text-zinc-300">{proposal.message}</code>
      </div>
      {empty && <div className="text-sm text-zinc-400">Everything is already on its newest compatible build.</div>}
      {diff.target_changed && <Badge tone="sky">target → {diff.target_changed}</Badge>}
      <div className="grid gap-2 text-sm md:grid-cols-2">
        {diff.added.map((mod) => (
          <div key={mod.project_id} className="flex items-center gap-2 text-grass-300">
            <Plus className="size-4" /> {mod.title} <span className="font-mono text-xs text-zinc-500">{mod.version_number}</span>
          </div>
        ))}
        {diff.removed.map((mod) => (
          <div key={mod.project_id} className="flex items-center gap-2 text-red-300">
            <Minus className="size-4" /> {mod.title}
          </div>
        ))}
        {diff.changed.map((change) => (
          <div key={change.project_id} className="flex items-center gap-2 text-amber-200">
            <ArrowRight className="size-4" /> {change.title}
            <span className="font-mono text-xs text-zinc-500">
              {change.from} → {change.to}
            </span>
          </div>
        ))}
      </div>
      {blocked && (
        <div className="rounded-xl border border-red-500/30 bg-red-950/20 p-3 text-sm" data-testid="unavailable">
          <div className="mb-1 flex items-center gap-2 font-semibold text-red-300">
            <AlertTriangle className="size-4" /> Not everything resolves
          </div>
          {resolution.unavailable.map((entry) => (
            <div key={entry.project_id} className="text-red-200/90">
              {entry.title}: {entry.reason}
            </div>
          ))}
          {resolution.conflicts.map((conflict) => (
            <div key={conflict.project_id + conflict.incompatible_with} className="text-red-200/90">
              {conflict.title} declares itself incompatible with {conflict.incompatible_with_title}
            </div>
          ))}
        </div>
      )}
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button data-testid="commit" variant="primary" disabled={empty || (blocked && !allowPartial)} busy={committing} onClick={onCommit}>
          {blocked ? 'Commit without the unavailable mods' : 'Commit as new revision'}
        </Button>
      </div>
    </Card>
  )
}
