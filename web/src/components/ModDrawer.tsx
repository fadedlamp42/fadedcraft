// a mod's whole page, inside fadedcraft: description, screenshots, versions and
// whether it fits the pack you are building. opened with ?mod=<slug> so the back
// button closes it and a link to another mod opens that one in place.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { Download, ExternalLink, Heart, Import, X } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate, useSearchParams } from 'react-router-dom'
import { api, formatCount, MOD_LOADERS, type Loader } from '../api'
import { useTargetPack } from '../target'
import { Badge, Button, LoaderBadge, ModIcon, SideBadges, selectClass, useToast } from '../ui'
import FitPanel from './FitPanel'
import ModBody from './ModBody'
import Term from './Term'

export function useOpenMod() {
  const [params, setParams] = useSearchParams()
  return (slug: string) => {
    const next = new URLSearchParams(params)
    next.set('mod', slug)
    setParams(next)
  }
}

type Tab = 'about' | 'gallery' | 'versions' | 'links'

export default function ModDrawer() {
  const [params, setParams] = useSearchParams()
  const slug = params.get('mod')
  const close = () => {
    const next = new URLSearchParams(params)
    next.delete('mod')
    setParams(next)
  }
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => event.key === 'Escape' && close()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })
  if (!slug) return null
  return (
    <div className="fixed inset-0 z-30 flex justify-end bg-black/50 backdrop-blur-sm" onClick={close} data-testid="mod-drawer">
      <div className="scrollbar-thin h-full w-full max-w-3xl overflow-y-auto border-l border-ink-700 bg-ink-900 shadow-2xl" onClick={(event) => event.stopPropagation()}>
        <DrawerContent key={slug} slug={slug} onClose={close} />
      </div>
    </div>
  )
}

function DrawerContent({ slug, onClose }: { slug: string; onClose: () => void }) {
  const page = useQuery({ queryKey: ['project-page', slug], queryFn: () => api.projectPage(slug), staleTime: 3_600_000 })
  const [tab, setTab] = useState<Tab>('about')
  const [target, setTarget] = useTargetPack()
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const targetPack = packs.data?.find((pack) => pack.id === target)
  const [onlyFitting, setOnlyFitting] = useState(true)
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  const importPack = useMutation({
    mutationFn: () => api.importPack(slug),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      toast('green', `Imported ${result.report.name}: ${result.report.lockfile.mods.length} mods pinned`)
      navigate(`/packs/${result.id}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  const versions = useMemo(() => {
    const all = page.data?.versions ?? []
    if (!onlyFitting || !targetPack?.latest) return all
    return all.filter((version) => version.game_versions.includes(targetPack.latest!.game_version) && version.loaders.includes(targetPack.latest!.loader))
  }, [page.data, onlyFitting, targetPack])

  if (page.isError) return <div className="p-8 text-red-300">Could not load this mod: {String(page.error)}</div>
  if (!page.data) return <div className="p-8 text-zinc-500">Loading the mod page…</div>
  const { project, members } = page.data
  const isPack = project.project_type === 'modpack'
  const authors = members.filter((member) => member.role !== 'Contributor').map((member) => member.user.username)
  const links = [
    ['Source code', project.source_url],
    ['Issue tracker', project.issues_url],
    ['Wiki', project.wiki_url],
    ['Discord', project.discord_url],
    ['On Modrinth', `https://modrinth.com/${project.project_type}/${project.slug}`],
  ].filter((entry): entry is [string, string] => !!entry[1])

  return (
    <div className="flex flex-col">
      <div className="sticky top-0 z-10 flex items-start gap-4 border-b border-ink-700 bg-ink-900/95 p-6 backdrop-blur">
        <ModIcon url={project.icon_url} title={project.title} size={72} />
        <div className="min-w-0 flex-1">
          <h2 className="text-2xl font-bold text-zinc-50" data-testid="drawer-title">
            {project.title}
          </h2>
          {authors.length > 0 && <div className="text-sm text-zinc-400">by {authors.join(', ')}</div>}
          <p className="mt-1 text-sm text-zinc-300">{project.description}</p>
          <div className="mt-2 flex flex-wrap items-center gap-2 text-xs text-zinc-400">
            <span className="flex items-center gap-1">
              <Download className="size-3.5" /> {formatCount(project.downloads)}
            </span>
            <span className="flex items-center gap-1">
              <Heart className="size-3.5" /> {formatCount(project.followers)}
            </span>
            <span>updated {new Date(project.updated).toLocaleDateString()}</span>
            {project.license && <span>license {project.license.name || project.license.id.replace('LicenseRef-', '')}</span>}
            {!isPack && <SideBadges client={project.client_side} server={project.server_side} />}
          </div>
          <div className="mt-2 flex flex-wrap gap-1">
            {project.loaders.filter((name) => MOD_LOADERS.includes(name as Loader)).map((name) => (
              <LoaderBadge key={name} loader={name as Loader} />
            ))}
            {project.categories.filter((name) => !MOD_LOADERS.includes(name as Loader)).map((name) => (
              <Badge key={name}>{name}</Badge>
            ))}
          </div>
        </div>
        <button onClick={onClose} className="rounded-lg p-2 text-zinc-400 hover:bg-ink-800 hover:text-zinc-100" aria-label="close" data-testid="drawer-close">
          <X className="size-5" />
        </button>
      </div>

      <div className="flex flex-col gap-4 p-6">
        {isPack ? (
          <div className="flex items-center gap-3 rounded-xl border border-ink-700 bg-ink-850 p-4">
            <div className="flex-1 text-sm text-zinc-300">
              Importing turns this <Term id="modpack" /> into your own <Term id="pack" />: every mod pinned, its configs kept, ready to verify, change and host.
            </div>
            <Button variant="primary" data-testid="drawer-import" busy={importPack.isPending} onClick={() => importPack.mutate()}>
              <Import className="size-4" /> Import
            </Button>
          </div>
        ) : (
          <div className="flex flex-col gap-3 rounded-xl border border-ink-700 bg-ink-850 p-4">
            <div className="flex flex-wrap items-center gap-2 text-sm text-zinc-300">
              <span>Add to</span>
              <select className={selectClass + ' h-9'} value={target} onChange={(event) => setTarget(event.target.value)} data-testid="drawer-target">
                <option value="">pick a pack</option>
                {packs.data?.map((pack) => (
                  <option key={pack.id} value={pack.id}>
                    {pack.name} ({pack.latest?.loader} {pack.latest?.game_version})
                  </option>
                ))}
              </select>
            </div>
            {target && <FitPanel projectId={project.id} title={project.title} packId={target} />}
          </div>
        )}

        <div className="flex gap-1 border-b border-ink-700">
          {(['about', 'gallery', 'versions', 'links'] as const).map((name) => (
            <button
              key={name}
              data-testid={`drawer-tab-${name}`}
              onClick={() => setTab(name)}
              className={clsx('-mb-px border-b-2 px-4 py-2 text-sm font-medium capitalize', tab === name ? 'border-grass-400 text-zinc-50' : 'border-transparent text-zinc-400 hover:text-zinc-200')}
            >
              {name}
              {name === 'gallery' && project.gallery.length > 0 && <span className="ml-1 text-xs text-zinc-500">{project.gallery.length}</span>}
            </button>
          ))}
        </div>

        {tab === 'about' && <ModBody markdown={project.body} />}
        {tab === 'gallery' && (
          <div className="grid gap-4 sm:grid-cols-2">
            {project.gallery.length === 0 && <div className="text-sm text-zinc-500">No screenshots.</div>}
            {project.gallery.map((image) => (
              <figure key={image.url} className="overflow-hidden rounded-xl border border-ink-700 bg-ink-950">
                <img src={image.url} alt={image.title ?? ''} className="w-full" loading="lazy" />
                {(image.title || image.description) && (
                  <figcaption className="p-3 text-xs text-zinc-400">
                    <span className="font-semibold text-zinc-200">{image.title}</span> {image.description}
                  </figcaption>
                )}
              </figure>
            ))}
          </div>
        )}
        {tab === 'versions' && (
          <div className="flex flex-col gap-2">
            {targetPack?.latest && (
              <label className="flex items-center gap-2 text-sm text-zinc-400">
                <input type="checkbox" checked={onlyFitting} onChange={(event) => setOnlyFitting(event.target.checked)} />
                only builds for {targetPack.name} ({targetPack.latest.loader} {targetPack.latest.game_version})
              </label>
            )}
            {versions.length === 0 && <div className="text-sm text-zinc-500">No builds match.</div>}
            {versions.slice(0, 60).map((version) => (
              <div key={version.id} className="flex items-center gap-3 rounded-lg bg-ink-850 px-3 py-2 text-sm">
                <span className="font-mono text-zinc-200">{version.version_number}</span>
                {version.version_type !== 'release' && <Badge tone="amber">{version.version_type}</Badge>}
                <span className="truncate text-xs text-zinc-500">
                  {version.loaders.join(', ')} · {version.game_versions.slice(-4).join(', ')}
                </span>
                <span className="ml-auto text-xs text-zinc-500">{new Date(version.date_published).toLocaleDateString()}</span>
              </div>
            ))}
          </div>
        )}
        {tab === 'links' && (
          <div className="flex flex-col gap-2">
            <p className="text-xs text-zinc-500">These open the author's own sites in a new tab.</p>
            {links.map(([label, url]) => (
              <a key={label} href={url} target="_blank" rel="noreferrer" className="flex items-center gap-2 text-sm text-grass-300 hover:underline">
                <ExternalLink className="size-3.5" /> {label}
              </a>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}
