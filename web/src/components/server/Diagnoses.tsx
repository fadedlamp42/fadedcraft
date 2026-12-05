// what went wrong, in plain words, with the fixes on offer. automatic fixes are
// what autofix already does (or did); the rest are one click because they change
// something the person chose.

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { AlertTriangle, Eye, EyeOff, Sparkles, Wrench } from 'lucide-react'
import { useState } from 'react'
import { api, type Diagnosis, type Fix } from '../../api'
import { Badge, Button, Card, useToast } from '../../ui'
import { CopyButton } from '../CopyButton'

export function DiagnosisCard({ diagnosis, onFix, busyFix, onSeen }: { diagnosis: Diagnosis; onFix?: (fix: Fix) => void; busyFix?: Fix | null; onSeen?: (seen: boolean) => void }) {
  const [showEvidence, setShowEvidence] = useState(false)
  const fatal = diagnosis.severity === 'fatal'
  return (
    <Card data-testid={`diagnosis-${diagnosis.id}`} className={clsx('flex flex-col gap-2 p-4', fatal ? 'border-red-500/30' : 'border-amber-500/30')}>
      <div className="flex items-start gap-2">
        <AlertTriangle className={clsx('mt-0.5 size-4 shrink-0', fatal ? 'text-red-400' : 'text-amber-300')} />
        <div className="flex-1">
          <div className="font-semibold text-zinc-100">{diagnosis.title}</div>
          <p className="mt-1 text-sm leading-relaxed text-zinc-400">{diagnosis.explanation}</p>
        </div>
      </div>
      {diagnosis.fixes.length > 0 && onFix && (
        <div className="flex flex-wrap items-center gap-2 pl-6">
          {diagnosis.fixes.map((fix) => (
            <Button
              key={JSON.stringify(fix.action)}
              size="sm"
              variant={fix.automatic ? 'primary' : 'secondary'}
              data-testid={`fix-${fix.action.kind}`}
              busy={busyFix === fix}
              onClick={() => onFix(fix)}
              title={fix.automatic ? 'autofix does this on its own when it is on' : 'this one is your call'}
            >
              {fix.automatic ? <Sparkles className="size-3.5" /> : <Wrench className="size-3.5" />} {fix.label}
            </Button>
          ))}
        </div>
      )}
      {diagnosis.fixes.length === 0 && <div className="pl-6 text-xs text-zinc-500">No fix fadedcraft can apply; the explanation above is the way forward.</div>}
      {onSeen && diagnosis.key && (
        <div className="pl-6">
          <Button size="sm" variant="ghost" data-testid={`seen-${diagnosis.id}`} onClick={() => onSeen(!diagnosis.seen)}>
            {diagnosis.seen ? <Eye className="size-3.5" /> : <EyeOff className="size-3.5" />} {diagnosis.seen ? 'Show it again' : 'Mark as seen'}
          </Button>
        </div>
      )}
      {diagnosis.evidence.length > 0 && (
        <div className="pl-6">
          <div className="flex flex-wrap items-center gap-3">
            <button className="text-xs text-zinc-500 hover:text-zinc-300" onClick={() => setShowEvidence(!showEvidence)}>
              {showEvidence ? 'hide' : 'show'} the log lines that say so
            </button>
            <CopyButton text={diagnosis.evidence.join('\n')} label="the log lines" testId={`copy-evidence-${diagnosis.id}`} />
          </div>
          {showEvidence && <pre className="console scrollbar-thin mt-1 max-h-40 overflow-auto rounded-lg bg-ink-950 p-2 text-red-200/80">{diagnosis.evidence.join('\n')}</pre>}
        </div>
      )}
    </Card>
  )
}

/// what autofix did: "repaired" once the thing works, "tried" while it is still broken
export function Repairs({ repairs, outcome = 'repaired' }: { repairs: string[]; outcome?: 'repaired' | 'tried' }) {
  if (repairs.length === 0) return null
  return (
    <Card className={clsx('p-4', outcome === 'repaired' ? 'border-grass-500/30' : 'border-ink-600')} data-testid="repairs">
      <div className={clsx('mb-1 flex items-center gap-2 font-semibold', outcome === 'repaired' ? 'text-grass-300' : 'text-zinc-300')}>
        <Sparkles className="size-4" /> {outcome === 'repaired' ? 'Autofix repaired this' : 'What autofix tried'}
      </div>
      <ol className="list-decimal pl-5 text-sm text-zinc-300">
        {repairs.map((repair, index) => (
          <li key={index}>{repair}</li>
        ))}
      </ol>
    </Card>
  )
}

export default function ServerDiagnoses({ serverId, packId, diagnoses, autofix }: { serverId: string; packId: string | null; diagnoses: Diagnosis[]; autofix: boolean }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const [showSeen, setShowSeen] = useState(false)
  const apply = useMutation({
    mutationFn: (fix: Fix) => api.fixServer(serverId, fix.action, { delay_seconds: 30, announce: true }),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['server', serverId] })
      toast('green', `Fixed: ${result.description}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  const markSeen = useMutation({
    mutationFn: ({ key, seen }: { key: string; seen: boolean }) => api.markWarningSeen(packId ?? '', key, seen),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['server', serverId] }),
    onError: (error) => toast('red', String(error)),
  })
  if (diagnoses.length === 0) return null
  const unseen = diagnoses.filter((diagnosis) => !diagnosis.seen)
  const seen = diagnoses.filter((diagnosis) => diagnosis.seen)
  const card = (diagnosis: Diagnosis) => (
    <DiagnosisCard
      key={diagnosis.key ?? diagnosis.id}
      diagnosis={diagnosis}
      onFix={(fix) => apply.mutate(fix)}
      busyFix={apply.isPending ? apply.variables : null}
      onSeen={packId && diagnosis.key ? (isSeen) => markSeen.mutate({ key: diagnosis.key!, seen: isSeen }) : undefined}
    />
  )
  return (
    <div className="flex flex-col gap-3" data-testid="diagnoses">
      {unseen.length > 0 && (
        <div className="flex items-center gap-2 text-sm text-zinc-400">
          What fadedcraft sees
          {autofix ? <Badge tone="green">autofix on</Badge> : <Badge>autofix off</Badge>}
        </div>
      )}
      {unseen.map(card)}
      {seen.length > 0 && (
        <button className="self-start text-xs text-zinc-500 hover:text-zinc-300" data-testid="seen-warnings" onClick={() => setShowSeen(!showSeen)}>
          {seen.length} {seen.length === 1 ? 'warning' : 'warnings'} you marked as seen ({showSeen ? 'hide' : 'show'})
        </button>
      )}
      {showSeen && seen.map(card)}
    </div>
  )
}
