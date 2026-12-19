// one pack: its mods at a revision, its history, retargeting, verification and hosting

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { ArrowUpCircle, Download, GitFork, PlayCircle, Server as ServerIcon, ShieldCheck, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { api, PACK_FIXES, type Fix, type Revision } from '../api'
import { DiagnosisCard, Repairs } from '../components/server/Diagnoses'
import Term from '../components/Term'
import TestedOptions from '../components/TestedOptions'
import PackBundles from '../components/PackBundles'
import PackSummaryView from '../components/PackSummary'
import History from '../components/History'
import { useOpenMod } from '../components/ModDrawer'
import ProposalView from '../components/ProposalView'
import Retarget from '../components/Retarget'
import PlacementPicker from '../components/PlacementPicker'
import ServerOnlySuggestions from '../components/ServerOnlySuggestions'
import VersionPicker from '../components/VersionPicker'
import { Badge, Button, Card, ClientBadge, LoaderBadge, ModIcon, SideBadges, VerificationBadge, useToast } from '../ui'
import { ClientCheckPanel } from '../components/ClientCheckPanel'
import PackDependencies from '../components/PackDependencies'
import PackName from '../components/PackName'
import { CopyButton } from '../components/CopyButton'
import { FitBadge, KeepToggle, OverlapsCard, ThemePanel } from '../components/taste/PackTastePanels'
import RateMods from '../components/taste/RateMods'
import { tasteApi } from '../tasteApi'
import { useTitle } from '../title'

function VerificationPanel({ revision, onFix, fixing }: { revision: Revision; onFix: (fix: Fix) => void; fixing: Fix | null }) {
  const verification = revision.verification
  if (!verification || verification.status === 'running') return null
  const verified = verification.status === 'verified'
  const clientOnly = revision.lockfile.mods.filter((mod) => mod.server_side === 'unsupported')
  return (
    <Card data-testid="verification" className={clsx('p-4', verified ? 'border-grass-500/30' : 'border-red-500/30')}>
      <div className="flex flex-wrap items-center gap-3">
        <ShieldCheck className={clsx('size-5', verified ? 'text-grass-400' : 'text-red-400')} />
        <div className="font-semibold text-zinc-100">
          {verified ? `r${revision.number} boots: a real server loaded it and answered a ping` : `r${revision.number} does not boot`}
        </div>
        {verification.boot_seconds !== null && <Badge tone="green">Done in {verification.boot_seconds.toFixed(2)}s</Badge>}
        {verification.ping && (
          <Badge tone="sky">
            ping {verification.ping.latency_ms} ms · {verification.ping.version_name}
          </Badge>
        )}
        <span className="ml-auto text-xs text-zinc-500">checked {new Date(verification.checked_at).toLocaleString()}</span>
      </div>
      {verification.reason && verification.diagnoses.length === 0 && <div className="mt-2 text-sm text-red-300">{verification.reason}</div>}
      {verification.repairs.length > 0 && (
        <div className="mt-3">
          <Repairs repairs={verification.repairs} outcome={verified ? 'repaired' : 'tried'} />
        </div>
      )}
      {!verified && verification.tested_options.length > 0 && (
        <div className="mt-3">
          <TestedOptions options={verification.tested_options} onApprove={(option) => onFix({ label: option.label, action: option.action, automatic: false })} approving={null} />
        </div>
      )}
      {!verified && verification.diagnoses.length > 0 && (
        <div className="mt-3 flex flex-col gap-2">
          {verification.diagnoses.map((diagnosis) => (
            <DiagnosisCard key={diagnosis.id} diagnosis={diagnosis} onFix={onFix} busyFix={fixing} />
          ))}
        </div>
      )}
      {verified && <ClientCheckPanel client={verification.client} />}
      {verified && (
        <div className="mt-3 grid gap-3 md:grid-cols-2">
          <div>
            <div className="mb-1 text-xs font-semibold text-zinc-400">Loaded on the server ({verification.loaded_mods.length})</div>
            <div className="scrollbar-thin flex max-h-40 flex-wrap gap-1 overflow-auto">
              {verification.loaded_mods.map((entry) => (
                <Badge key={entry} tone="green">
                  {entry}
                </Badge>
              ))}
              {verification.loaded_mods.length === 0 && <span className="text-xs text-zinc-500">this loader does not list its mods at startup</span>}
            </div>
          </div>
          <div>
            <div className="mb-1 text-xs font-semibold text-zinc-400">Client-only, skipped by the server ({clientOnly.length})</div>
            <div className="flex flex-wrap gap-1">
              {clientOnly.map((mod) => (
                <Badge key={mod.project_id}>{mod.title}</Badge>
              ))}
            </div>
          </div>
        </div>
      )}
      {verification.log_excerpt.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-2 text-xs font-semibold text-zinc-400">
          <span className="flex-1">{verified ? 'Errors it logged anyway (the server still came up)' : 'What the server said'}</span>
          <CopyButton text={verification.log_excerpt.join('\n')} label="the log" testId="copy-verification-log" />
        </div>
      )}
      {verification.log_excerpt.length > 0 && (
        <pre className={clsx('console scrollbar-thin mt-1 max-h-56 overflow-auto rounded-lg bg-ink-950 p-3', verified ? 'text-zinc-400' : 'text-red-200/90')}>
          {verification.log_excerpt.join('\n')}
        </pre>
      )}
    </Card>
  )
}

export default function PackDetail() {
  const { id = '' } = useParams()
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const openMod = useOpenMod()
  const [tab, setTab] = useState<'mods' | 'rate' | 'dependencies' | 'summary' | 'bundles' | 'history' | 'retarget'>('mods')
  const [sortByFit, setSortByFit] = useState(false)
  const [viewing, setViewing] = useState<number | null>(null)
  const pack = useQuery({ queryKey: ['pack', id], queryFn: () => api.pack(id), refetchInterval: 4000 })
  const latest = pack.data?.pack.latest_revision ?? 0
  const number = viewing ?? latest
  // the revision on screen is part of the name: "Aged r16 - fadedcraft"
  useTitle(pack.data && number > 0 ? `${pack.data.pack.name} r${number}` : null)
  const revision = useQuery({
    queryKey: ['revision', id, number, pack.data?.revisions.find((entry) => entry.number === number)?.verification?.status],
    queryFn: () => api.revision(id, number),
    enabled: number > 0,
  })
  // keep marks, fit scores, overlaps and ratings belong to the newest revision
  const taste = useQuery({ queryKey: ['pack-taste', id], queryFn: () => tasteApi.packTaste(id), refetchInterval: 30_000 })
  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['pack', id] })
    queryClient.invalidateQueries({ queryKey: ['packs'] })
    queryClient.invalidateQueries({ queryKey: ['revision', id] })
    queryClient.invalidateQueries({ queryKey: ['pack-taste', id] })
  }
  const remove = useMutation({
    mutationFn: (projectId: string) => api.commit(id, { remove: [projectId] }),
    onSuccess: (result) => {
      refresh()
      // a removal that cannot happen says why ("LevelZ stays: JobsAddon needs it"), never just "Nothing removed"
      const why = result.reason && result.reason !== 'nothing changed' ? `${result.reason}. The Dependencies tab can remove them together.` : 'Nothing removed'
      toast(result.committed ? 'green' : 'red', result.committed ? `${result.proposal.message} → r${result.revision}` : why)
    },
  })
  const [autofix, setAutofix] = useState(true)
  const verify = useMutation({
    mutationFn: () => api.verifyWith(id, number, autofix),
    onSuccess: () => {
      refresh()
      toast('neutral', `Booting r${number} on a throwaway server${autofix ? ', repairing what it can' : ''}…`)
    },
  })
  // pack fixes become the next revision; server fixes (memory, java) are what a re-verify with autofix applies
  const fixRevision = useMutation({
    mutationFn: async (fix: Fix) => {
      if (!PACK_FIXES.includes(fix.action.kind)) {
        await api.verifyWith(id, number, true)
        return { message: 'verifying again with autofix on, which applies it' }
      }
      return api.fixRevision(id, number, fix.action)
    },
    onSuccess: (result) => {
      refresh()
      setViewing(null)
      toast('green', result.message)
    },
    onError: (error) => toast('red', String(error)),
  })
  const host = useMutation({
    mutationFn: () => api.createServer({ name: `${pack.data?.pack.name} r${number}`, pack_id: id, revision: number }),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['servers'] })
      navigate(`/servers/${result.server.id}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  const update = useMutation({ mutationFn: () => api.preview(id, { update_all: true }) })
  const commitUpdate = useMutation({
    mutationFn: () => api.commit(id, { update_all: true }),
    onSuccess: (result) => {
      update.reset()
      refresh()
      toast(result.committed ? 'green' : 'neutral', result.committed ? `Updated → r${result.revision}` : (result.reason ?? 'Not committed'))
    },
  })
  const fork = useMutation({
    mutationFn: () => api.fork(id, `${pack.data?.pack.name} (fork)`, number),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      navigate(`/packs/${result.id}`)
    },
  })
  const deletePack = useMutation({
    mutationFn: () => api.deletePack(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      navigate('/packs')
    },
  })

  if (!pack.data || !revision.data) return <div className="text-zinc-500">Loading…</div>
  const lockfile = revision.data.lockfile
  const isLatest = number === latest
  const titleOf = (projectId: string | null) => lockfile.mods.find((mod) => mod.project_id === projectId)?.title ?? projectId
  const tasteOf = (projectId: string) => (isLatest ? taste.data?.mods?.find((entry) => entry.project_id === projectId) : undefined)
  // lowest fit first, so what does not belong is on top; mods without a score keep their place at the end
  const byFit = (mods: typeof lockfile.mods) => (sortByFit ? [...mods].sort((a, b) => (tasteOf(a.project_id)?.fit?.score ?? 11) - (tasteOf(b.project_id)?.fit?.score ?? 11)) : mods)
  const chosen = byFit(lockfile.mods.filter((mod) => !mod.required_by))
  const dependencies = byFit(lockfile.mods.filter((mod) => mod.required_by))
  const hasFits = !!taste.data?.mods?.some((entry) => entry.fit)
  const verifying = revision.data.verification?.status === 'running'

  return (
    <div className="flex flex-col gap-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-3">
            <PackName packId={id} name={pack.data.pack.name} />
            <select
              data-testid="revision-select"
              className="h-8 rounded-lg border border-ink-600 bg-ink-800 px-2 font-pixel text-xs text-zinc-200"
              value={number}
              onChange={(event) => setViewing(Number(event.target.value))}
            >
              {pack.data.revisions.map((entry) => (
                <option key={entry.number} value={entry.number}>
                  r{entry.number}
                  {entry.number === latest ? ' (latest)' : ''}
                </option>
              ))}
            </select>
          </div>
          <div className="mt-2 flex flex-wrap items-center gap-2 text-sm text-zinc-400">
            <LoaderBadge loader={lockfile.loader} version={lockfile.game_version} />
            {lockfile.loader_version && <Badge>loader {lockfile.loader_version}</Badge>}
            <span>
              {chosen.length} chosen · {dependencies.length} dependencies
            </span>
            <VerificationBadge verification={revision.data.verification} />
            {revision.data.verification?.status !== 'running' && <ClientBadge client={revision.data.verification?.client} />}
          </div>
          {pack.data.pack.description && <p className="mt-2 max-w-2xl text-sm text-zinc-400">{pack.data.pack.description}</p>}
          <div className="mt-2">
            <ThemePanel key={`${number}-${revision.data.theme ?? ''}`} packId={id} theme={revision.data.theme ?? null} editable={isLatest} onChanged={refresh} />
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <div className="flex items-center gap-2 rounded-lg border border-ink-600 bg-ink-800 pr-3">
            <Button data-testid="verify" variant="primary" busy={verify.isPending || verifying} onClick={() => verify.mutate()}>
              <PlayCircle className="size-4" /> {verifying ? 'Verifying' : 'Verify boot'}
            </Button>
            <label className="flex items-center gap-1.5 text-xs text-zinc-300" title="repair what fadedcraft recognizes and verify the repaired revision">
              <input type="checkbox" data-testid="verify-autofix" checked={autofix} onChange={(event) => setAutofix(event.target.checked)} />
              <Term id="autofix" />
            </label>
          </div>
          <Button data-testid="host" busy={host.isPending} onClick={() => host.mutate()}>
            <ServerIcon className="size-4" /> Host server
          </Button>
          <a href={api.mrpackUrl(id, number)}>
            <Button data-testid="export">
              <Download className="size-4" /> .mrpack
            </Button>
          </a>
          {isLatest && (
            <Button busy={update.isPending} onClick={() => update.mutate()}>
              <ArrowUpCircle className="size-4" /> Check updates
            </Button>
          )}
          <Button variant="ghost" busy={fork.isPending} onClick={() => fork.mutate()}>
            <GitFork className="size-4" />
          </Button>
          <Button variant="ghost" onClick={() => confirm(`Delete ${pack.data?.pack.name} and all its revisions?`) && deletePack.mutate()}>
            <Trash2 className="size-4" />
          </Button>
        </div>
      </header>

      {!isLatest && (
        <Card className="border-amber-500/30 px-4 py-3 text-sm text-amber-200">
          Viewing r{number}, an older revision. It is still exportable, verifiable and hostable exactly as it was. Restore it from History to make it the latest again.
        </Card>
      )}
      <VerificationPanel revision={revision.data} onFix={(fix) => fixRevision.mutate(fix)} fixing={fixRevision.isPending ? fixRevision.variables : null} />
      {update.data && (
        <ProposalView
          title="Available updates"
          proposal={update.data}
          onCancel={() => update.reset()}
          onCommit={() => commitUpdate.mutate()}
          committing={commitUpdate.isPending}
        />
      )}

      <div className="scrollbar-thin flex gap-1 overflow-x-auto border-b border-ink-700">
        {(['mods', 'rate', 'dependencies', 'summary', 'bundles', 'history', 'retarget'] as const).map((name) => (
          <button
            key={name}
            data-testid={`tab-${name}`}
            onClick={() => setTab(name)}
            className={clsx(
              '-mb-px shrink-0 border-b-2 px-4 py-2 text-sm font-medium capitalize',
              tab === name ? 'border-grass-400 text-zinc-50' : 'border-transparent text-zinc-400 hover:text-zinc-200',
            )}
          >
            {name === 'retarget' ? 'Change version' : name === 'rate' ? 'Rate mods' : name}
          </button>
        ))}
      </div>

      {tab === 'mods' && isLatest && <OverlapsCard overlaps={taste.data?.overlaps ?? []} unread={taste.data?.unread ?? 0} />}
      {tab === 'mods' && isLatest && <ServerOnlySuggestions packId={id} revision={number} onChanged={refresh} />}
      {tab === 'mods' && isLatest && hasFits && (
        <label className="flex items-center gap-2 self-start text-sm text-zinc-400">
          <input type="checkbox" data-testid="sort-by-fit" checked={sortByFit} onChange={(event) => setSortByFit(event.target.checked)} /> lowest fit with the theme first
        </label>
      )}
      {tab === 'rate' && <RateMods packId={id} onChanged={refresh} />}
      {tab === 'mods' && (
        <Card className="divide-y divide-ink-700">
          {lockfile.mods.length === 0 && (
            <div className="p-8 text-center text-sm text-zinc-400">
              No mods yet. <Link className="text-grass-300 hover:underline" to="/discover">Add some from Discover.</Link>
            </div>
          )}
          {[...chosen, ...dependencies].map((mod) => {
            const liked = tasteOf(mod.project_id)
            return (
              <div key={mod.project_id} className="flex items-center gap-4 px-4 py-3" data-testid={`mod-${mod.slug}`}>
                <ModIcon url={mod.icon_url} title={mod.title} />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <button data-testid={`open-${mod.slug}`} onClick={() => openMod(mod.slug)} className="text-left font-medium text-zinc-100 hover:text-grass-300">
                      {mod.title}
                    </button>
                    {mod.required_by && <Badge tone="violet">needed by {titleOf(mod.required_by)}</Badge>}
                    {mod.file_name.endsWith('.disabled') && <Badge testId={`off-${mod.slug}`}>switched off</Badge>}
                    <FitBadge fit={liked?.fit ?? null} />
                    {liked?.protected && !liked.kept && (
                      <span title={liked.protected}>
                        <Badge tone="violet">protected</Badge>
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 truncate font-mono text-xs text-zinc-500">
                    {mod.version_number} · {mod.file_name} · {(mod.size / 1e6).toFixed(1)} MB
                  </div>
                </div>
                {isLatest ? <PlacementPicker packId={id} mod={mod} onChanged={refresh} /> : <SideBadges client={mod.client_side} server={mod.server_side} />}
                {isLatest && <VersionPicker packId={id} lockfile={lockfile} mod={mod} onChanged={refresh} />}
                {isLatest && liked && <KeepToggle packId={id} mod={liked} onChanged={refresh} />}
                {isLatest && !mod.required_by && !liked?.kept && (
                  <Button
                    size="sm"
                    variant="ghost"
                    data-testid={`remove-${mod.slug}`}
                    busy={remove.isPending && remove.variables === mod.project_id}
                    // a mod in a non-negotiable category can still go by her own hand, once she says so
                    onClick={() => (!liked?.protected || confirm(`${liked.protected}. Remove it anyway?`)) && remove.mutate(mod.project_id)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                )}
              </div>
            )
          })}
        </Card>
      )}
      {tab === 'dependencies' && <PackDependencies packId={id} revision={number} editable={isLatest} onChanged={refresh} />}
      {tab === 'summary' && <PackSummaryView packId={id} revision={number} openMod={openMod} />}
      {tab === 'bundles' && <PackBundles packId={id} lockfile={lockfile} editable={isLatest} onChanged={refresh} />}
      {tab === 'history' && <History packId={id} revisions={pack.data.revisions} latest={latest} onView={setViewing} onChanged={refresh} />}
      {tab === 'retarget' &&
        (isLatest ? (
          <Retarget packId={id} lockfile={lockfile} onChanged={refresh} />
        ) : (
          <Card className="p-4 text-sm text-zinc-400">Switch to the latest revision to change the version; older revisions are history.</Card>
        ))}
    </div>
  )
}
