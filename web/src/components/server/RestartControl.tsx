// start, stop and restart, with an optional countdown players see in chat, and the
// banner that shows a countdown in progress (and cancels it)

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Play, RotateCw, Square, Timer, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import { api, isDown, type DescribedServer } from '../../api'
import { Button, Card, useToast } from '../../ui'
import CountdownPicker, { useCountdown } from '../CountdownPicker'

function useSecondsUntil(at: string | undefined) {
  const [now, setNow] = useState(Date.now())
  useEffect(() => {
    if (!at) return
    const timer = setInterval(() => setNow(Date.now()), 500)
    return () => clearInterval(timer)
  }, [at])
  return at ? Math.max(0, Math.ceil((new Date(at).getTime() - now) / 1000)) : 0
}

export function ScheduledBanner({ described }: { described: DescribedServer }) {
  const queryClient = useQueryClient()
  const scheduled = described.status.scheduled
  const seconds = useSecondsUntil(scheduled?.at)
  const cancel = useMutation({
    mutationFn: () => api.cancelScheduled(described.server.id),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['server', described.server.id] }),
  })
  if (!scheduled) return null
  return (
    <Card className="flex items-center gap-3 border-amber-500/30 px-4 py-3 text-sm text-amber-200" data-testid="scheduled">
      <Timer className="size-4" />
      <span className="flex-1">
        {scheduled.action === 'stop' ? 'Stopping' : 'Restarting'} in {seconds}s{scheduled.announce ? ', announced in chat' : ''}
      </span>
      <Button size="sm" variant="ghost" busy={cancel.isPending} onClick={() => cancel.mutate()} data-testid="cancel-scheduled">
        <X className="size-3.5" /> Cancel
      </Button>
    </Card>
  )
}

export default function RestartControl({ described }: { described: DescribedServer }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const id = described.server.id
  const [countdown, setCountdown] = useCountdown()
  const [open, setOpen] = useState<'restart' | 'stop' | null>(null)
  const running = !isDown(described.status.phase)
  const refresh = () => {
    setOpen(null)
    queryClient.invalidateQueries({ queryKey: ['server', id] })
    queryClient.invalidateQueries({ queryKey: ['servers'] })
  }
  const onError = (error: Error) => toast('red', String(error))
  const start = useMutation({ mutationFn: () => api.startServer(id), onSuccess: refresh, onError })
  const restart = useMutation({ mutationFn: () => api.restartServer(id, countdown), onSuccess: refresh, onError })
  const stop = useMutation({ mutationFn: () => api.stopServerIn(id, countdown), onSuccess: refresh, onError })
  if (!running)
    return (
      <Button data-testid="start" variant="primary" busy={start.isPending} onClick={() => start.mutate()}>
        <Play className="size-4" /> {described.status.phase === 'sleeping' ? 'Wake now' : 'Start'}
      </Button>
    )
  return (
    <div className="flex flex-col items-end gap-2">
      <div className="flex gap-2">
        <Button data-testid="restart" onClick={() => setOpen(open === 'restart' ? null : 'restart')}>
          <RotateCw className="size-4" /> Restart
        </Button>
        <Button data-testid="stop" onClick={() => setOpen(open === 'stop' ? null : 'stop')}>
          <Square className="size-4" /> Stop
        </Button>
      </div>
      {open && (
        <Card className="flex w-[34rem] max-w-full flex-col gap-3 p-4">
          <CountdownPicker value={countdown} onChange={setCountdown} verb={open === 'stop' ? 'Stop' : 'Restart'} />
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="ghost" onClick={() => setOpen(null)}>
              Never mind
            </Button>
            <Button
              size="sm"
              variant="primary"
              data-testid="confirm-countdown"
              busy={restart.isPending || stop.isPending}
              onClick={() => (open === 'stop' ? stop.mutate() : restart.mutate())}
            >
              {open === 'stop' ? 'Stop' : 'Restart'} {countdown.delay_seconds ? `in ${countdown.delay_seconds}s` : 'now'}
            </Button>
          </div>
        </Card>
      )}
    </div>
  )
}
