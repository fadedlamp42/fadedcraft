// the rating page she visits when she wants to (Peter, 12-19: "chat + a rating
// page, not shoved in her face when the page opens"): a pack's mods, the ones she
// has not rated first, each opening her word picker. nothing here asks on its own

import { useQuery } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { useState } from 'react'
import { usePlayer } from '../../player'
import { tasteApi, type PackTasteMod } from '../../tasteApi'
import { Button, Card, ModIcon } from '../../ui'
import { FitBadge, KeepToggle } from './PackTastePanels'
import PlayerPicker from './PlayerPicker'
import WordPicker from './WordPicker'

const PAGE = 30

type Showing = 'unrated' | 'rated' | 'all'

export default function RateMods({ packId, onChanged }: { packId: string; onChanged: () => void }) {
  const [player] = usePlayer()
  const taste = useQuery({
    queryKey: ['pack-taste', packId],
    queryFn: () => tasteApi.packTaste(packId),
  })
  const [showing, setShowing] = useState<Showing>('unrated')
  const [withLibraries, setWithLibraries] = useState(false)
  const [open, setOpen] = useState<string | null>(null)
  const [limit, setLimit] = useState(PAGE)
  const ratedByMe = (mod: PackTasteMod) => mod.ratings.some((rating) => rating.who === player)
  const everyMod = (taste.data?.mods ?? []).filter((mod) => withLibraries || !mod.required_by)
  // the open mod stays in the list while she rates it, even once it no longer matches the filter
  const matches = (mod: PackTasteMod) => mod.project_id === open || showing === 'all' || (showing === 'unrated' ? !ratedByMe(mod) : ratedByMe(mod))
  const mods = everyMod.filter(matches)
  if (!player)
    return (
      <Card className="p-4">
        <PlayerPicker />
      </Card>
    )
  if (!taste.data) return <div className="text-zinc-500">Loading…</div>
  const words = taste.data.words ?? []
  const rated = (taste.data.mods ?? []).filter(ratedByMe).length
  return (
    <div className="flex flex-col gap-3" data-testid="rate-mods">
      <p className="text-sm text-zinc-400">
        Rate what you like, when you like: {rated} of {taste.data.mods.length} rated by {player}. Tap a mod, then a word, then slide 1 to 10. Fade reads these and stops suggesting
        mods you rate 1 to 3.
      </p>
      <div className="scrollbar-thin flex gap-1 overflow-x-auto">
        {(['unrated', 'rated', 'all'] as const).map((name) => (
          <Button key={name} size="sm" variant={showing === name ? 'primary' : 'secondary'} data-testid={`rate-show-${name}`} onClick={() => setShowing(name)}>
            {name === 'unrated' ? 'Not rated yet' : name === 'rated' ? 'Rated' : 'All'}
          </Button>
        ))}
        <label className="ml-2 flex shrink-0 items-center gap-2 text-sm text-zinc-400">
          <input type="checkbox" checked={withLibraries} onChange={(event) => setWithLibraries(event.target.checked)} /> libraries too
        </label>
      </div>
      <Card className="divide-y divide-ink-700">
        {mods.length === 0 && <div className="p-6 text-center text-sm text-zinc-400">{showing === 'unrated' ? 'Every mod here has a rating from you.' : 'Nothing here yet.'}</div>}
        {mods.slice(0, limit).map((mod) => (
          <div key={mod.project_id} className="flex flex-col gap-2 px-3 py-2" data-testid={`rate-${mod.slug}`}>
            <div className="flex items-center gap-3">
              <button
                type="button"
                className="flex min-h-11 min-w-0 flex-1 items-center gap-3 text-left"
                aria-expanded={open === mod.project_id}
                onClick={() => setOpen(open === mod.project_id ? null : mod.project_id)}
              >
                <ModIcon url={mod.icon_url} title={mod.title} />
                <span className="min-w-0 flex-1">
                  <span className={clsx('block truncate font-medium', ratedByMe(mod) ? 'text-grass-200' : 'text-zinc-100')}>{mod.title}</span>
                  {mod.summary && <span className="block truncate text-xs text-zinc-500">{mod.summary}</span>}
                </span>
              </button>
              <FitBadge fit={mod.fit} />
              <KeepToggle packId={packId} mod={mod} onChanged={onChanged} />
            </div>
            {open === mod.project_id && <WordPicker projectId={mod.project_id} title={mod.title} packId={packId} ratings={mod.ratings} words={words} />}
          </div>
        ))}
      </Card>
      {mods.length > limit && (
        <Button onClick={() => setLimit(limit + PAGE)} data-testid="rate-more">
          Show {Math.min(PAGE, mods.length - limit)} more
        </Button>
      )}
    </div>
  )
}
