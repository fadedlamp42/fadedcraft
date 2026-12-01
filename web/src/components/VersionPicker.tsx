// pin one mod to a specific build that runs on the pack's target

import { useMutation, useQuery } from '@tanstack/react-query'
import { api, type Lockfile, type PackMod } from '../api'
import { useToast } from '../ui'

export default function VersionPicker({ packId, lockfile, mod, onChanged }: { packId: string; lockfile: Lockfile; mod: PackMod; onChanged: () => void }) {
  const toast = useToast()
  const versions = useQuery({ queryKey: ['project-versions', mod.project_id], queryFn: () => api.projectVersions(mod.project_id), staleTime: 300_000 })
  const fitting = (versions.data ?? []).filter(
    (version) => version.game_versions.includes(lockfile.game_version) && version.loaders.includes(lockfile.loader),
  )
  const pin = useMutation({
    mutationFn: (versionId: string) => api.commit(packId, { pin: { [mod.project_id]: versionId } }),
    onSuccess: (result) => {
      onChanged()
      toast(result.committed ? 'green' : 'neutral', result.committed ? `${result.proposal.message} → r${result.revision}` : (result.reason ?? 'unchanged'))
    },
  })
  return (
    <select
      data-testid={`pin-${mod.slug}`}
      className="h-7 max-w-44 truncate rounded-md border border-ink-600 bg-ink-800 px-2 font-mono text-[11px] text-zinc-300"
      value={mod.version_id}
      disabled={pin.isPending || !versions.data}
      onChange={(event) => pin.mutate(event.target.value)}
      title="pin this mod to another build"
    >
      {!versions.data && <option value={mod.version_id}>{mod.version_number}</option>}
      {fitting.map((version) => (
        <option key={version.id} value={version.id}>
          {version.version_number}
          {version.version_type !== 'release' ? ` (${version.version_type})` : ''}
        </option>
      ))}
    </select>
  )
}
