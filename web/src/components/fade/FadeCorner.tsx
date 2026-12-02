// Fade floating in the corner. now and then he drifts, dances or holds a
// flower; tap him and he waves ("I can help!") and opens the chat. with the ai
// switched off in settings he is not here at all.

import { useQuery } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { fadeApi } from '../../fadeApi'
import FadeChat from './FadeChat'
import FadeGhost from './FadeGhost'
import type { Pose } from './sprite'

const WAVE: Pose[] = ['waveUp', 'waveMiddle', 'waveUp', 'waveMiddle', 'waveUp', 'happy']

export default function FadeCorner() {
  const status = useQuery({ queryKey: ['fade'], queryFn: fadeApi.status, staleTime: 60_000 })
  const [open, setOpen] = useState(false)
  const [pose, setPose] = useState<Pose>('idle')
  const [bubble, setBubble] = useState(false)
  const [offset, setOffset] = useState(0)
  const [dancing, setDancing] = useState(false)
  useEffect(() => {
    // every so often: drift a little along the corner, dance, or hold a flower for a while
    const idleLife = setInterval(() => {
      const roll = Math.random()
      if (roll < 0.4) setOffset(-Math.round(Math.random() * 48))
      if (roll >= 0.4 && roll < 0.6) {
        setDancing(true)
        setTimeout(() => setDancing(false), 1900)
      }
      if (roll >= 0.6 && roll < 0.75) {
        setPose('holdingFlower')
        setTimeout(() => setPose('idle'), 8000)
      }
    }, 14_000)
    return () => clearInterval(idleLife)
  }, [])
  if (!status.data?.enabled) return null
  const greet = () => {
    setBubble(true)
    WAVE.forEach((step, index) => setTimeout(() => setPose(step), index * 180))
    setTimeout(() => {
      setPose('idle')
      setBubble(false)
      setOpen(true)
    }, WAVE.length * 180 + 500)
  }
  return (
    <>
      {!open && (
        <button
          data-testid="fade"
          aria-label="Fade, your helper"
          onClick={greet}
          className="fixed right-3 bottom-[4.75rem] z-30 transition-transform duration-[2000ms] md:right-6 md:bottom-6"
          style={{ transform: `translateX(${offset}px)` }}
        >
          {bubble && (
            <span data-testid="fade-bubble" className="absolute -top-9 right-2 rounded-xl bg-violet-100 px-2.5 py-1 text-xs font-semibold whitespace-nowrap text-violet-950 shadow-lg">
              I can help!
            </span>
          )}
          <FadeGhost pose={pose} pixel={3} dancing={dancing} />
        </button>
      )}
      {open && <FadeChat onClose={() => setOpen(false)} />}
    </>
  )
}
