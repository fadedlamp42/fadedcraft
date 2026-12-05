// a pack's name, renamed in place: the pencil turns it into a field, Enter or
// Save keeps it, Escape or Cancel leaves it. exports carry the new name (with
// the revision, "Aged r15") from then on.

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Check, Pencil, X } from 'lucide-react'
import { useState } from 'react'
import { api } from '../api'
import { Button, useToast } from '../ui'

export default function PackName({ packId, name }: { packId: string; name: string }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState(name)
  const rename = useMutation({
    mutationFn: (next: string) => api.renamePack(packId, next),
    onSuccess: (pack) => {
      setEditing(false)
      queryClient.invalidateQueries({ queryKey: ['pack', packId] })
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      toast('green', `Renamed to ${pack.name}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  const save = () => {
    const next = draft.trim()
    if (!next || next === name) return setEditing(false)
    rename.mutate(next)
  }
  if (!editing)
    return (
      <div className="flex min-w-0 items-center gap-2">
        <h1 className="truncate text-3xl font-bold tracking-tight text-zinc-50" data-testid="pack-name">
          {name}
        </h1>
        <button
          data-testid="rename-pack"
          aria-label="Rename pack"
          className="grid size-10 shrink-0 place-items-center rounded-lg text-zinc-500 hover:bg-ink-800 hover:text-zinc-200"
          onClick={() => {
            setDraft(name)
            setEditing(true)
          }}
        >
          <Pencil className="size-4" />
        </button>
      </div>
    )
  return (
    <form
      className="flex min-w-0 items-center gap-2"
      onSubmit={(event) => {
        event.preventDefault()
        save()
      }}
    >
      <input
        autoFocus
        data-testid="pack-name-input"
        className="h-11 min-w-0 flex-1 rounded-lg border border-ink-600 bg-ink-800 px-3 text-xl font-bold text-zinc-50 outline-none focus:border-grass-500"
        value={draft}
        maxLength={80}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={(event) => event.key === 'Escape' && setEditing(false)}
      />
      <Button type="submit" variant="primary" busy={rename.isPending} aria-label="Save name" data-testid="save-pack-name">
        <Check className="size-4" />
      </Button>
      <Button type="button" variant="ghost" aria-label="Cancel" onClick={() => setEditing(false)}>
        <X className="size-4" />
      </Button>
    </form>
  )
}
