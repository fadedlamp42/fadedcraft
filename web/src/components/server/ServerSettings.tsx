// a server's settings as a form: fadedcraft's own (memory, java, autofix, backups)
// and server.properties, each field typed and bounded so an invalid value cannot be
// entered. a running server takes the change at its next start, or right away
// after an announced countdown.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useMemo, useState } from 'react'
import { api, type Setting } from '../../api'
import { Badge, Button, Card, inputClass, selectClass, useToast } from '../../ui'
import CountdownPicker, { useCountdown } from '../CountdownPicker'
import Term from '../Term'

function Field({ setting, value, onChange, locked }: { setting: Setting; value: string; onChange: (value: string) => void; locked: boolean }) {
  const common = { disabled: locked, 'data-testid': `property-${setting.key}` }
  const input =
    setting.type === 'boolean' ? (
      <select {...common} className={selectClass} value={value} onChange={(event) => onChange(event.target.value)}>
        <option value="true">On</option>
        <option value="false">Off</option>
      </select>
    ) : setting.type === 'choice' ? (
      <select {...common} className={selectClass} value={value} onChange={(event) => onChange(event.target.value)}>
        {setting.options?.map((option) => (
          <option key={option} value={option}>
            {option.replace('minecraft:', '').replace('_', ' ')}
          </option>
        ))}
      </select>
    ) : setting.type === 'integer' ? (
      <input {...common} type="number" className={inputClass} min={setting.min} max={setting.max} value={value} onChange={(event) => onChange(event.target.value)} />
    ) : (
      <input {...common} className={inputClass} value={value} onChange={(event) => onChange(event.target.value)} />
    )
  return (
    <label className="flex flex-col gap-1">
      <span className="text-sm text-zinc-200">
        {setting.label}
        {setting.type === 'integer' && (
          <span className="ml-2 text-xs text-zinc-500">
            {setting.min} to {setting.max}
          </span>
        )}
      </span>
      {input}
      <span className="text-xs leading-relaxed text-zinc-500">
        {setting.help}
        {locked && ' This world already exists, so it only applies to a new world (Backups tab, New world).'}
      </span>
    </label>
  )
}

/// a value the form will refuse before the server ever sees it
function problem(setting: Setting, value: string) {
  if (setting.type !== 'integer') return null
  const number = Number(value)
  if (!Number.isInteger(number)) return `${setting.label} must be a whole number`
  if (number < (setting.min ?? -Infinity) || number > (setting.max ?? Infinity)) return `${setting.label} must be between ${setting.min} and ${setting.max}`
  return null
}

export default function ServerSettings({ serverId }: { serverId: string }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const loaded = useQuery({ queryKey: ['settings', serverId], queryFn: () => api.settings(serverId) })
  const [edits, setEdits] = useState<Record<string, string>>({})
  const [settings, setSettings] = useState<Record<string, unknown>>({})
  const [applyNow, setApplyNow] = useState(true)
  const [countdown, setCountdown] = useCountdown()
  const values = useMemo(() => Object.fromEntries(loaded.data?.values ?? []), [loaded.data])
  const save = useMutation({
    mutationFn: () =>
      api.saveSettings(serverId, {
        ...settings,
        properties: Object.entries(edits),
        then: applyNow ? 'restart' : 'save',
        countdown,
      }),
    onSuccess: (result) => {
      setEdits({})
      setSettings({})
      queryClient.invalidateQueries({ queryKey: ['settings', serverId] })
      queryClient.invalidateQueries({ queryKey: ['server', serverId] })
      toast('green', result.outcome)
    },
    onError: (error) => toast('red', String(error)),
  })
  if (!loaded.data) return <div className="text-zinc-500">Loading settings…</div>
  const data = loaded.data
  const current = { ...data.settings, ...settings } as typeof data.settings
  const groups = [...new Set(data.schema.map((setting) => setting.group))]
  const known = new Set(data.schema.map((setting) => setting.key))
  const others = data.values.filter(([key]) => !known.has(key))
  const valueOf = (setting: Setting) => edits[setting.key] ?? values[setting.key] ?? setting.default
  const problems = data.schema.map((setting) => problem(setting, valueOf(setting))).filter(Boolean)
  const changed = Object.keys(edits).length + Object.keys(settings).length
  return (
    <div className="flex flex-col gap-4" data-testid="settings">
      <Card className="grid gap-4 p-5 md:grid-cols-2">
        <div className="font-semibold text-zinc-50 md:col-span-2">fadedcraft</div>
        <label className="flex flex-col gap-1">
          <span className="text-sm text-zinc-200">Name</span>
          <input className={inputClass} value={current.name} onChange={(event) => setSettings({ ...settings, name: event.target.value })} />
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-sm text-zinc-200">
            <Term id="memory" />
          </span>
          <select data-testid="setting-memory" className={selectClass} value={current.memory} onChange={(event) => setSettings({ ...settings, memory: event.target.value })}>
            {data.memory_options.map((option) => (
              <option key={option}>{option}</option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-sm text-zinc-200">
            <Term id="java" />
          </span>
          <select className={selectClass} value={current.java_tag ?? 'default'} onChange={(event) => setSettings({ ...settings, java_tag: event.target.value })}>
            <option value="default">automatic ({data.settings.java_default} for this Minecraft version)</option>
            {data.java_options.map((option) => (
              <option key={option}>{option}</option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-sm text-zinc-200">
            <Term id="backup">Backups</Term>
          </span>
          <select className={selectClass} value={current.backup_interval_hours} onChange={(event) => setSettings({ ...settings, backup_interval_hours: Number(event.target.value) })}>
            {[0, 1, 3, 6, 12, 24].map((hours) => (
              <option key={hours} value={hours}>
                {hours === 0 ? 'off' : `every ${hours} hour${hours === 1 ? '' : 's'} while it is played`}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-sm text-zinc-200">Sleep when empty</span>
          <select className={selectClass} value={current.sleep_after_minutes} onChange={(event) => setSettings({ ...settings, sleep_after_minutes: Number(event.target.value) })} data-testid="setting-sleep">
            {[0, 10, 30, 60, 120].map((minutes) => (
              <option key={minutes} value={minutes}>
                {minutes === 0 ? 'never' : `after ${minutes} minutes with nobody on`}
              </option>
            ))}
          </select>
          <span className="text-xs text-zinc-500">Sleeping stops it to free memory; joining wakes it (instantly for fast packs, a rejoin for slow ones).</span>
        </label>
        <label className="flex items-start gap-2 md:col-span-2">
          <input type="checkbox" className="mt-1" checked={current.autofix} onChange={(event) => setSettings({ ...settings, autofix: event.target.checked })} data-testid="setting-autofix" />
          <span className="text-sm text-zinc-300">
            <Term id="autofix" />: when the server fails in a way fadedcraft recognizes, repair it and start it again.
          </span>
        </label>
      </Card>

      {groups.map((group) => (
        <Card key={group} className="grid gap-4 p-5 md:grid-cols-2">
          <div className="font-semibold text-zinc-50 md:col-span-2">{group}</div>
          {data.schema
            .filter((setting) => setting.group === group)
            .map((setting) => (
              <Field
                key={setting.key}
                setting={setting}
                value={valueOf(setting)}
                locked={setting.new_world_only && data.world_exists}
                onChange={(value) => setEdits({ ...edits, [setting.key]: value })}
              />
            ))}
        </Card>
      ))}

      {others.length > 0 && (
        <details className="rounded-2xl border border-ink-700 bg-ink-900/80 p-5">
          <summary className="cursor-pointer font-semibold text-zinc-50">Other settings in server.properties ({others.length})</summary>
          <div className="mt-4 grid gap-3 md:grid-cols-2">
            {others.map(([key, value]) => (
              <label key={key} className="flex flex-col gap-1">
                <span className="font-mono text-xs text-zinc-400">{key}</span>
                <input className={inputClass} value={edits[key] ?? value} onChange={(event) => setEdits({ ...edits, [key]: event.target.value })} />
              </label>
            ))}
          </div>
          <div className="mt-4 flex flex-wrap gap-2">
            {data.managed.map(([key, value]) => (
              <Badge key={key}>
                {key}={value} (managed by fadedcraft)
              </Badge>
            ))}
          </div>
        </details>
      )}

      <Card className="sticky bottom-4 flex flex-col gap-3 border-grass-500/30 p-4">
        {problems.length > 0 && <div className="text-sm text-red-300">{problems.join('; ')}</div>}
        {data.running && (
          <div className="flex flex-col gap-2 text-sm text-zinc-300">
            <label className="flex items-center gap-2">
              <input type="radio" checked={applyNow} onChange={() => setApplyNow(true)} /> apply now:
            </label>
            {applyNow && <CountdownPicker value={countdown} onChange={setCountdown} />}
            <label className="flex items-center gap-2">
              <input type="radio" checked={!applyNow} onChange={() => setApplyNow(false)} data-testid="apply-later" /> save, and apply at the next start
            </label>
          </div>
        )}
        <div className="flex items-center justify-end gap-3">
          <span className="text-xs text-zinc-500">{changed ? `${changed} change${changed === 1 ? '' : 's'}` : 'no changes'}</span>
          <Button data-testid="save-settings" variant="primary" disabled={!changed || problems.length > 0} busy={save.isPending} onClick={() => save.mutate()}>
            Save{data.running && applyNow ? ' and restart' : ''}
          </Button>
        </div>
      </Card>
    </div>
  )
}
