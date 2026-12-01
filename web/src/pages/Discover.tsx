// browse modrinth; when a target pack is chosen, every card gets an "add" button
// and the filters lock to that pack's game version and loader

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Check, Download, Heart, Import, Plus, Search } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { api, formatCount, MOD_LOADERS, loaderLabel, type Loader, type SearchHit } from '../api'
import { Badge, Button, Card, LoaderBadge, ModIcon, SideBadges, inputClass, selectClass, useToast } from '../ui'

const SORTS = [
  ['relevance', 'Relevance'],
  ['downloads', 'Downloads'],
  ['follows', 'Follows'],
  ['updated', 'Recently updated'],
  ['newest', 'Newest'],
]

// the pack discover adds to; kept in localStorage so it survives navigation and reloads
export function useTargetPack() {
  const [target, setTargetState] = useState<string>(() => localStorage.getItem('fadedcraft.target') ?? '')
  const setTarget = (value: string) => {
    localStorage.setItem('fadedcraft.target', value)
    setTargetState(value)
  }
  return [target, setTarget] as const
}

function useDebounced<T>(value: T, delay = 300) {
  const [debounced, setDebounced] = useState(value)
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(value), delay)
    return () => clearTimeout(timer)
  }, [value, delay])
  return debounced
}

export default function Discover() {
  const queryClient = useQueryClient()
  const toast = useToast()
  const [query, setQuery] = useState('')
  const [gameVersion, setGameVersion] = useState('1.21.1')
  const [loader, setLoader] = useState<Loader>('fabric')
  const [category, setCategory] = useState('')
  const [sort, setSort] = useState('relevance')
  const [page, setPage] = useState(0)
  const [kind, setKind] = useState<'mod' | 'modpack'>('mod')
  const navigate = useNavigate()
  const [target, setTarget] = useTargetPack()
  const debouncedQuery = useDebounced(query)

  const versions = useQuery({ queryKey: ['game-versions'], queryFn: api.gameVersions, staleTime: Infinity })
  const categories = useQuery({ queryKey: ['categories'], queryFn: api.categories, staleTime: Infinity })
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const targetPack = packs.data?.find((pack) => pack.id === target)
  const targetRevision = useQuery({
    queryKey: ['revision', target, targetPack?.latest_revision],
    queryFn: () => api.revision(target, targetPack!.latest_revision),
    enabled: !!targetPack,
  })
  const inPack = useMemo(() => new Set(targetRevision.data?.lockfile.mods.map((mod) => mod.project_id)), [targetRevision.data])

  useEffect(() => {
    if (targetPack?.latest) {
      setGameVersion(targetPack.latest.game_version)
      setLoader(targetPack.latest.loader)
    }
  }, [targetPack?.latest])
  useEffect(() => setPage(0), [debouncedQuery, gameVersion, loader, category, sort, kind])

  const results = useQuery({
    queryKey: ['search', kind, debouncedQuery, gameVersion, loader, category, sort, page],
    queryFn: () =>
      api.search({
        query: debouncedQuery,
        game_version: gameVersion,
        loader,
        category: kind === 'mod' ? category : '',
        sort,
        project_type: kind,
        offset: page * 24,
        limit: 24,
      }),
    placeholderData: (previous) => previous,
  })

  const importPack = useMutation({
    mutationFn: (hit: SearchHit) => api.importPack(hit.slug),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      const { report } = result
      toast(
        'green',
        `Imported ${report.name} ${report.source_version}: ${report.lockfile.mods.length} mods pinned` +
          (report.unmatched_files.length ? `, ${report.unmatched_files.length} files not on Modrinth` : '') +
          (report.override_files ? `, ${report.override_files} config files kept` : ''),
      )
      navigate(`/packs/${result.id}`)
    },
    onError: (error) => toast('red', String(error)),
  })

  const add = useMutation({
    mutationFn: (hit: SearchHit) => api.commit(target, { add: [hit.project_id] }),
    onSuccess: (result, hit) => {
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      queryClient.invalidateQueries({ queryKey: ['pack', target] })
      queryClient.invalidateQueries({ queryKey: ['revision', target] })
      if (result.committed) {
        const extra = result.proposal.diff.added.filter((mod) => mod.required_by).map((mod) => mod.title)
        toast('green', `Added ${hit.title} as r${result.revision}` + (extra.length ? ` (+ ${extra.join(', ')})` : ''))
      } else {
        const why = result.proposal.resolution.unavailable.map((entry) => `${entry.title}: ${entry.reason}`).join('; ')
        toast('red', result.reason ?? `Could not add ${hit.title}: ${why || 'conflict'}`)
      }
    },
    onError: (error) => toast('red', String(error)),
  })

  return (
    <div className="flex flex-col gap-6">
      <header className="flex items-end justify-between gap-4">
        <div>
          <h1 className="text-3xl font-bold tracking-tight text-zinc-50">Discover {kind === 'mod' ? 'mods' : 'modpacks'}</h1>
          <p className="mt-1 text-sm text-zinc-400">
            {results.data ? `${formatCount(results.data.total_hits)} ${kind}s` : 'Searching'} for {loaderLabel(loader)} {gameVersion}, from Modrinth
          </p>
          <div className="mt-3 flex w-fit rounded-lg border border-ink-600 bg-ink-800 p-0.5">
            {(['mod', 'modpack'] as const).map((value) => (
              <button
                key={value}
                data-testid={`kind-${value}`}
                onClick={() => setKind(value)}
                className={'h-8 rounded-md px-4 text-xs font-semibold ' + (kind === value ? 'bg-grass-500 text-ink-950' : 'text-zinc-400 hover:text-zinc-100')}
              >
                {value === 'mod' ? 'Mods' : 'Modpacks'}
              </button>
            ))}
          </div>
        </div>
        <Card className="flex items-center gap-3 px-3 py-2">
          <span className="text-xs text-zinc-400">Adding to</span>
          <select data-testid="target-pack" className={selectClass + ' h-9 min-w-44'} value={target} onChange={(event) => setTarget(event.target.value)}>
            <option value="">no pack (browse only)</option>
            {packs.data?.map((pack) => (
              <option key={pack.id} value={pack.id}>
                {pack.name} (r{pack.latest_revision})
              </option>
            ))}
          </select>
          {targetPack?.latest && <LoaderBadge loader={targetPack.latest.loader} version={targetPack.latest.game_version} />}
        </Card>
      </header>

      <Card className="flex flex-wrap items-center gap-3 p-3">
        <div className="relative min-w-64 flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-zinc-500" />
          <input data-testid="search" className={inputClass + ' w-full pl-9'} placeholder={kind === 'mod' ? 'Search mods: sodium, create, waystones…' : 'Search modpacks: cobblemon, prominence…'} value={query} onChange={(event) => setQuery(event.target.value)} />
        </div>
        <select className={selectClass} value={gameVersion} disabled={!!targetPack && kind === 'mod'} onChange={(event) => setGameVersion(event.target.value)}>
          {versions.data?.slice(0, 60).map((version) => (
            <option key={version.version}>{version.version}</option>
          ))}
        </select>
        <div className="flex rounded-lg border border-ink-600 bg-ink-800 p-0.5">
          {MOD_LOADERS.map((name) => (
            <button
              key={name}
              disabled={!!targetPack && kind === 'mod'}
              onClick={() => setLoader(name)}
              className={'h-8 rounded-md px-3 text-xs font-semibold ' + (loader === name ? 'bg-grass-500 text-ink-950' : 'text-zinc-400 hover:text-zinc-100 disabled:hover:text-zinc-400')}
            >
              {loaderLabel(name)}
            </button>
          ))}
        </div>
        <select className={selectClass} value={category} disabled={kind === 'modpack'} onChange={(event) => setCategory(event.target.value)}>
          <option value="">All categories</option>
          {categories.data?.map((entry) => (
            <option key={entry.name} value={entry.name}>
              {entry.name}
            </option>
          ))}
        </select>
        <select className={selectClass} value={sort} onChange={(event) => setSort(event.target.value)}>
          {SORTS.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </Card>

      <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
        {results.data?.hits.map((hit) => (
          <Card key={hit.project_id} className="group flex gap-4 p-4 transition-colors hover:border-ink-600">
            <ModIcon url={hit.icon_url} title={hit.title} size={56} />
            <div className="min-w-0 flex-1">
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0">
                  <a href={`https://modrinth.com/${kind}/${hit.slug}`} target="_blank" rel="noreferrer" className="font-semibold text-zinc-50 hover:text-grass-300">
                    {hit.title}
                  </a>
                  <span className="ml-2 text-xs text-zinc-500">by {hit.author}</span>
                </div>
                {kind === 'modpack' && (
                  <Button size="sm" variant="primary" data-testid={`import-${hit.slug}`} busy={importPack.isPending && importPack.variables?.slug === hit.slug} onClick={() => importPack.mutate(hit)}>
                    <Import className="size-3.5" /> Import
                  </Button>
                )}
                {kind === 'mod' &&
                  target &&
                  (inPack.has(hit.project_id) ? (
                    <Badge tone="green">
                      <Check className="size-3" /> in pack
                    </Badge>
                  ) : (
                    <Button size="sm" variant="primary" data-testid={`add-${hit.slug}`} busy={add.isPending && add.variables?.project_id === hit.project_id} onClick={() => add.mutate(hit)}>
                      <Plus className="size-3.5" /> Add
                    </Button>
                  ))}
              </div>
              <p className="mt-1 line-clamp-2 text-sm text-zinc-400">{hit.description}</p>
              <div className="mt-3 flex flex-wrap items-center gap-2 text-xs text-zinc-500">
                <span className="flex items-center gap-1">
                  <Download className="size-3.5" /> {formatCount(hit.downloads)}
                </span>
                <span className="flex items-center gap-1">
                  <Heart className="size-3.5" /> {formatCount(hit.follows)}
                </span>
                <SideBadges client={hit.client_side} server={hit.server_side} />
                {hit.categories
                  .filter((name) => !MOD_LOADERS.includes(name as Loader))
                  .slice(0, 3)
                  .map((name) => (
                    <Badge key={name}>{name}</Badge>
                  ))}
              </div>
            </div>
          </Card>
        ))}
      </div>

      {results.data && results.data.total_hits > 24 && (
        <div className="flex items-center justify-center gap-3">
          <Button disabled={page === 0} onClick={() => setPage(page - 1)}>
            Previous
          </Button>
          <span className="text-sm text-zinc-400">
            page {page + 1} of {Math.ceil(results.data.total_hits / 24)}
          </span>
          <Button disabled={(page + 1) * 24 >= results.data.total_hits} onClick={() => setPage(page + 1)}>
            Next
          </Button>
        </div>
      )}
      {!target && packs.data?.length === 0 && (
        <p className="text-center text-sm text-zinc-500">
          <Link to="/packs" className="text-grass-300 hover:underline">
            Create a pack
          </Link>{' '}
          to start adding mods.
        </p>
      )}
    </div>
  )
}
