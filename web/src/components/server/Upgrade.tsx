// moving this server's world to another revision of its pack: what changes, what
// the world holds from mods that would leave, a playable preview on a copy of the
// world, and the move itself once the preview booted

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowUpCircle, Copy, Eye, MapPin, PackageMinus, PackagePlus, RefreshCw, Users } from 'lucide-react'
import { useState } from 'react'
import { Link } from 'react-router-dom'
import { api, isDown, type DescribedServer } from '../../api'
import { Badge, Button, Card, PhaseBadge, selectClass, useToast } from '../../ui'
import { upgradeApi, type Leaving, type UpgradePlan } from '../../upgradeApi'
import { CopyButton } from '../CopyButton'

/** ids the preview's world could not load ("Unknown registry key ... waystones:waystone"): what the move would really lose */
export function lostOnLoad(errorLines: string[]): string[] {
  const found = errorLines.flatMap((line) => [...line.matchAll(/Unknown registry key in .*?\]: ([a-z0-9_.-]+:[a-z0-9_./-]+)/g)].map((match) => match[1]))
  return [...new Set(found)]
}

/** one line per place a leaving mod shows up, in plain words */
export function footprintSentence(leaving: Leaving): string {
  if (!leaving.footprints.length) return 'nothing of it in the world'
  return leaving.footprints
    .map((footprint) => {
      const parts: string[] = []
      if (footprint.chunks) parts.push(`blocks in ${footprint.chunks} chunk${footprint.chunks === 1 ? '' : 's'} (e.g. ${footprint.examples[0]})`)
      if (footprint.entity_chunks) parts.push(`creatures in ${footprint.entity_chunks} chunk${footprint.entity_chunks === 1 ? '' : 's'}`)
      if (footprint.players.length) parts.push(`items carried by ${footprint.players.join(', ')}`)
      if (footprint.dimensions.length) parts.push(`a whole dimension (${footprint.dimensions.join(', ')})`)
      return parts.join('; ')
    })
    .join('; ')
}

function PlanView({ plan }: { plan: UpgradePlan }) {
  const { diff } = plan
  const nothing = !diff.added.length && !diff.removed.length && !diff.changed.length && !diff.target_changed
  if (nothing) return <div className="text-sm text-zinc-400">r{plan.to_revision} has the same mods as r{plan.from_revision}.</div>
  return (
    <div className="flex flex-col gap-3 text-sm" data-testid="upgrade-plan">
      {diff.target_changed && <div className="text-amber-300">Changes the game to {diff.target_changed}. Worlds can only move forward in Minecraft versions.</div>}
      {diff.added.length > 0 && (
        <div>
          <div className="flex items-center gap-1.5 font-medium text-grass-300">
            <PackagePlus className="size-4" /> Adds {diff.added.length}
          </div>
          <div className="mt-1 text-zinc-300">{diff.added.map((mod) => mod.title).join(', ')}</div>
          <div className="mt-1 text-xs text-zinc-500">New blocks and creatures appear in land explored from now on; rule changes (health, hunger) apply to everyone at once.</div>
        </div>
      )}
      {diff.changed.length > 0 && (
        <div>
          <div className="flex items-center gap-1.5 font-medium text-sky-300">
            <RefreshCw className="size-4" /> Updates {diff.changed.length}
          </div>
          <div className="mt-1 text-zinc-300">{diff.changed.map((change) => `${change.title} ${change.from} → ${change.to}`).join(', ')}</div>
        </div>
      )}
      {plan.leaving.length > 0 && (
        <div data-testid="leaving">
          <div className="flex items-center gap-1.5 font-medium text-red-300">
            <PackageMinus className="size-4" /> Removes {plan.leaving.length}
          </div>
          <ul className="mt-1 flex flex-col gap-1.5">
            {plan.leaving.map((leaving) => (
              <li key={leaving.project_id} data-testid={`leaving-${leaving.project_id}`}>
                <span className="font-medium text-zinc-100">{leaving.title}</span>{' '}
                <span className={leaving.footprints.length ? 'text-red-200/90' : 'text-zinc-400'}>: {footprintSentence(leaving)}</span>
              </li>
            ))}
          </ul>
          <div className="mt-1 text-xs text-zinc-500">
            What a removed mod owns turns to air or vanishes once those chunks load. Scanned {plan.scan.chunks_read} chunks in {plan.scan.worlds.join(', ') || 'no world yet'}
            {plan.scan.unreadable_chunks > 0 && `; ${plan.scan.unreadable_chunks} could not be read`}.
          </div>
        </div>
      )}
      {(plan.players ?? []).length > 0 && (
        <div data-testid="changed-players">
          <div className="flex items-center gap-1.5 font-medium text-amber-300">
            <Users className="size-4" /> Players with changed stats
          </div>
          <ul className="mt-1 flex flex-col gap-1">
            {(plan.players ?? []).map((player) => (
              <li key={player.uuid}>
                <span className="font-medium text-zinc-100">{player.name}</span>:{' '}
                {player.changed.map((stat) => `${stat.label} ${stat.base} instead of ${stat.vanilla}${stat.likely_source ? ` (probably ${stat.likely_source.split(':')[0]})` : ''}`).join('; ')}
              </li>
            ))}
          </ul>
          <div className="mt-1 text-xs text-zinc-500">A mod wrote these into the players' saves, and removing it does not undo them. The move puts them back to vanilla unless you untick it below.</div>
        </div>
      )}
    </div>
  )
}

function PreviewCard({ previewId, server, booted, changedPlayers }: { previewId: string; server: DescribedServer; booted: boolean; changedPlayers: number }) {
  const [resetStats, setResetStats] = useState(true)
  const toast = useToast()
  const queryClient = useQueryClient()
  const preview = useQuery({ queryKey: ['server', previewId], queryFn: () => api.server(previewId), refetchInterval: 3000 })
  const running = !isDown(server.status.phase)
  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['upgrade', server.server.id] })
    queryClient.invalidateQueries({ queryKey: ['servers'] })
    queryClient.invalidateQueries({ queryKey: ['server', server.server.id] })
  }
  const end = useMutation({ mutationFn: () => upgradeApi.endPreview(server.server.id), onSuccess: refresh })
  const move = useMutation({
    mutationFn: () => upgradeApi.move(server.server.id, resetStats),
    onSuccess: (result) => {
      toast('green', result.description)
      refresh()
    },
    onError: (error) => toast('red', String(error)),
  })
  const described = preview.data
  return (
    <div className="flex flex-col gap-3 rounded-xl border border-violet-500/30 bg-violet-500/5 p-3" data-testid="preview">
      <div className="flex flex-wrap items-center gap-2">
        <Eye className="size-4 text-violet-300" />
        <span className="font-medium text-zinc-100">Preview on r{described?.server.revision ?? '…'}</span>
        {described && <PhaseBadge phase={described.status.phase} testId="preview-phase" />}
        <Link to={`/servers/${previewId}`} className="ml-auto text-xs text-violet-300 hover:text-violet-200">
          console and details
        </Link>
      </div>
      <div className="text-xs text-zinc-400">
        A copy of this world and its settings. Join it, walk around, open your chests and see how it feels; nothing you do there touches the real world.
      </div>
      {described?.addresses.map((entry) => (
        <CopyButton key={entry.address} text={entry.address} className="flex w-full items-center gap-2 text-left font-mono text-zinc-100 hover:text-violet-200">
          {entry.address} <Copy className="size-3.5" />
          <span className="ml-auto font-sans text-xs text-zinc-500">{entry.label}</span>
        </CopyButton>
      ))}
      {described && described.status.players.length > 0 && (
        <div className="flex items-center gap-1.5 text-xs text-zinc-300">
          <Users className="size-3.5" /> {described.status.players.join(', ')} looking around
        </div>
      )}
      {described && lostOnLoad(described.status.error_lines).length > 0 && (
        <div className="text-xs text-red-200/90" data-testid="lost-on-load">
          The preview could not load {lostOnLoad(described.status.error_lines).join(', ')}: in the real world those would turn to air.
        </div>
      )}
      {described && described.status.repairs.length > 0 && <div className="text-xs text-amber-300">Autofix on the preview: {described.status.repairs.join('; ')}</div>}
      {changedPlayers > 0 && (
        <label className="flex items-center gap-2 text-xs text-zinc-300">
          <input type="checkbox" data-testid="reset-player-stats" checked={resetStats} onChange={(event) => setResetStats(event.target.checked)} />
          Put {changedPlayers === 1 ? "the player's" : `${changedPlayers} players'`} changed stats back to vanilla while moving
        </label>
      )}
      <div className="flex flex-wrap gap-2">
        <Button
          variant="primary"
          data-testid="move-server"
          disabled={!booted || running}
          busy={move.isPending}
          onClick={() => confirm(`Back up ${server.server.name}'s world and move it to r${described?.server.revision}?`) && move.mutate()}
        >
          <ArrowUpCircle className="size-4" /> Move {server.server.name} to r{described?.server.revision ?? '…'}
        </Button>
        <Button variant="ghost" busy={end.isPending} onClick={() => end.mutate()} data-testid="end-preview">
          End preview
        </Button>
      </div>
      {!booted && <div className="text-xs text-zinc-500">Moving unlocks once the preview says Done.</div>}
      {booted && running && <div className="text-xs text-amber-300">Stop {server.server.name} first (with a countdown, so nobody is cut off), then move it.</div>}
    </div>
  )
}

export default function UpgradePanel({ described }: { described: DescribedServer }) {
  const { server } = described
  const queryClient = useQueryClient()
  const pack = useQuery({ queryKey: ['pack', server.pack_id], queryFn: () => api.pack(server.pack_id!), enabled: !!server.pack_id })
  const latest = pack.data?.pack?.latest_revision ?? server.revision ?? 0
  const [chosen, setChosen] = useState<number | null>(null)
  const target = chosen ?? latest
  const plan = useQuery({
    queryKey: ['upgrade', server.id, target],
    queryFn: () => upgradeApi.plan(server.id, target),
    enabled: !!server.pack_id && target !== server.revision,
    refetchInterval: 5000,
  })
  const start = useMutation({
    mutationFn: () => upgradeApi.startPreview(server.id, target),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['upgrade', server.id] }),
  })
  if (!server.pack_id || server.preview_of) return null
  const others = (pack.data?.revisions ?? []).filter((revision) => revision.number !== server.revision).sort((a, b) => b.number - a.number)
  return (
    <Card className="flex flex-col gap-3 p-4" data-testid="upgrade">
      <div className="flex flex-wrap items-center gap-2">
        <MapPin className="size-4 text-violet-300" />
        <span className="font-medium text-zinc-100">Pack version</span>
        <Badge tone="violet">r{server.revision}</Badge>
        {latest > (server.revision ?? 0) ? <Badge tone="amber">r{latest} is newer</Badge> : <span className="text-xs text-zinc-500">the newest</span>}
        {others.length > 0 && (
          <select data-testid="upgrade-target" className={selectClass + ' ml-auto h-8 text-xs'} value={target} onChange={(event) => setChosen(Number(event.target.value))}>
            <option value={server.revision ?? 0}>stay on r{server.revision}</option>
            {others.map((revision) => (
              <option key={revision.number} value={revision.number}>
                preview r{revision.number}: {revision.message.slice(0, 40)}
              </option>
            ))}
          </select>
        )}
      </div>
      <div className="text-xs text-zinc-500">This server stays on r{server.revision} however the pack changes, until you move it.</div>
      {target !== server.revision && plan.data && <PlanView plan={plan.data} />}
      {target !== server.revision && plan.isLoading && <div className="text-sm text-zinc-500">Scanning the world…</div>}
      {plan.data?.preview ? (
        <PreviewCard previewId={plan.data.preview.id} server={described} booted={plan.data.preview_booted} changedPlayers={plan.data.players?.length ?? 0} />
      ) : (
        target !== server.revision && (
          <div className="flex flex-wrap items-center gap-2">
            <Button data-testid="start-preview" busy={start.isPending} onClick={() => start.mutate()}>
              <Eye className="size-4" /> Preview r{target} on a copy of this world
            </Button>
            {start.isError && <span className="text-xs text-red-300">{String(start.error)}</span>}
          </div>
        )
      )}
    </Card>
  )
}
