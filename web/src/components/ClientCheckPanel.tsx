// the client half of a verdict: did a real client with this pack join the booted server and stay in
import { clsx } from 'clsx'
import { Gamepad2 } from 'lucide-react'
import type { ClientCheck } from '../api'
import { Badge } from '../ui'
import { DiagnosisCard } from './server/Diagnoses'

const HEADLINE: Record<ClientCheck['status'], string> = {
  joined: 'A real client with this pack joined and stayed in',
  failed: 'A real client with this pack could not play',
  skipped: 'No client check ran',
}

/** shown under the server verdict once the server half passed; nothing for verdicts from before client checks */
export function ClientCheckPanel({ client }: { client: ClientCheck | null | undefined }) {
  if (!client) return null
  const tone = client.status === 'joined' ? 'text-grass-400' : client.status === 'failed' ? 'text-red-400' : 'text-zinc-500'
  return (
    <div data-testid="client-check" className="mt-3 rounded-lg border border-ink-600 p-3">
      <div className="flex flex-wrap items-center gap-2">
        <Gamepad2 className={clsx('size-4', tone)} />
        <span className="text-sm font-medium text-zinc-100">{HEADLINE[client.status]}</span>
        {client.join_seconds !== null && <Badge tone="green">joined in {Math.round(client.join_seconds)}s</Badge>}
        {client.loader_version && <Badge>loader {client.loader_version}</Badge>}
      </div>
      {client.status === 'joined' && (
        <div className="mt-1 text-xs text-zinc-500">It loaded every client mod and patch without drawing anything, so shaders and rendering are not covered.</div>
      )}
      {client.reason && client.diagnoses.length === 0 && <div className={clsx('mt-2 text-sm', client.status === 'failed' ? 'text-red-300' : 'text-zinc-400')}>{client.reason}</div>}
      {client.diagnoses.length > 0 && (
        <div className="mt-2 flex flex-col gap-2">
          {client.diagnoses.map((diagnosis) => (
            <DiagnosisCard key={diagnosis.id} diagnosis={diagnosis} />
          ))}
        </div>
      )}
      {client.log_excerpt.length > 0 && (
        <>
          <div className="mt-3 text-xs font-semibold text-zinc-400">What the client said</div>
          <pre className="console scrollbar-thin mt-1 max-h-56 overflow-auto rounded-lg bg-ink-950 p-3 text-red-200/90">{client.log_excerpt.join('\n')}</pre>
        </>
      )}
    </div>
  )
}
