// the pack that discover and the mod drawer add to. kept in localStorage so it
// survives navigation and reloads, and broadcast so every component using it agrees.

import { useEffect, useState } from 'react'

const KEY = 'fadedcraft.target'
const EVENT = 'fadedcraft-target'

export function useTargetPack() {
  const [target, setTargetState] = useState<string>(() => localStorage.getItem(KEY) ?? '')
  useEffect(() => {
    const sync = () => setTargetState(localStorage.getItem(KEY) ?? '')
    window.addEventListener(EVENT, sync)
    return () => window.removeEventListener(EVENT, sync)
  }, [])
  const setTarget = (value: string) => {
    localStorage.setItem(KEY, value)
    window.dispatchEvent(new Event(EVENT))
  }
  return [target, setTarget] as const
}
