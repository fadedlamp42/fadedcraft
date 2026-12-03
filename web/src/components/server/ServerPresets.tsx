// settings presets on a server's settings tab: save this server's setup
// under a name, or apply a saved one (only while the server is stopped,
// since a preset rewrites config files)

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Save, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { api, type Preset } from '../../api'
import { Button, Card, inputClass, selectClass, useToast } from '../../ui'

const plural = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`

/** what a preset will do, in one line: "6G memory, max-players 2, spawn-protection 0, 1 config file" */
export function presetSummary(preset: Preset): string {
  const parts = [
    `${preset.settings.memory} memory`,
    ...preset.properties.map(([key, value]) => `${key} ${value}`),
    preset.files.length > 0 && plural(preset.files.length, 'config file', 'config files'),
    !preset.settings.autofix && 'autofix off',
    preset.settings.sleep_after_minutes === 0 ? 'never sleeps' : `sleeps after ${preset.settings.sleep_after_minutes} min`,
  ].filter(Boolean)
  return parts.join(', ')
}

export default function ServerPresets({ serverId, serverName, running }: { serverId: string; serverName: string; running: boolean }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const presets = useQuery({ queryKey: ['presets'], queryFn: api.presets })
  const [name, setName] = useState(`${serverName} setup`)
  const [chosen, setChosen] = useState('')
  const save = useMutation({
    mutationFn: () => api.savePreset(name, serverId),
    onSuccess: (preset) => {
      queryClient.invalidateQueries({ queryKey: ['presets'] })
      toast('green', `Saved ${preset.name}: ${presetSummary(preset)}`)
    },
    onError: (error) => toast('red', String(error)),
  })
  const apply = useMutation({
    mutationFn: (presetId: string) => api.applyPreset(serverId, presetId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['server', serverId] })
      queryClient.invalidateQueries({ queryKey: ['settings', serverId] })
      toast('green', 'Preset applied; it takes effect at the next start')
    },
    onError: (error) => toast('red', String(error)),
  })
  const remove = useMutation({
    mutationFn: (presetId: string) => api.deletePreset(presetId),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['presets'] }),
  })
  const selected = presets.data?.find((preset) => preset.id === chosen) ?? presets.data?.[0]
  return (
    <Card className="flex flex-col gap-4 p-5" data-testid="server-presets">
      <div>
        <div className="text-lg font-semibold text-zinc-50">Presets</div>
        <p className="mt-1 text-sm text-zinc-400">
          A preset is this server's setup to reuse: memory, Java, autofix, backups and sleep, every server setting you changed, and every config file you edited here. New servers and forks can start from one.
        </p>
      </div>
      <div className="flex flex-col gap-2 sm:flex-row">
        <input data-testid="preset-name" className={inputClass + ' flex-1'} value={name} onChange={(event) => setName(event.target.value)} />
        <Button data-testid="save-preset" variant="primary" disabled={!name.trim()} busy={save.isPending} onClick={() => save.mutate()}>
          <Save className="size-4" /> Save as preset
        </Button>
      </div>
      {selected && (
        <div className="flex flex-col gap-2 border-t border-ink-600 pt-4">
          <div className="flex flex-col gap-2 sm:flex-row">
            <select data-testid="preset-pick" className={selectClass + ' flex-1'} value={selected.id} onChange={(event) => setChosen(event.target.value)}>
              {presets.data?.map((preset) => (
                <option key={preset.id} value={preset.id}>
                  {preset.name}
                </option>
              ))}
            </select>
            <Button data-testid="apply-preset" disabled={running} busy={apply.isPending} onClick={() => apply.mutate(selected.id)}>
              Apply to this server
            </Button>
            <Button variant="ghost" aria-label={`Delete ${selected.name}`} onClick={() => remove.mutate(selected.id)}>
              <Trash2 className="size-4" />
            </Button>
          </div>
          <div className="text-xs text-zinc-400" data-testid="preset-summary">
            {presetSummary(selected)}
          </div>
          {running && <div className="text-xs text-zinc-500">Stop the server to apply a preset; it rewrites config files.</div>}
        </div>
      )}
    </Card>
  )
}
