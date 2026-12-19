// her two-level picker (12-18): a row of her words under a mod, the ones she uses
// first, then the starters; tap a word and a 1-10 slider appears under it. "add a
// word" takes any word ("kitschy"). a word is hidden from the row, never deleted.
// a rating is about the mod in general unless "only in this pack" is ticked

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { Plus } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { usePlayer } from '../../player'
import { LIKING, strengthWords, tasteApi, type ModRating, type TasteWord } from '../../tasteApi'
import { Button } from '../../ui'
import PlayerPicker from './PlayerPicker'

/** how long the slider waits after the last move before it saves */
export const SAVE_AFTER_MS = 700

export default function WordPicker({
  projectId,
  title,
  packId,
  ratings,
  words,
  onChanged,
}: {
  projectId: string
  title: string
  /** the pack it is opened from, for "only in this pack" */
  packId?: string | null
  /** this mod's ratings in force, by anyone */
  ratings: ModRating[]
  words: TasteWord[]
  onChanged?: () => void
}) {
  const [player] = usePlayer()
  const queryClient = useQueryClient()
  const [open, setOpen] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [newWord, setNewWord] = useState('')
  const mine = ratings.filter((rating) => rating.who === player)
  const others = ratings.filter((rating) => rating.who !== player)
  const strengthOf = (word: string) => mine.find((rating) => rating.word === word)
  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ['pack-taste'] })
    void queryClient.invalidateQueries({ queryKey: ['taste'] })
    onChanged?.()
  }
  const addWord = useMutation({
    mutationFn: (word: string) => tasteApi.addWord(word, player),
    onSuccess: (answer) => {
      setAdding(false)
      setNewWord('')
      setOpen(answer.word)
      refresh()
    },
  })
  const hideWord = useMutation({
    mutationFn: (word: string) => tasteApi.hideWord(word, true),
    onSuccess: () => {
      setOpen(null)
      refresh()
    },
  })
  // her rated words show even when hidden from the row, so a rating never disappears from view
  const shown = words.filter((word) => !word.hidden || strengthOf(word.word))
  if (!player) return <PlayerPicker />
  return (
    <div className="flex flex-col gap-2" data-testid="word-picker">
      <div className="flex flex-wrap gap-1.5">
        {shown.map((word) => {
          const rating = strengthOf(word.word)
          return (
            <button
              key={word.word}
              type="button"
              data-testid={`word-${word.word}`}
              aria-pressed={open === word.word}
              onClick={() => setOpen(open === word.word ? null : word.word)}
              className={clsx(
                'h-11 rounded-full border px-3 text-sm',
                open === word.word
                  ? 'border-violet-400 bg-violet-500/20 text-zinc-50'
                  : rating
                    ? 'border-grass-500/40 bg-grass-500/15 text-grass-200'
                    : 'border-ink-600 bg-ink-800 text-zinc-300',
              )}
            >
              {word.word === LIKING ? 'how much I like it' : word.word}
              {rating && <span className="ml-1.5 font-semibold">{rating.strength}</span>}
            </button>
          )
        })}
        {adding ? (
          <form
            className="flex items-center gap-1.5"
            onSubmit={(event) => {
              event.preventDefault()
              if (newWord.trim()) addWord.mutate(newWord)
            }}
          >
            <input
              autoFocus
              data-testid="new-word"
              value={newWord}
              onChange={(event) => setNewWord(event.target.value)}
              maxLength={30}
              placeholder="your word"
              className="h-11 w-32 rounded-full border border-ink-600 bg-ink-900 px-3 text-sm text-zinc-100"
            />
            <Button size="sm" type="submit" busy={addWord.isPending} data-testid="add-word">
              Add
            </Button>
          </form>
        ) : (
          <button
            type="button"
            data-testid="add-a-word"
            onClick={() => setAdding(true)}
            className="flex h-11 items-center gap-1 rounded-full border border-dashed border-ink-600 px-3 text-sm text-zinc-400"
          >
            <Plus className="size-4" /> word
          </button>
        )}
      </div>
      {open && (
        <StrengthSlider
          key={open}
          word={open}
          projectId={projectId}
          title={title}
          packId={packId ?? null}
          current={strengthOf(open)}
          player={player}
          onSaved={refresh}
          onHide={open === LIKING ? undefined : () => hideWord.mutate(open)}
        />
      )}
      {others.length > 0 && (
        <div className="text-xs text-zinc-500" data-testid="others-ratings">
          {others.map((rating) => `${rating.who}: ${rating.word === LIKING ? 'likes it' : rating.word} ${rating.strength}`).join(' · ')}
        </div>
      )}
    </div>
  )
}

function StrengthSlider({
  word,
  projectId,
  title,
  packId,
  current,
  player,
  onSaved,
  onHide,
}: {
  word: string
  projectId: string
  title: string
  packId: string | null
  current: ModRating | undefined
  player: string
  onSaved: () => void
  onHide?: () => void
}) {
  const [strength, setStrength] = useState<number>(current?.strength ?? 5)
  const [onlyThisPack, setOnlyThisPack] = useState(!!current?.pack_id)
  const [touched, setTouched] = useState(false)
  const save = useMutation({
    mutationFn: async (value: number | null) => {
      const scope = onlyThisPack && packId ? packId : null
      // moving a rating between "in general" and "only in this pack" closes the old one, so it is never in both
      if (current && (current.pack_id ?? null) !== scope)
        await tasteApi.rate({
          project_id: projectId,
          title,
          word,
          strength: null,
          who: player,
          pack_id: current.pack_id,
        })
      return tasteApi.rate({
        project_id: projectId,
        title,
        word,
        strength: value,
        who: player,
        pack_id: value === null ? (current?.pack_id ?? null) : scope,
      })
    },
    onSuccess: onSaved,
  })
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  // the newest save, so the timer below never runs one from an older render
  const saveNewest = useRef(save.mutate)
  useEffect(() => {
    saveNewest.current = save.mutate
  })
  // saved a moment after the last move, so dragging does not write ten rows
  useEffect(() => {
    if (!touched) return
    if (timer.current) clearTimeout(timer.current)
    timer.current = setTimeout(() => saveNewest.current(strength), SAVE_AFTER_MS)
    return () => {
      if (timer.current) clearTimeout(timer.current)
    }
  }, [strength, onlyThisPack, touched])
  return (
    <div className="rounded-xl border border-ink-700 bg-ink-850 p-3" data-testid="strength">
      <div className="flex items-baseline justify-between gap-2 text-sm">
        <span className="text-zinc-300">{word === LIKING ? 'How much I like it' : `How ${word}`}</span>
        <span className="font-semibold text-zinc-50" data-testid="strength-value">
          {strength} · {strengthWords(strength)}
        </span>
      </div>
      <input
        type="range"
        min={1}
        max={10}
        step={1}
        value={strength}
        aria-label={`${word}, 1 to 10`}
        data-testid="strength-slider"
        onChange={(event) => {
          setTouched(true)
          setStrength(Number(event.target.value))
        }}
        className="h-11 w-full accent-violet-400"
      />
      <div className="flex justify-between text-[11px] text-zinc-500">
        <span>1 never again</span>
        <span>5 neutral</span>
        <span>10 amazing</span>
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-2">
        {packId && (
          <label className="flex h-11 items-center gap-2 text-sm text-zinc-300">
            <input
              type="checkbox"
              data-testid="only-this-pack"
              checked={onlyThisPack}
              onChange={(event) => {
                setTouched(true)
                setOnlyThisPack(event.target.checked)
              }}
            />
            only in this pack
          </label>
        )}
        <span className="flex-1" />
        {save.isSuccess && (
          <span className="text-xs text-grass-300" data-testid="strength-saved">
            saved
          </span>
        )}
        {current && (
          <Button size="sm" variant="ghost" data-testid="clear-rating" onClick={() => save.mutate(null)}>
            Clear
          </Button>
        )}
        {onHide && (
          <Button size="sm" variant="ghost" data-testid="hide-word" onClick={onHide}>
            Hide word
          </Button>
        )}
      </div>
    </div>
  )
}
