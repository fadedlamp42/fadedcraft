// the pack page's share of her taste: the theme at the top, a keep lock and a fit
// score on each mod, and a warning when two mods change the same rule for players

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { AlertTriangle, Lock, LockOpen, Pencil } from 'lucide-react'
import { useState } from 'react'
import { usePlayer } from '../../player'
import { tasteApi, type Fit, type Overlap, type PackTasteMod } from '../../tasteApi'
import { Badge, Button, Card, useToast } from '../../ui'

/** what the pack is for, in her words. part of the revision: saving makes a new one with the same mods */
export function ThemePanel({ packId, theme, editable, onChanged }: { packId: string; theme: string | null; editable: boolean; onChanged: () => void }) {
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState(theme ?? '')
  const toast = useToast()
  const save = useMutation({
    mutationFn: () => tasteApi.setTheme(packId, draft),
    onSuccess: (result) => {
      setEditing(false)
      onChanged()
      toast('green', result.changed ? `Theme saved as r${result.revision}` : 'The theme was already that')
    },
    onError: (error) => toast('red', String(error)),
  })
  if (editing)
    return (
      <Card className="flex flex-col gap-2 p-3" data-testid="theme-editor">
        <label className="text-xs font-semibold text-zinc-400" htmlFor="pack-theme">
          What is this pack for? Fade scores every mod against it.
        </label>
        <textarea
          id="pack-theme"
          data-testid="theme-input"
          value={draft}
          maxLength={400}
          rows={3}
          onChange={(event) => setDraft(event.target.value)}
          placeholder="action-adventure, but cozy: he fights bosses, I make wine and furniture"
          className="rounded-lg border border-ink-600 bg-ink-900 p-2 text-sm text-zinc-100"
        />
        <div className="flex flex-wrap items-center gap-2">
          <span className="flex-1 text-xs text-zinc-500">Saving makes a new revision with the same mods; its pre-flight carries over.</span>
          <Button variant="ghost" onClick={() => setEditing(false)}>
            Cancel
          </Button>
          <Button variant="primary" data-testid="theme-save" busy={save.isPending} onClick={() => save.mutate()}>
            Save theme
          </Button>
        </div>
      </Card>
    )
  return (
    <div className="flex items-start gap-2" data-testid="theme">
      <p className={clsx('max-w-2xl flex-1 text-sm', theme ? 'text-zinc-200' : 'text-zinc-500')}>
        {theme ? <>Theme: {theme}</> : 'No theme yet: say what this pack is for, and every mod gets a fit score against it.'}
      </p>
      {editable && (
        <Button
          variant="ghost"
          data-testid="theme-edit"
          aria-label="Edit the theme"
          onClick={() => {
            setDraft(theme ?? '')
            setEditing(true)
          }}
        >
          <Pencil className="size-4" /> {theme ? '' : 'Add a theme'}
        </Button>
      )}
    </div>
  )
}

/** the keep lock on a mod: kept mods are never removed by Fade */
export function KeepToggle({ packId, mod, onChanged }: { packId: string; mod: PackTasteMod; onChanged: () => void }) {
  const [player] = usePlayer()
  const toast = useToast()
  const queryClient = useQueryClient()
  const kept = !!mod.kept
  const toggle = useMutation({
    mutationFn: () => (kept ? tasteApi.unkeep(packId, mod.project_id) : tasteApi.keep(packId, mod.project_id, player)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['pack-taste', packId] })
      onChanged()
    },
    onError: (error) => toast('red', String(error)),
  })
  return (
    <Button
      size="sm"
      variant="ghost"
      data-testid={`keep-${mod.slug}`}
      aria-pressed={kept}
      aria-label={kept ? `Stop keeping ${mod.title}` : `Keep ${mod.title}: never remove it`}
      title={kept ? `Kept by ${mod.kept?.who}: Fade never removes it` : 'Keep: Fade never removes it'}
      busy={toggle.isPending}
      onClick={() => (player ? toggle.mutate() : toast('neutral', "Say who's playing on this device first (Settings)"))}
      className={kept ? 'text-violet-300' : 'text-zinc-500'}
    >
      {kept ? <Lock className="size-3.5" /> : <LockOpen className="size-3.5" />}
    </Button>
  )
}

/** how well a mod fits the theme, with the reason on hover and for screen readers */
export function FitBadge({ fit }: { fit: Fit | null }) {
  if (!fit) return null
  const tone = fit.score >= 7 ? 'green' : fit.score >= 4 ? 'neutral' : 'amber'
  return (
    <span title={fit.reason} aria-label={`fits the theme ${fit.score} of 10: ${fit.reason}`} data-testid="fit">
      <Badge tone={tone}>fit {fit.score}</Badge>
    </span>
  )
}

/** mods that change the same rule for players: both boot, both join, and they can still fight */
export function OverlapsCard({ overlaps, unread }: { overlaps: Overlap[]; unread: number }) {
  if (overlaps.length === 0) return null
  return (
    <Card className="flex flex-col gap-2 border-amber-500/30 p-4" data-testid="overlaps">
      <div className="flex items-center gap-2 font-semibold text-amber-200">
        <AlertTriangle className="size-4" /> Mods that change the same thing
      </div>
      <p className="text-xs text-zinc-400">Each pair boots and joins, but they change one rule for every player. Check they agree, or keep one.</p>
      {overlaps.map((overlap) => (
        <div key={overlap.mechanic} className="text-sm" data-testid={`overlap-${overlap.mechanic}`}>
          <div className="font-medium capitalize text-zinc-100">{overlap.mechanic}</div>
          <ul className="ml-4 list-disc text-zinc-300">
            {overlap.mods.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
        </div>
      ))}
      {unread > 0 && <div className="text-xs text-zinc-500">{unread} mods are not read yet; this list grows as they are.</div>}
    </Card>
  )
}
