// how a running server should take a change: wait for its next start, or restart
// after a countdown that is announced in chat first

import { useState } from 'react'
import type { Countdown } from '../api'
import { inputClass } from '../ui'
import Term from './Term'

export const DELAYS = [0, 10, 30, 60, 120, 300]

export function useCountdown(initial: Countdown = { delay_seconds: 30, announce: true }) {
  return useState<Countdown>(initial)
}

export default function CountdownPicker({ value, onChange, verb = 'Restart' }: { value: Countdown; onChange: (value: Countdown) => void; verb?: string }) {
  return (
    <div className="flex flex-wrap items-center gap-2 text-sm text-zinc-300" data-testid="countdown">
      <span>{verb}</span>
      <select
        data-testid="countdown-delay"
        className="h-8 rounded-md border border-ink-600 bg-ink-800 px-2 text-xs"
        value={value.delay_seconds}
        onChange={(event) => onChange({ ...value, delay_seconds: Number(event.target.value) })}
      >
        {DELAYS.map((seconds) => (
          <option key={seconds} value={seconds}>
            {seconds === 0 ? 'right away' : seconds < 60 ? `in ${seconds} seconds` : `in ${seconds / 60} minute${seconds === 60 ? '' : 's'}`}
          </option>
        ))}
      </select>
      <label className="flex items-center gap-1.5">
        <input type="checkbox" data-testid="countdown-announce" checked={value.announce} onChange={(event) => onChange({ ...value, announce: event.target.checked })} />
        <Term id="restart_countdown">announce it in chat</Term>
      </label>
      {value.announce && (
        <input
          className={inputClass + ' h-8 min-w-56 flex-1 text-xs'}
          placeholder="Reason players see (optional), e.g. adding new mods"
          value={value.message ?? ''}
          onChange={(event) => onChange({ ...value, message: event.target.value })}
        />
      )}
    </div>
  )
}
