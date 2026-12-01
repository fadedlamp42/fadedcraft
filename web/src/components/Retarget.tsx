// move a pack to another minecraft version or loader, previewing exactly what survives

import { useMutation, useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { api, MOD_LOADERS, loaderLabel, type Loader, type Lockfile } from '../api'
import { Button, Card, selectClass, useToast } from '../ui'
import ProposalView from './ProposalView'

export default function Retarget({ packId, lockfile, onChanged }: { packId: string; lockfile: Lockfile; onChanged: () => void }) {
  const toast = useToast()
  const [gameVersion, setGameVersion] = useState(lockfile.game_version)
  const [loader, setLoader] = useState<Loader>(lockfile.loader)
  const [dropUnavailable, setDropUnavailable] = useState(false)
  const versions = useQuery({ queryKey: ['game-versions'], queryFn: api.gameVersions, staleTime: Infinity })
  const preview = useMutation({ mutationFn: () => api.preview(packId, { game_version: gameVersion, loader }) })
  const commit = useMutation({
    mutationFn: () => api.commit(packId, { game_version: gameVersion, loader, allow_partial: dropUnavailable }),
    onSuccess: (result) => {
      preview.reset()
      onChanged()
      toast(result.committed ? 'green' : 'red', result.committed ? `Retargeted → r${result.revision}` : (result.reason ?? 'Not committed'))
    },
  })
  return (
    <div className="flex flex-col gap-4">
      <Card className="flex flex-wrap items-center gap-3 p-4">
        <span className="text-sm text-zinc-400">Move this pack to</span>
        <select data-testid="retarget-version" className={selectClass} value={gameVersion} onChange={(event) => setGameVersion(event.target.value)}>
          {versions.data?.slice(0, 60).map((version) => (
            <option key={version.version}>{version.version}</option>
          ))}
        </select>
        <select className={selectClass} value={loader} onChange={(event) => setLoader(event.target.value as Loader)}>
          {MOD_LOADERS.map((name) => (
            <option key={name} value={name}>
              {loaderLabel(name)}
            </option>
          ))}
        </select>
        <Button data-testid="retarget-preview" variant="primary" busy={preview.isPending} onClick={() => preview.mutate()}>
          Preview
        </Button>
        <p className="w-full text-xs text-zinc-500">
          Every chosen mod is re-resolved for the new target. Nothing is written until you commit, and the current revision stays available either way.
        </p>
      </Card>
      {preview.error && <div className="text-sm text-red-300">{String(preview.error)}</div>}
      {preview.data && (
        <>
          {preview.data.resolution.unavailable.length > 0 && (
            <label className="flex items-center gap-2 text-sm text-zinc-300">
              <input type="checkbox" checked={dropUnavailable} onChange={(event) => setDropUnavailable(event.target.checked)} />
              Drop the {preview.data.resolution.unavailable.length} unavailable mod(s) and commit anyway
            </label>
          )}
          <ProposalView
            title={`Retarget to ${loaderLabel(loader)} ${gameVersion}`}
            proposal={preview.data}
            allowPartial={dropUnavailable}
            committing={commit.isPending}
            onCancel={() => preview.reset()}
            onCommit={() => commit.mutate()}
          />
        </>
      )}
    </div>
  )
}
