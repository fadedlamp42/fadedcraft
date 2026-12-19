// "who's playing on this device?", asked once. the names already used (anyone who
// rated or kept something) are offered first, so two devices of one person agree

import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { usePlayer } from '../../player'
import { tasteApi } from '../../tasteApi'
import { Button } from '../../ui'

export default function PlayerPicker({ compact = true }: { compact?: boolean }) {
  const [player, setPlayer] = usePlayer()
  const [name, setName] = useState(player)
  const known = useQuery({ queryKey: ['taste'], queryFn: tasteApi.overview })
  const players = (known.data?.players ?? []).filter((known) => known !== player)
  return (
    <div className="flex flex-col gap-2" data-testid="player-picker">
      {compact && <div className="text-sm text-zinc-300">Who's playing on this device? Ratings and keep marks are saved under that name.</div>}
      <div className="flex flex-wrap items-center gap-2">
        {players.map((known) => (
          <Button key={known} data-testid={`player-${known}`} onClick={() => setPlayer(known)}>
            {known}
          </Button>
        ))}
        <form
          className="flex items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault()
            setPlayer(name)
          }}
        >
          <input
            data-testid="player-name"
            value={name}
            onChange={(event) => setName(event.target.value)}
            maxLength={40}
            placeholder="your name"
            className="h-11 w-40 rounded-lg border border-ink-600 bg-ink-900 px-3 text-sm text-zinc-100"
          />
          <Button type="submit" variant="primary" data-testid="player-save" disabled={!name.trim() || name.trim() === player}>
            {player ? 'Change' : "That's me"}
          </Button>
        </form>
      </div>
    </div>
  )
}
