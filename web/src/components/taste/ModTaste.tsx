// the mod drawer's share of her taste: what the mod really is, read from its jar
// (for the mods whose Modrinth page says nothing and shows no pictures), and her
// words for it

import { useQuery } from '@tanstack/react-query'
import { tasteApi } from '../../tasteApi'
import WordPicker from './WordPicker'

/** what the jar report says, when the pack this drawer was opened from pins the mod */
export function ModReportView({ packId, projectId }: { packId: string; projectId: string }) {
  const report = useQuery({ queryKey: ['mod-report', packId, projectId], queryFn: () => tasteApi.report(packId, projectId), retry: false, staleTime: 3_600_000 })
  if (report.isError || !report.data) return null
  const read = report.data.report
  const evidence = report.data.evidence
  if (!read)
    return report.data.error ? <div className="text-xs text-zinc-500">Not read from its jar yet: {report.data.error}</div> : null
  return (
    <div className="flex flex-col gap-1.5 rounded-xl border border-ink-700 bg-ink-850 p-3 text-sm" data-testid="mod-report">
      <div className="text-xs font-semibold text-zinc-400">What's inside (read from the mod's own files)</div>
      <p className="text-zinc-200">{read.summary}</p>
      {read.adds.length > 0 && (
        <ul className="ml-4 list-disc text-zinc-300">
          {read.adds.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      )}
      {read.mechanics.filter((claim) => claim.kind === 'changes').length > 0 && (
        <div className="text-xs text-amber-200">
          Changes for every player: {read.mechanics.filter((claim) => claim.kind === 'changes').map((claim) => `${claim.mechanic} (${claim.how})`).join('; ')}
        </div>
      )}
      {read.watch_out.length > 0 && <div className="text-xs text-red-300">Watch out: {read.watch_out.join('; ')}</div>}
      {evidence.blocks + evidence.items + evidence.creatures > 0 && (
        <div className="text-xs text-zinc-500">
          {evidence.blocks} blocks, {evidence.items} items, {evidence.creatures} creatures
          {evidence.names.length > 0 && `: ${evidence.names.slice(0, 12).join(', ')}`}
        </div>
      )}
    </div>
  )
}

/** her words and strengths for one mod, from anywhere a mod is shown */
export default function ModTaste({ projectId, title, packId }: { projectId: string; title: string; packId: string | null }) {
  const ratings = useQuery({ queryKey: ['pack-taste', 'ratings', projectId, packId], queryFn: () => tasteApi.ratings(projectId, packId) })
  const overview = useQuery({ queryKey: ['taste'], queryFn: tasteApi.overview })
  if (!ratings.data || !overview.data) return null
  return (
    <div className="flex flex-col gap-2" data-testid="mod-taste">
      <div className="text-xs font-semibold text-zinc-400">Your words for it</div>
      <WordPicker projectId={projectId} title={title} packId={packId} ratings={ratings.data.ratings ?? []} words={overview.data.words ?? []} onChanged={() => void ratings.refetch()} />
    </div>
  )
}
