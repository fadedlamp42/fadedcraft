/**
 * mods the pack puts on players' computers although their authors say only the
 * server needs them (server/src/server_only.rs). a label is only a claim, so
 * nothing changes until the person picks which to move: that makes one new
 * revision with them server only, and starts its pre-flight right away, whose
 * client check is the proof. if a client turns out to need one, the check's
 * crash names it, and it goes back with its "where it runs" picker.
 */
import { useMutation, useQuery } from '@tanstack/react-query'
import { ServerCog } from 'lucide-react'
import { useState } from 'react'
import { api } from '../api'
import { Badge, Button, Card, useToast } from '../ui'

export default function ServerOnlySuggestions({ packId, revision, onChanged }: { packId: string; revision: number; onChanged: () => void }) {
  const toast = useToast()
  const suggestions = useQuery({ queryKey: ['server-only', packId, revision], queryFn: () => api.serverOnly(packId, revision), staleTime: 5 * 60_000 })
  const [open, setOpen] = useState(false)
  // author-labeled server-only mods start ticked, "optional on clients" ones unticked; the person flips either
  const [flipped, setFlipped] = useState<Set<string>>(new Set())
  const candidates = suggestions.data?.candidates ?? []
  const chosen = new Set(candidates.filter((candidate) => candidate.suggested !== flipped.has(candidate.project_id)).map((candidate) => candidate.project_id))
  const suggestedCount = candidates.filter((candidate) => candidate.suggested).length
  const move = useMutation({
    mutationFn: async () => {
      const placements = Object.fromEntries([...chosen].map((projectId) => [projectId, 'server_only' as const]))
      const message = `Server only by their authors' labels: ${chosen.size} mod${chosen.size === 1 ? '' : 's'} (the client check proves it)`
      const result = await api.commit(packId, { placements, message })
      if (!result.committed || !result.revision) throw new Error(result.reason ?? 'the pack could not take that change')
      // no autofix: the pre-flight tests exactly this change
      await api.verifyWith(packId, result.revision, false)
      return result.revision
    },
    onSuccess: (made) => {
      setOpen(false)
      onChanged()
      toast('green', `r${made} is being tested. If players can't join it, its client check names the mod to put back on both sides.`)
    },
    onError: (error) => toast('red', String(error)),
  })
  if (!candidates.length) return null
  return (
    <Card className="flex flex-col gap-2 p-3" data-testid="server-only">
      <button className="flex min-h-11 items-center gap-2 text-left" onClick={() => setOpen((shown) => !shown)} data-testid="server-only-toggle" aria-expanded={open}>
        <ServerCog className="size-4 shrink-0 text-sky-300" />
        <span className="flex-1 text-sm text-zinc-200">
          {suggestedCount > 0
            ? `${suggestedCount} mod${suggestedCount === 1 ? '' : 's'} could stay off players' computers`
            : `${candidates.length} mod${candidates.length === 1 ? '' : 's'} might stay off players' computers`}
        </span>
        <span className="text-xs text-zinc-400">{open ? 'Hide' : 'Review'}</span>
      </button>
      {open && (
        <>
          <p className="text-xs text-zinc-400">
            Their authors say players don't need them. Server only means smaller downloads and fewer ways for a player's game to crash. The ticked ones are labeled server only by their authors; the others are "optional", which often still adds something on players' computers. They go into one new revision, which is tested right away with a real client joining.
          </p>
          <div className="flex flex-col divide-y divide-ink-700">
            {candidates.map((candidate) => (
              <label key={candidate.project_id} className="flex min-h-11 items-start gap-3 py-2" data-testid={`server-only-${candidate.slug}`}>
                <input
                  type="checkbox"
                  className="mt-1 size-4"
                  checked={chosen.has(candidate.project_id)}
                  onChange={() =>
                    setFlipped((current) => {
                      const next = new Set(current)
                      if (next.has(candidate.project_id)) next.delete(candidate.project_id)
                      else next.add(candidate.project_id)
                      return next
                    })
                  }
                />
                <span className="min-w-0 flex-1">
                  <span className="flex flex-wrap items-center gap-2 text-sm text-zinc-100">
                    {candidate.title} <Badge tone={candidate.label === 'server only' ? 'sky' : 'neutral'}>{candidate.label}</Badge>
                  </span>
                  <span className="block text-xs text-zinc-500">{candidate.why}</span>
                </span>
              </label>
            ))}
          </div>
          <Button variant="primary" disabled={!chosen.size} busy={move.isPending} onClick={() => move.mutate()} data-testid="server-only-apply">
            Make r{revision + 1} with {chosen.size} server only and test it
          </Button>
        </>
      )}
    </Card>
  )
}
