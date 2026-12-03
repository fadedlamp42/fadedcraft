// Fade himself: the sprite in a pose, bobbing, blinking now and then, and giving
// off ghostly wisps; rarely a wisp is a little 4 or a 2 instead

import { clsx } from 'clsx'
import { useEffect, useState } from 'react'
import PixelSprite from '../PixelSprite'
import { digitFour, digitTwo, palette, poses, wisp, type Pose } from './sprite'

type Particle = { id: number; kind: 'wisp' | 'four' | 'two'; left: number; drift: number }

/** one particle in seven is a 4 or a 2 */
export function nextParticleKind(roll: number): Particle['kind'] {
  if (roll < 1 / 14) return 'four'
  if (roll < 2 / 14) return 'two'
  return 'wisp'
}

/** how his whole body moves: a gentle bob at rest, or one of his little moves */
export type Motion = 'bob' | 'dance' | 'spin' | 'twist' | 'jiggle'

const MOTION_CLASS: Record<Motion, string> = { bob: 'fade-bob', dance: 'fade-dance', spin: 'fade-spin', twist: 'fade-twist', jiggle: 'fade-jiggle' }

export default function FadeGhost({ pose = 'idle', pixel = 3, particles = true, dancing = false, motion, className }: {
  pose?: Pose
  pixel?: number
  particles?: boolean
  /** kept for callers that only know about dancing; `motion` wins when given */
  dancing?: boolean
  motion?: Motion
  className?: string
}) {
  const [blinking, setBlinking] = useState(false)
  const [floating, setFloating] = useState<Particle[]>([])
  useEffect(() => {
    const blink = setInterval(() => {
      setBlinking(true)
      setTimeout(() => setBlinking(false), 140)
    }, 4200)
    return () => clearInterval(blink)
  }, [])
  useEffect(() => {
    if (!particles) return
    let counter = 0
    const spawn = setInterval(() => {
      counter += 1
      const particle: Particle = { id: counter, kind: nextParticleKind(Math.random()), left: 20 + Math.random() * 60, drift: Math.random() * 16 - 8 }
      setFloating((all) => [...all.slice(-5), particle])
      setTimeout(() => setFloating((all) => all.filter((entry) => entry.id !== particle.id)), 3000)
    }, 1600)
    return () => clearInterval(spawn)
  }, [particles])
  const shown = pose === 'idle' && blinking ? 'blink' : pose
  return (
    <div className={clsx('relative inline-block', className)} data-testid="fade-ghost" data-pose={shown}>
      {floating.map((particle) => (
        <span
          key={particle.id}
          data-particle={particle.kind}
          className="fade-particle pointer-events-none absolute top-1"
          style={{ left: `${particle.left}%`, ['--drift' as string]: `${particle.drift}px` }}
        >
          <PixelSprite frame={particle.kind === 'four' ? digitFour : particle.kind === 'two' ? digitTwo : wisp} palette={palette} pixel={Math.max(1, pixel - 1)} style={{ opacity: 0.8 }} />
        </span>
      ))}
      <div className={MOTION_CLASS[motion ?? (dancing ? 'dance' : 'bob')]} data-motion={motion ?? (dancing ? 'dance' : 'bob')}>
        <PixelSprite frame={poses[shown]} palette={palette} pixel={pixel} title="Fade" />
      </div>
    </div>
  )
}
