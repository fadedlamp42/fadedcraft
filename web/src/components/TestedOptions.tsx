// options autofix proved with a trial boot but will not apply on its own, because
// they change mods you chose. gentlest first: another build of the mod, then the
// pack without it. approving one writes it as the next revision.

import { CheckCircle2, FlaskConical, XCircle } from 'lucide-react'
import type { TestedOption } from '../api'
import { Button, Card } from '../ui'

export default function TestedOptions({ options, onApprove, approving }: { options: TestedOption[]; onApprove: (option: TestedOption) => void; approving: TestedOption | null }) {
  if (options.length === 0) return null
  return (
    <Card className="flex flex-col gap-2 border-sky-500/30 p-4" data-testid="tested-options">
      <div className="flex items-center gap-2 font-semibold text-sky-300">
        <FlaskConical className="size-4" /> Tested for you, waiting for your approval
      </div>
      <p className="text-sm text-zinc-400">
        What is left would change mods you chose, so fadedcraft tried the options on a throwaway server without saving anything. Approving one makes it the next revision.
      </p>
      {options.map((option) => (
        <div key={JSON.stringify(option.action)} className="flex items-center gap-3 rounded-lg bg-ink-850 px-3 py-2 text-sm" data-testid="tested-option">
          {option.boots ? <CheckCircle2 className="size-4 shrink-0 text-grass-400" /> : <XCircle className="size-4 shrink-0 text-red-400" />}
          <div className="min-w-0 flex-1">
            <div className="text-zinc-100">{option.label}</div>
            <div className="text-xs text-zinc-500">{option.boots ? option.note : `still broken: ${option.note}`}</div>
          </div>
          {option.boots && (
            <Button size="sm" variant="primary" data-testid="approve-option" busy={approving === option} onClick={() => onApprove(option)}>
              Approve
            </Button>
          )}
        </div>
      ))}
    </Card>
  )
}
