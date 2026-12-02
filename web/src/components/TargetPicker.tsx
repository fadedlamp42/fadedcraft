// choose a loader, then a minecraft version, offering only combinations that exist.
// the version list is the loader's own list of supported releases, so a pack or
// server that cannot install is impossible to pick in the first place.

import { useQuery } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { useEffect } from 'react'
import { api, loaderLabel, type Loader } from '../api'
import { GLOSSARY } from '../glossary'
import { selectClass } from '../ui'
import Term from './Term'

export function useTargets() {
  return useQuery({ queryKey: ['targets'], queryFn: api.targets, staleTime: 3_600_000 })
}

/// the releases a loader runs; every release when its list is unknown (the install step will say)
export function versionsFor(targets: ReturnType<typeof useTargets>['data'], loader: Loader): string[] {
  if (!targets) return []
  return targets.loaders[loader] ?? targets.releases
}

export default function TargetPicker({
  loaders,
  loader,
  gameVersion,
  onChange,
  testIds = {},
}: {
  loaders: Loader[]
  loader: Loader
  gameVersion: string
  onChange: (loader: Loader, gameVersion: string) => void
  testIds?: { version?: string; loader?: string }
}) {
  const targets = useTargets()
  const offered = versionsFor(targets.data, loader)
  // a loader change that strands the version moves it to the loader's newest release
  useEffect(() => {
    if (offered.length && !offered.includes(gameVersion)) onChange(loader, offered[0])
  }, [loader, offered, gameVersion, onChange])
  const unknown = targets.data?.unknown_because[loader]
  return (
    <div className="flex flex-col gap-3">
      <div>
        <div className="mb-1.5 text-xs text-zinc-400">
          <Term id="loader">Mod loader</Term>
        </div>
        <div className="flex flex-wrap gap-1.5" data-testid={testIds.loader}>
          {loaders.map((name) => {
            const count = targets.data?.loaders[name]?.length
            return (
              <button
                key={name}
                type="button"
                data-testid={testIds.loader ? `${testIds.loader}-${name}` : undefined}
                title={GLOSSARY[name]?.short}
                onClick={() => onChange(name, gameVersion)}
                className={clsx(
                  'flex flex-col items-start rounded-lg border px-3 py-2 text-left',
                  loader === name ? 'border-grass-500/60 bg-grass-500/10 text-grass-300' : 'border-ink-600 bg-ink-800 text-zinc-300 hover:border-ink-600 hover:text-zinc-100',
                )}
              >
                <span className="text-sm font-semibold">{loaderLabel(name)}</span>
                <span className="text-[11px] text-zinc-500">{count ? `${count} versions` : 'checking'}</span>
              </button>
            )
          })}
        </div>
        <p className="mt-1.5 text-xs text-zinc-500">{GLOSSARY[loader]?.short}</p>
      </div>
      <label className="flex flex-col gap-1.5">
        <span className="text-xs text-zinc-400">
          <Term id="minecraft_version" /> (only versions {loaderLabel(loader)} supports)
        </span>
        <select data-testid={testIds.version} className={selectClass} value={gameVersion} onChange={(event) => onChange(loader, event.target.value)}>
          {offered.map((version) => (
            <option key={version} value={version}>
              {version}
            </option>
          ))}
        </select>
        {unknown && <span className="text-xs text-amber-300">Could not ask {loaderLabel(loader)} which versions it supports ({unknown}); every release is listed.</span>}
      </label>
    </div>
  )
}
