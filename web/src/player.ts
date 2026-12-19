// who is playing on this device: a name chosen once in Settings, carried by every
// rating, keep mark and chat message. there are no accounts yet (PRI-1512), so a
// device saying who it is, is the whole of it. broadcast like the target pack so
// every component agrees

import { useEffect, useState } from 'react'

const KEY = 'fadedcraft.player'
const EVENT = 'fadedcraft-player'

export function currentPlayer(): string {
  return localStorage.getItem(KEY) ?? ''
}

export function usePlayer() {
  const [player, setPlayerState] = useState<string>(currentPlayer)
  useEffect(() => {
    const sync = () => setPlayerState(currentPlayer())
    window.addEventListener(EVENT, sync)
    return () => window.removeEventListener(EVENT, sync)
  }, [])
  const setPlayer = (name: string) => {
    const trimmed = name.trim().slice(0, 40)
    if (trimmed) localStorage.setItem(KEY, trimmed)
    if (!trimmed) localStorage.removeItem(KEY)
    window.dispatchEvent(new Event(EVENT))
  }
  return [player, setPlayer] as const
}
