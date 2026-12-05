// the client half of a verdict: did a real client with this pack join the booted server and stay in
import { clsx } from 'clsx'
import { Gamepad2 } from 'lucide-react'
import type { ClientCheck } from '../api'
import { Badge } from '../ui'
import { DiagnosisCard } from './server/Diagnoses'
import { CopyButton } from './CopyButton'

const HEADLINE: Record<ClientCheck['status'], string> = {
  joined: 'A real client with this pack joined and stayed in',
  failed: 'A real client with this pack could not play',
  skipped: 'No client check ran',
}

/** "aged:textures/a.png", "aged:textures/b.png" -> { aged: [...] }, so a whole missing folder reads as one line */
function byNamespace(names: string[]): [string, string[]][] {
  const groups = new Map<string, string[]>()
  for (const name of names) {
    const namespace = name.split(':')[0]
    groups.set(namespace, [...(groups.get(namespace) ?? []), name])
  }
  return [...groups.entries()].sort((a, b) => b[1].length - a[1].length)
}

function MissingAssets({ title, explanation, names, testId }: { title: string; explanation: string; names: string[]; testId: string }) {
  if (names.length === 0) return null
  return (
    <div data-testid={testId} className="mt-3 rounded-lg border border-amber-500/30 p-3">
      <div className="text-sm font-medium text-amber-200">
        {title} ({names.length})
      </div>
      <div className="mt-1 text-xs text-zinc-400">{explanation}</div>
      <ul className="mt-2 flex flex-col gap-1">
        {byNamespace(names).map(([namespace, inGroup]) => (
          <li key={namespace} className="text-xs text-zinc-300">
            <span className="font-semibold">{namespace}</span> ({inGroup.length}): <span className="break-all text-zinc-500">{inGroup.slice(0, 4).join(', ')}{inGroup.length > 4 ? ', ...' : ''}</span>
          </li>
        ))}
      </ul>
    </div>
  )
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
      <MissingAssets
        testId="missing-textures"
        title="Missing textures"
        explanation="Players see a purple-and-black checkerboard wherever these are used. A whole namespace missing usually means the pack left a folder of its own resources behind."
        names={client.missing_textures ?? []}
      />
      <MissingAssets
        testId="missing-models"
        title="Missing models"
        explanation="These items or block variants show as a checkerboard cube or not at all; often a compatibility add-on for a mod the pack does not have."
        names={client.missing_models ?? []}
      />
      {client.log_excerpt.length > 0 && (
        <>
          <div className="mt-3 flex flex-wrap items-center gap-2 text-xs font-semibold text-zinc-400">
            <span className="flex-1">What the client said</span>
            <CopyButton text={client.log_excerpt.join('\n')} label="the client log" testId="copy-client-log" />
          </div>
          <pre className="console scrollbar-thin mt-1 max-h-56 overflow-auto rounded-lg bg-ink-950 p-3 text-red-200/90">{client.log_excerpt.join('\n')}</pre>
        </>
      )}
    </div>
  )
}
