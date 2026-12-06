/**
 * where one mod in a pack runs: both sides, the server only, or clients only.
 * changing it commits a new revision, like pinning a version does. server
 * only keeps a mod off players' machines; Aged's C2ME crashed every client it
 * was installed on (12-05).
 */
import { useMutation } from '@tanstack/react-query'
import { api, placementOf, type PackMod, type Placement } from '../api'
import { useToast } from '../ui'

const LABELS: Record<Placement, string> = { both: 'Both sides', server_only: 'Server only', client_only: 'Clients only' }
const PLACEMENTS: Placement[] = ['both', 'server_only', 'client_only']

export default function PlacementPicker({ packId, mod, onChanged }: { packId: string; mod: PackMod; onChanged: () => void }) {
  const toast = useToast()
  const place = useMutation({
    mutationFn: (placement: Placement) => api.commit(packId, { placements: { [mod.project_id]: placement } }),
    onSuccess: (result) => {
      onChanged()
      toast(result.committed ? 'green' : 'neutral', result.committed ? `${result.proposal.message} → r${result.revision}` : (result.reason ?? 'unchanged'))
    },
  })
  return (
    <select
      data-testid={`place-${mod.slug}`}
      aria-label={`Where ${mod.title} runs`}
      className="h-7 rounded-md border border-ink-600 bg-ink-800 px-2 text-[11px] text-zinc-300"
      value={placementOf(mod)}
      disabled={place.isPending}
      onChange={(event) => {
        const chosen = PLACEMENTS.find((placement) => placement === event.target.value)
        if (chosen) place.mutate(chosen)
      }}
      title="where this mod runs"
    >
      {PLACEMENTS.map((placement) => (
        <option key={placement} value={placement}>
          {LABELS[placement]}
        </option>
      ))}
    </select>
  )
}
