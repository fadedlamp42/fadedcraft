// app-wide settings: the one switch for every ai feature (Fade), his web search on
// its own (only when the machine has a key), what he has spent today, who is
// playing on this device, and the kinds of mods she wants in any pack

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { fadeApi } from '../fadeApi'
import FadeGhost from '../components/fade/FadeGhost'
import PlayerPicker from '../components/taste/PlayerPicker'
import { usePlayer } from '../player'
import { CATEGORY_WORDS, tasteApi } from '../tasteApi'
import { Card, useToast } from '../ui'
import { useTitle } from '../title'

/** Modrinth categories she calls non-negotiable: Fade never removes a mod in one, from any pack */
function NonNegotiable() {
  const [player] = usePlayer()
  const toast = useToast()
  const queryClient = useQueryClient()
  const taste = useQuery({ queryKey: ['taste'], queryFn: tasteApi.overview })
  const toggle = useMutation({
    mutationFn: ({ category, on }: { category: string; on: boolean }) => (on ? tasteApi.protectCategory(category, player) : tasteApi.unprotectCategory(category)),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['taste'] }),
    onError: (error) => toast('red', String(error)),
  })
  const protectedNow = taste.data?.categories ?? []
  return (
    <Card className="flex flex-col gap-3 p-4" data-testid="non-negotiable">
      <div>
        <div className="font-semibold text-zinc-100">Non-negotiable in any pack</div>
        <div className="mt-1 text-sm text-zinc-400">Fade never removes a mod in a ticked category unless you name that mod yourself. A single mod is kept with the lock on its pack's mod list.</div>
      </div>
      {!player && <div className="text-sm text-amber-300">Say who's playing on this device first.</div>}
      <div className="grid gap-1 sm:grid-cols-2">
        {Object.entries(CATEGORY_WORDS).map(([category, words]) => {
          const set = protectedNow.find((entry) => entry.category === category)
          return (
            <label key={category} className="flex items-center gap-2 text-sm text-zinc-200" data-testid={`category-${category}`}>
              <input type="checkbox" checked={!!set} disabled={!player || toggle.isPending} onChange={(event) => toggle.mutate({ category, on: event.target.checked })} />
              <span>
                <span className="capitalize">{category}</span> <span className="text-zinc-500">({words}{set ? `, by ${set.who}` : ''})</span>
              </span>
            </label>
          )
        })}
      </div>
    </Card>
  )
}

export default function Settings() {
  const queryClient = useQueryClient()
  const status = useQuery({ queryKey: ['fade'], queryFn: fadeApi.status })
  const toggle = useMutation({
    mutationFn: (enabled: boolean) => fadeApi.setEnabled(enabled),
    onSuccess: (next) => queryClient.setQueryData(['fade'], next),
  })
  const webSearch = useMutation({
    mutationFn: (on: boolean) => fadeApi.setWebSearch(on),
    onSuccess: (next) => queryClient.setQueryData(['fade'], next),
  })
  const fade = status.data
  useTitle('Settings')
  return (
    <div className="flex flex-col gap-6">
      <h1 className="text-2xl font-bold tracking-tight text-zinc-50 md:text-3xl">Settings</h1>
      <Card className="flex flex-col gap-2 p-4" data-testid="player-settings">
        <div className="font-semibold text-zinc-100">Who's playing on this device</div>
        <PlayerPicker compact={false} />
        <div className="text-xs text-zinc-500">Ratings, keep marks and what you tell Fade are saved under this name. Each device says it once.</div>
      </Card>
      <NonNegotiable />
      <Card className="flex flex-col gap-4 p-4" data-testid="ai-settings">
        <div className="flex items-start gap-4">
          <FadeGhost pose={fade?.enabled ? 'happy' : 'sad'} pixel={3} particles={!!fade?.enabled} />
          <div className="flex-1">
            <div className="font-semibold text-zinc-100">AI assistant (Fade)</div>
            <div className="mt-1 text-sm text-zinc-400">
              Fade floats in the corner and helps find mods, explain packs and set up servers. He only proposes changes; you tap Apply. Off means no Fade, no AI
              features, and nothing sent to the AI service.
            </div>
          </div>
          <button
            role="switch"
            aria-checked={!!fade?.switch}
            data-testid="ai-switch"
            disabled={!fade || toggle.isPending}
            onClick={() => fade && toggle.mutate(!fade.switch)}
            className={clsx('relative h-8 w-14 shrink-0 rounded-full transition-colors', fade?.switch ? 'bg-grass-500' : 'bg-ink-600')}
          >
            <span className={clsx('absolute top-1 size-6 rounded-full bg-white transition-all', fade?.switch ? 'left-7' : 'left-1')} />
          </button>
        </div>
        {fade && !fade.has_key && <div className="text-sm text-amber-300">No AI key is configured on this machine, so Fade stays away whatever the switch says.</div>}
        {fade?.web_search?.configured && (
          <div className="flex items-start gap-4 border-t border-ink-700 pt-4" data-testid="web-search-setting">
            <div className="flex-1">
              <div className="text-sm font-medium text-zinc-100">Web search</div>
              <div className="mt-1 text-xs text-zinc-400">
                Fade can look things up on the web (is a mod maintained, what an error means), up to 3 searches per message at about a cent each, counted in the daily cap.
              </div>
            </div>
            <button
              role="switch"
              aria-checked={fade.web_search.enabled}
              data-testid="web-search-switch"
              disabled={webSearch.isPending}
              onClick={() => webSearch.mutate(!fade.web_search?.enabled)}
              className={clsx('relative h-8 w-14 shrink-0 rounded-full transition-colors', fade.web_search.enabled ? 'bg-grass-500' : 'bg-ink-600')}
            >
              <span className={clsx('absolute top-1 size-6 rounded-full bg-white transition-all', fade.web_search.enabled ? 'left-7' : 'left-1')} />
            </button>
          </div>
        )}
        {fade?.has_key && (
          <div className="text-xs text-zinc-500" data-testid="ai-spend">
            {fade.model}: ${fade.spent_today_usd.toFixed(4)} spent today of the ${fade.daily_cap_usd.toFixed(2)} daily cap. Past the cap Fade rests until tomorrow.
          </div>
        )}
      </Card>
    </div>
  )
}
