// one card Fade proposes: what it would do, and an Apply button that does it
// through the app's own routes. nothing on a card happens before Apply, except
// drive cards, which only move around (see fadeDrive.ts)

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Check } from 'lucide-react'
import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { api } from '../../api'
import { bundlesApi } from '../../bundlesApi'
import type { FadeCard } from '../../fadeApi'
import { LIKING, strengthWords, tasteApi } from '../../tasteApi'
import { Button, useToast } from '../../ui'
import { upgradeApi } from '../../upgradeApi'

/** how many moved builds a card lists by name before it only counts them */
const BUILDS_LISTED = 6

export function CardView({ card, onDone, conversationId }: {
  card: FadeCard
  onDone?: (outcome: string) => void
  /** the chat this card is in: a pre-flight started here reports back here when it finishes */
  conversationId?: string | null
}) {
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const [state, setState] = useState<'waiting' | 'applied' | 'dismissed'>('waiting')
  const apply = useMutation({
    mutationFn: async () => {
      if (card.kind === 'drive') return 'moved'
      if (card.kind === 'server_action') {
        const countdown = { delay_seconds: card.countdown_seconds, announce: card.countdown_seconds > 0 }
        if (card.action === 'start') await api.startServer(card.server_id)
        if (card.action === 'stop') await api.stopServerIn(card.server_id, countdown)
        if (card.action === 'restart') await api.restartServer(card.server_id, countdown)
        navigate(`/servers/${card.server_id}`)
        return `${card.action} ${card.server_name}${card.countdown_seconds ? ` after a ${card.countdown_seconds}s countdown` : ''}`
      }
      if (card.kind === 'preview') {
        const preview = await upgradeApi.startPreview(card.server_id, card.revision)
        navigate(`/servers/${card.server_id}`)
        return `started a preview of ${card.server_name} on r${card.revision} (preview id ${preview.server.id}, join at ${preview.addresses.map((entry) => entry.address).join(' / ')})`
      }
      if (card.kind === 'move') {
        const moved = await upgradeApi.move(card.server_id)
        navigate(`/servers/${card.server_id}`)
        return moved.description
      }
      if (card.kind === 'end_preview') {
        await upgradeApi.endPreview(card.server_id)
        return `ended the preview of ${card.server_name}`
      }
      if (card.kind === 'new_pack') {
        const made = await api.createPack({ name: card.name, game_version: card.game_version, loader: card.loader, mods: card.mods, allow_partial: true })
        if (!made.created || !made.id) throw new Error('the pack could not be made')
        const leftOutIds = made.proposal.resolution.unavailable.map((entry) => entry.project_id)
        for (const bundleId of card.bundle_ids) await bundlesApi.recordUse(made.id, bundleId, leftOutIds)
        navigate(`/packs/${made.id}`)
        return `made the pack ${card.name} (id ${made.id}, r${made.revision}, ${made.proposal.lockfile.mods.length} mods)`
      }
      if (card.kind === 'verify') {
        await api.verify(card.pack_id, card.revision, conversationId)
        navigate(`/packs/${card.pack_id}`)
        return `started the pre-flight of ${card.pack_name} r${card.revision}`
      }
      if (card.kind === 'new_server') {
        const hosted = await api.createServer({ name: card.name, pack_id: card.pack_id, revision: card.revision, memory: card.memory ?? undefined })
        navigate(`/servers/${hosted.server.id}`)
        return `started the server ${hosted.server.name} (id ${hosted.server.id}) at ${hosted.addresses.map((entry) => entry.address).join(' / ')}`
      }
      if (card.kind === 'bundle_change') {
        const saved = card.bundle_id
          ? await bundlesApi.update(card.bundle_id, card.name, card.description, card.project_ids)
          : await bundlesApi.create(card.name, card.description, card.project_ids)
        return `Saved the bundle ${saved.name}`
      }
      if (card.kind === 'pack_change') {
        const result = await api.commit(card.pack_id, {
          add: card.edit.add,
          remove: card.edit.remove,
          message: card.edit.message ?? undefined,
          game_version: card.edit.game_version ?? undefined,
          loader: card.edit.loader ?? undefined,
          update_all: card.edit.update_all || undefined,
          allow_partial: card.edit.allow_partial || undefined,
          // "remove with what needs it": without these the removal comes back as kept
          remove_dependents: card.edit.remove_dependents || undefined,
          remove_exclusive_dependencies: card.edit.remove_exclusive_dependencies || undefined,
          placements: card.edit.placements,
          // one mod to a chosen build, or the whole pack back to an earlier revision's builds
          pin: card.edit.pin && Object.keys(card.edit.pin).length > 0 ? card.edit.pin : undefined,
          restore_from: card.edit.restore_from ?? undefined,
        })
        if (!result.committed) throw new Error(result.reason ?? 'the pack could not take that change')
        return `Saved as r${result.revision}`
      }
      if (card.kind === 'reset_player_stats') {
        const result = await api.resetPlayerStats(card.server_id, card.player ?? undefined)
        return result.reset.length > 0 ? result.reset.join('; ') : 'nothing needed resetting'
      }
      if (card.kind === 'config_change') {
        const result = await api.setFileKeys(card.server_id, card.path, card.changes.map(([key, , to]) => [key, to]))
        const changes = card.changes.map(([key, from, to]) => `${key} ${from} -> ${to}`).join(', ')
        // while it runs the change waits for the next start, so a mod saving its settings on shutdown cannot undo it
        if (result.queued) return `queued ${changes} in ${card.path}: it is written when ${card.server_name} next starts, so restart it to apply`
        return `changed ${changes} in ${card.path}`
      }
      if (card.kind === 'command') {
        const result = await api.command(card.server_id, card.command)
        return `ran "${card.command}" on ${card.server_name}${result.output.trim() ? `: ${result.output.trim()}` : ''}`
      }
      if (card.kind === 'rating') {
        for (const [word, strength] of card.ratings) await tasteApi.rate({ project_id: card.project_id, title: card.title, word, strength, who: card.who, pack_id: card.pack_id })
        return `saved ${card.who}'s rating of ${card.title}: ${card.ratings.map(([word, strength]) => `${word} ${strength}`).join(', ')}`
      }
      if (card.kind === 'keep' && card.category) {
        if (card.keep) await tasteApi.protectCategory(card.category, card.who)
        if (!card.keep) await tasteApi.unprotectCategory(card.category)
        return card.keep ? `made ${card.category} non-negotiable in every pack` : `took ${card.category} off the non-negotiable list`
      }
      if (card.kind === 'keep') {
        if (card.project_id && card.keep) await tasteApi.keep(card.pack_id, card.project_id, card.who)
        if (card.project_id && !card.keep) await tasteApi.unkeep(card.pack_id, card.project_id)
        return card.keep ? `kept ${card.title} in ${card.pack_name}: Fade never removes it` : `stopped keeping ${card.title} in ${card.pack_name}`
      }
      if (card.kind === 'theme') {
        const result = await tasteApi.setTheme(card.pack_id, card.theme)
        return `set the theme of ${card.pack_name} as r${result.revision}`
      }
      const result = await api.saveSettings(card.server_id, { properties: card.properties, then: 'save' })
      return result.outcome
    },
    onSuccess: (outcome) => {
      setState('applied')
      toast('green', outcome)
      queryClient.invalidateQueries()
      onDone?.(outcome)
    },
    onError: (error) => toast('red', String(error)),
  })
  if (card.kind === 'drive')
    return (
      <div className="self-start rounded-xl border border-ink-600 px-3 py-1.5 text-xs text-zinc-400" data-testid="fade-card-drive">
        Floating you there: {card.steps.map((step) => step.go_to ?? step.click ?? step.type_into).filter(Boolean).join(' → ')}
      </div>
    )
  return (
    <div className="rounded-xl border border-violet-500/30 bg-violet-500/5 p-3 text-sm" data-testid={`fade-card-${card.kind}`}>
      <div className="text-zinc-200">{card.reason}</div>
      {card.kind === 'pack_change' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          {card.retarget && <div className="text-amber-300">Changes the pack to {card.retarget}; servers stay on their revision until moved through a preview</div>}
          {card.restores != null && <div className="text-amber-300">Goes back to r{card.restores}'s builds, as a new revision</div>}
          {!!card.updated &&
            (card.builds_changed && card.builds_changed.length <= BUILDS_LISTED ? (
              card.builds_changed.map((change) => (
                <div key={change} className="text-sky-300" data-testid="card-build-changed">
                  {change.replace(' -> ', ' → ')}
                </div>
              ))
            ) : (
              <div className="text-sky-300">Changes the build of {card.updated} mods</div>
            ))}
          {!!card.left_out?.length && <div className="text-amber-300">Left out (no fitting file): {card.left_out.join(', ')}</div>}
          {card.added.length > 0 && <div className="text-grass-300">+ {card.added.join(', ')}</div>}
          {card.removed.length > 0 && <div className="text-red-300">− {card.removed.join(', ')}</div>}
          {!!card.placed?.length && <div className="text-sky-300">Runs on: {card.placed.join(', ')}</div>}
        </div>
      )}
      {card.kind === 'server_action' && (
        <div className="mt-1.5 text-xs text-zinc-300">
          {card.action[0].toUpperCase() + card.action.slice(1)} {card.server_name}
          {card.countdown_seconds > 0 && `, warning players ${card.countdown_seconds}s ahead in chat`}
        </div>
      )}
      {card.kind === 'preview' && <div className="mt-1.5 text-xs text-zinc-300">Test flight: a copy of {card.server_name}'s world on r{card.revision}, on its own port. The real world is untouched.</div>}
      {card.kind === 'move' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          <div className="text-zinc-300">Back up {card.server_name}'s world, move it to r{card.revision} and start it</div>
          {card.could_not_load.length > 0 && <div className="text-red-300" data-testid="card-lost">These turn to air: {card.could_not_load.join(', ')}</div>}
        </div>
      )}
      {card.kind === 'end_preview' && <div className="mt-1.5 text-xs text-zinc-300">End the preview of {card.server_name}; the real world is untouched</div>}
      {card.kind === 'new_pack' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          <div className="text-zinc-300">
            New pack {card.name}: {card.loader} {card.game_version}, {card.mod_count} mods with what they need
          </div>
          {card.left_out.length > 0 && <div className="text-amber-300">left out (no file for this version): {card.left_out.join(', ')}</div>}
        </div>
      )}
      {card.kind === 'verify' && (
        <div className="mt-1.5 text-xs text-zinc-300">
          Pre-flight {card.pack_name} r{card.revision}: a throwaway server boots it and a player joins (about ten minutes for a big pack). Fade tells you here when it is done.
        </div>
      )}
      {card.kind === 'new_server' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          <div className="text-zinc-300">
            Host {card.name} from {card.pack_name} r{card.revision}
            {card.memory ? ` with ${card.memory}` : ''}
          </div>
          <div className={card.preflight === 'passed' ? 'text-grass-300' : 'text-amber-300'} data-testid="card-preflight">
            {card.preflight === 'passed' ? 'Passed its pre-flight' : card.preflight === 'running' ? 'Pre-flight still running' : card.preflight === 'failed' ? 'Failed its pre-flight: it may crash' : 'Not pre-flighted yet: it may crash'}
          </div>
        </div>
      )}
      {card.kind === 'bundle_change' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs">
          <div className="text-zinc-300">{card.bundle_id ? `Bundle ${card.name}` : `New bundle ${card.name}`}</div>
          {card.added.length > 0 && <div className="text-grass-300">+ {card.added.join(', ')}</div>}
          {card.removed.length > 0 && <div className="text-red-300">− {card.removed.join(', ')}</div>}
        </div>
      )}
      {card.kind === 'server_settings' && (
        <>
          <div className="mt-1.5 font-mono text-xs break-all text-zinc-300">
            {card.server_name}: {card.properties.map(([key, value]) => `${key}=${value}`).join(', ')}
          </div>
          {(card.notes ?? []).map((note) => (
            <div key={note} className="mt-1 text-xs text-amber-300">
              {note}
            </div>
          ))}
        </>
      )}
      {card.kind === 'reset_player_stats' && (
        <ul className="mt-1.5 flex flex-col gap-0.5 text-xs text-zinc-300" data-testid="reset-players">
          {card.players.map((player) => (
            <li key={player.name}>
              <span className="font-semibold">{player.name}</span>: {player.changes.join('; ')} {player.online ? '(online: fixed at once)' : '(offline: fixed in their save)'}
            </li>
          ))}
        </ul>
      )}
      {card.kind === 'config_change' && (
        <div className="mt-1.5 text-xs text-zinc-300" data-testid="config-change">
          <div>
            {card.server_name}, <span className="font-mono">{card.path}</span>:
          </div>
          <ul className="mt-1 flex flex-col gap-0.5 font-mono break-all">
            {card.changes.map(([key, from, to]) => (
              <li key={key}>
                {key}: {from} → <span className="text-grass-300">{to}</span>
              </li>
            ))}
          </ul>
          <div className="mt-1 text-zinc-500">Saved with undo in the Files tab; a restart applies it.</div>
        </div>
      )}
      {card.kind === 'command' && (
        <div className="mt-1.5 text-xs text-zinc-300">
          On {card.server_name}, run: <code className="block mt-1 rounded bg-ink-950 px-2 py-1 font-mono break-all text-zinc-100" data-testid="fade-command">{card.command}</code>
        </div>
      )}
      {card.kind === 'rating' && (
        <ul className="mt-1.5 flex flex-col gap-0.5 text-xs text-zinc-300" data-testid="card-rating">
          <li className="text-zinc-400">
            {card.title}, by {card.who}
            {card.pack_id ? ', only in this pack' : ''}:
          </li>
          {card.ratings.map(([word, strength]) => (
            <li key={word}>
              {word === LIKING ? 'how much I like it' : word}: <span className="font-semibold text-zinc-100">{strength}</span> ({strengthWords(strength)})
            </li>
          ))}
        </ul>
      )}
      {card.kind === 'keep' && (
        <div className="mt-1.5 text-xs text-zinc-300" data-testid="card-keep">
          {card.category && card.keep && `Make ${card.category} non-negotiable: Fade never removes a mod in it, in any pack`}
          {card.category && !card.keep && `Take ${card.category} off the non-negotiable list`}
          {!card.category && card.keep && `Keep ${card.title} in ${card.pack_name}: Fade never removes it`}
          {!card.category && !card.keep && `Stop keeping ${card.title} in ${card.pack_name}`}
        </div>
      )}
      {card.kind === 'theme' && (
        <div className="mt-1.5 flex flex-col gap-0.5 text-xs" data-testid="card-theme">
          {card.before && <div className="text-zinc-500 line-through">{card.before}</div>}
          <div className="text-zinc-100">{card.theme}</div>
          <div className="text-zinc-500">A new revision of {card.pack_name} with the same mods; every mod is scored against it.</div>
        </div>
      )}
      {state === 'waiting' ? (
        <div className="mt-2 flex gap-2">
          <Button size="sm" variant="primary" busy={apply.isPending} onClick={() => apply.mutate()} data-testid="fade-apply">
            <Check className="size-3.5" /> Apply
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setState('dismissed')}>
            No thanks
          </Button>
        </div>
      ) : (
        <div className="mt-2 text-xs text-zinc-500">{state === 'applied' ? 'Applied.' : 'Left as it was.'}</div>
      )}
    </div>
  )
}
