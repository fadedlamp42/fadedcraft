// make the world's spawn the spot an online player stands on. on a server this
// never turns achievements off (that only happens with cheats in single player)

import { useMutation } from '@tanstack/react-query'
import { MapPin } from 'lucide-react'
import { useState } from 'react'
import { Button, selectClass, useToast } from '../../ui'
import { upgradeApi } from '../../upgradeApi'

export default function SpawnControl({ serverId, players }: { serverId: string; players: string[] }) {
  const toast = useToast()
  const [player, setPlayer] = useState(players[0] ?? '')
  const chosen = players.includes(player) ? player : players[0]
  const setSpawn = useMutation({
    mutationFn: () => upgradeApi.setSpawn(serverId, chosen),
    onSuccess: () => toast('green', `Spawn moved to where ${chosen} is standing`),
    onError: (error) => toast('red', String(error)),
  })
  if (!players.length) return null
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2" data-testid="spawn-control">
      {players.length > 1 && (
        <select className={selectClass + ' h-8 text-xs'} value={chosen} onChange={(event) => setPlayer(event.target.value)}>
          {players.map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
      )}
      <Button size="sm" busy={setSpawn.isPending} onClick={() => setSpawn.mutate()} data-testid="set-spawn">
        <MapPin className="size-3.5" /> Spawn where {players.length > 1 ? 'they stand' : `${chosen} stands`}
      </Button>
    </div>
  )
}
