// world backups: take one now, restore one, start a new world, and where the
// copies live (this machine, and the remote they are mirrored to)

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Archive, CloudOff, CloudUpload, Globe, RotateCcw } from 'lucide-react'
import { api } from '../../api'
import { Badge, Button, Card, useToast } from '../../ui'
import Term from '../Term'

export default function ServerBackups({ serverId, running }: { serverId: string; running: boolean }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const backups = useQuery({ queryKey: ['backups', serverId], queryFn: () => api.backups(serverId), refetchInterval: 10_000 })
  const refresh = () => queryClient.invalidateQueries({ queryKey: ['backups', serverId] })
  const onError = (error: Error) => toast('red', String(error))
  const take = useMutation({ mutationFn: () => api.takeBackup(serverId), onSuccess: (result) => (refresh(), toast('green', `Backed up as ${result.backup.name}`)), onError })
  const restore = useMutation({ mutationFn: (name: string) => api.restoreBackup(serverId, name), onSuccess: (result) => (refresh(), toast('green', result.outcome)), onError })
  const fresh = useMutation({ mutationFn: () => api.newWorld(serverId), onSuccess: (result) => (refresh(), toast('green', result.outcome)), onError })
  const data = backups.data
  return (
    <div className="flex flex-col gap-4" data-testid="backups">
      <Card className="flex flex-wrap items-center gap-4 p-5">
        <div className="flex-1 text-sm text-zinc-300">
          <div className="font-semibold text-zinc-50">
            <Term id="backup">Backups</Term>
          </div>
          <div className="mt-1 text-zinc-400">
            {data?.interval_hours ? `Every ${data.interval_hours} hours while the world is played, ` : 'Scheduled backups are off (Settings tab). '}
            and before every restore, new world, or repair that changes the mods. The newest {data?.kept ?? 12} are kept.
          </div>
          <div className="mt-2 flex items-center gap-2 text-xs">
            {data?.remote ? (
              <>
                <CloudUpload className="size-3.5 text-grass-400" /> copied to <span className="font-mono">{data.remote}</span>
                {data.last_sync && <Badge tone={data.last_sync.ok ? 'green' : 'red'}>{data.last_sync.ok ? `last copy ${new Date(data.last_sync.at).toLocaleTimeString()}` : `last copy failed: ${data.last_sync.message}`}</Badge>}
              </>
            ) : (
              <>
                <CloudOff className="size-3.5 text-zinc-500" /> only on this machine (set FADEDCRAFT_BACKUP_REMOTE to copy them elsewhere)
              </>
            )}
          </div>
        </div>
        <Button data-testid="backup-now" variant="primary" busy={take.isPending} onClick={() => take.mutate()}>
          <Archive className="size-4" /> Back up now
        </Button>
      </Card>

      <Card className="divide-y divide-ink-700">
        {data?.backups.length === 0 && <div className="p-6 text-center text-sm text-zinc-500">No backups yet.</div>}
        {data?.backups.map((backup) => (
          <div key={backup.name} className="flex items-center gap-3 px-4 py-3 text-sm" data-testid="backup-row">
            <span className="flex-1 text-zinc-200">{new Date(backup.created_at).toLocaleString()}</span>
            <Badge>{backup.reason.replace(/-/g, ' ')}</Badge>
            <span className="w-20 text-right text-xs text-zinc-500">{(backup.size / 1e6).toFixed(1)} MB</span>
            <Button
              size="sm"
              variant="ghost"
              disabled={running}
              title={running ? 'stop the server to restore' : 'replace the world with this backup (the current world is kept aside)'}
              busy={restore.isPending && restore.variables === backup.name}
              onClick={() => confirm(`Restore the world from ${new Date(backup.created_at).toLocaleString()}? The current world is backed up and kept aside first.`) && restore.mutate(backup.name)}
            >
              <RotateCcw className="size-3.5" /> Restore
            </Button>
          </div>
        ))}
      </Card>

      <Card className="flex flex-wrap items-center gap-4 p-5">
        <div className="flex-1 text-sm text-zinc-400">
          <div className="font-semibold text-zinc-50">New world</div>
          Back up this world, set it aside, and generate a fresh one at the next start. Change the <Term id="seed" /> or world type in Settings first if you want a particular one.
        </div>
        <Button disabled={running} title={running ? 'stop the server first' : undefined} busy={fresh.isPending} onClick={() => confirm('Start a new world? The current one is backed up and kept.') && fresh.mutate()}>
          <Globe className="size-4" /> New world
        </Button>
      </Card>
    </div>
  )
}
