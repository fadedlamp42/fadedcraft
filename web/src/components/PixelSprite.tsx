// pixel art drawn from text: each frame is a list of equal-length rows, each
// character a palette key ('.' is transparent). rendered as crisp svg squares,
// so a sprite stays sharp at any size and its art is reviewable as plain text
// in a diff. self-contained on purpose: it can be copied into any vite app
// (progress-reports included) without bringing the rest of fadedcraft along.

import type { CSSProperties } from 'react'

export type Frame = readonly string[]
export type Palette = Readonly<Record<string, string>>

/** the rows of a frame as runs of one color, so a 24x24 sprite is dozens of rects, not hundreds */
export function runsOf(frame: Frame, palette: Palette) {
  const runs: { x: number; y: number; width: number; color: string }[] = []
  frame.forEach((row, y) => {
    let x = 0
    while (x < row.length) {
      const key = row[x]
      let width = 1
      while (x + width < row.length && row[x + width] === key) width++
      const color = palette[key]
      if (key !== '.' && color) runs.push({ x, y, width, color })
      x += width
    }
  })
  return runs
}

export default function PixelSprite({ frame, palette, pixel = 4, className, style, title }: {
  frame: Frame
  palette: Palette
  /** css pixels per art pixel */
  pixel?: number
  className?: string
  style?: CSSProperties
  title?: string
}) {
  const width = Math.max(...frame.map((row) => row.length))
  const height = frame.length
  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      width={width * pixel}
      height={height * pixel}
      shapeRendering="crispEdges"
      className={className}
      style={style}
      role={title ? 'img' : undefined}
      aria-label={title}
      aria-hidden={title ? undefined : true}
    >
      {runsOf(frame, palette).map((run) => (
        <rect key={`${run.x},${run.y}`} x={run.x} y={run.y} width={run.width} height={1} fill={run.color} />
      ))}
    </svg>
  )
}
