// small presentational pieces shared by every page

import { clsx } from 'clsx'
import { CheckCircle2, CircleDashed, Gamepad2, Loader2, XCircle } from 'lucide-react'
import { createContext, useCallback, useContext, useState, type ButtonHTMLAttributes, type HTMLAttributes, type ReactNode } from 'react'
import type { ClientCheck, Loader, Phase, Side, Verification } from './api'
import { loaderLabel } from './api'

export function Button({
  variant = 'secondary',
  size = 'md',
  busy,
  className,
  children,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: 'primary' | 'secondary' | 'ghost' | 'danger'; size?: 'sm' | 'md'; busy?: boolean }) {
  return (
    <button
      {...props}
      disabled={props.disabled || busy}
      className={clsx(
        'inline-flex items-center justify-center gap-2 rounded-lg font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50',
        size === 'sm' ? 'h-8 px-3 text-xs' : 'h-10 px-4 text-sm',
        variant === 'primary' && 'bg-grass-500 text-ink-950 shadow-[0_0_0_1px_rgb(74_222_128/0.4),0_8px_24px_-8px_rgb(34_197_94/0.6)] hover:bg-grass-400',
        variant === 'secondary' && 'border border-ink-600 bg-ink-800 text-zinc-100 hover:border-ink-600 hover:bg-ink-700',
        variant === 'ghost' && 'text-zinc-300 hover:bg-ink-800 hover:text-zinc-100',
        variant === 'danger' && 'border border-red-900/60 bg-red-950/40 text-red-300 hover:bg-red-900/40',
        className,
      )}
    >
      {busy && <Loader2 className="size-4 animate-spin" />}
      {children}
    </button>
  )
}

export function Card({ className, children, ...rest }: HTMLAttributes<HTMLDivElement> & { 'data-testid'?: string }) {
  return (
    <div {...rest} className={clsx('rounded-2xl border border-ink-700 bg-ink-900/80 backdrop-blur', className)}>
      {children}
    </div>
  )
}

export function Badge({
  tone = 'neutral',
  children,
  className,
  testId,
}: {
  tone?: 'neutral' | 'green' | 'amber' | 'red' | 'sky' | 'violet'
  children: ReactNode
  className?: string
  testId?: string
}) {
  return (
    <span
      data-testid={testId}
      className={clsx(
        'inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-semibold tracking-wide',
        tone === 'neutral' && 'bg-ink-700 text-zinc-300',
        tone === 'green' && 'bg-grass-500/15 text-grass-300 ring-1 ring-grass-500/30',
        tone === 'amber' && 'bg-amber-500/15 text-amber-300 ring-1 ring-amber-500/30',
        tone === 'red' && 'bg-red-500/15 text-red-300 ring-1 ring-red-500/30',
        tone === 'sky' && 'bg-sky-500/15 text-sky-300 ring-1 ring-sky-500/30',
        tone === 'violet' && 'bg-violet-500/15 text-violet-300 ring-1 ring-violet-500/30',
        className,
      )}
    >
      {children}
    </span>
  )
}

const LOADER_TONE: Record<Loader, 'neutral' | 'green' | 'amber' | 'sky' | 'violet' | 'red'> = {
  vanilla: 'neutral',
  fabric: 'amber',
  quilt: 'violet',
  forge: 'sky',
  neoforge: 'red',
  paper: 'green',
}

export const LoaderBadge = ({ loader, version }: { loader: Loader; version?: string }) => (
  <Badge tone={LOADER_TONE[loader]}>
    {loaderLabel(loader)}
    {version && <span className="opacity-80">{version}</span>}
  </Badge>
)

export function SideBadges({ client, server }: { client: Side | string; server: Side | string }) {
  const label = (side: string) => (side === 'required' ? '' : side === 'optional' ? ' (opt)' : side === 'unsupported' ? ' ✕' : '')
  return (
    <span className="flex gap-1">
      <Badge tone={client === 'unsupported' ? 'neutral' : 'sky'} className={client === 'unsupported' ? 'line-through opacity-60' : ''}>
        client{label(client)}
      </Badge>
      <Badge tone={server === 'unsupported' ? 'neutral' : 'green'} className={server === 'unsupported' ? 'line-through opacity-60' : ''}>
        server{label(server)}
      </Badge>
    </span>
  )
}

const PHASE: Record<Phase, { tone: 'neutral' | 'green' | 'amber' | 'red' | 'sky' | 'violet'; label: string }> = {
  preparing: { tone: 'sky', label: 'preparing' },
  installing: { tone: 'amber', label: 'installing' },
  starting: { tone: 'amber', label: 'starting' },
  ready: { tone: 'green', label: 'online' },
  crashed: { tone: 'red', label: 'crashed' },
  stopped: { tone: 'neutral', label: 'stopped' },
  sleeping: { tone: 'violet', label: 'sleeping' },
}

export function PhaseBadge({ phase, testId }: { phase: Phase; testId?: string }) {
  const { tone, label } = PHASE[phase]
  const busy = phase === 'preparing' || phase === 'installing' || phase === 'starting'
  return (
    <Badge tone={tone} testId={testId}>
      {busy ? <Loader2 className="size-3 animate-spin" /> : <span className={clsx('size-1.5 rounded-full', phase === 'ready' ? 'bg-grass-400 shadow-[0_0_8px] shadow-grass-400' : 'bg-current')} />}
      {label}
    </Badge>
  )
}

export function VerificationBadge({ verification }: { verification: Verification | null }) {
  if (!verification)
    return (
      <Badge>
        <CircleDashed className="size-3" /> unverified
      </Badge>
    )
  if (verification.status === 'running')
    return (
      <Badge tone="amber">
        <Loader2 className="size-3 animate-spin" /> {verification.boot_seconds !== null ? 'server boots; client joining' : 'verifying'}
      </Badge>
    )
  if (verification.status === 'verified')
    return (
      <Badge tone="green">
        <CheckCircle2 className="size-3" /> boots in {verification.boot_seconds?.toFixed(1)}s
      </Badge>
    )
  return (
    <Badge tone="red">
      <XCircle className="size-3" /> broken
    </Badge>
  )
}

/** the second verdict: whether a real client with the pack got into the booted server */
export function ClientBadge({ client }: { client: ClientCheck | null | undefined }) {
  if (!client) return null
  if (client.status === 'joined' && client.missing_textures.length > 0)
    return (
      <Badge tone="amber" testId="client-badge">
        <Gamepad2 className="size-3" /> client joins, {client.missing_textures.length} missing textures
      </Badge>
    )
  if (client.status === 'joined')
    return (
      <Badge tone="green" testId="client-badge">
        <Gamepad2 className="size-3" /> client joins
      </Badge>
    )
  if (client.status === 'failed')
    return (
      <Badge tone="red" testId="client-badge">
        <Gamepad2 className="size-3" /> client fails
      </Badge>
    )
  return (
    <Badge testId="client-badge">
      <Gamepad2 className="size-3" /> client not checked
    </Badge>
  )
}

export function ModIcon({ url, title, size = 40 }: { url: string | null; title: string; size?: number }) {
  return url ? (
    <img src={url} alt="" width={size} height={size} className="shrink-0 rounded-lg bg-ink-800 object-cover" style={{ width: size, height: size }} />
  ) : (
    <div className="grid shrink-0 place-items-center rounded-lg bg-ink-700 font-pixel text-grass-300" style={{ width: size, height: size }}>
      {title.slice(0, 1)}
    </div>
  )
}

export function Empty({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-3 rounded-2xl border border-dashed border-ink-600 px-6 py-16 text-center">
      <div className="text-grass-400">{icon}</div>
      <div className="text-lg font-semibold text-zinc-100">{title}</div>
      <div className="max-w-md text-sm text-zinc-400">{children}</div>
    </div>
  )
}

export const selectClass =
  'h-10 rounded-lg border border-ink-600 bg-ink-800 px-3 text-sm text-zinc-100 outline-none focus:border-grass-500 focus:ring-2 focus:ring-grass-500/20'
export const inputClass = selectClass + ' placeholder:text-zinc-500'

// ---- toasts ----

type Toast = { id: number; tone: 'green' | 'red' | 'neutral'; text: string }
const ToastContext = createContext<(tone: Toast['tone'], text: string) => void>(() => {})
export const useToast = () => useContext(ToastContext)

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([])
  const push = useCallback((tone: Toast['tone'], text: string) => {
    const id = Date.now() + Math.random()
    setToasts((all) => [...all, { id, tone, text }])
    setTimeout(() => setToasts((all) => all.filter((toast) => toast.id !== id)), 5000)
  }, [])
  return (
    <ToastContext.Provider value={push}>
      {children}
      <div className="pointer-events-none fixed right-4 bottom-4 z-50 flex flex-col gap-2">
        {toasts.map((toast) => (
          <div
            key={toast.id}
            data-testid="toast"
            className={clsx(
              'pointer-events-auto max-w-sm rounded-xl border px-4 py-3 text-sm shadow-2xl',
              toast.tone === 'green' && 'border-grass-500/40 bg-ink-850 text-grass-300',
              toast.tone === 'red' && 'border-red-500/40 bg-ink-850 text-red-300',
              toast.tone === 'neutral' && 'border-ink-600 bg-ink-850 text-zinc-200',
            )}
          >
            {toast.text}
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  )
}
