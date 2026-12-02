// a server's config files, editable in the browser. a file that parsed before an
// edit must still parse after it (the server refuses otherwise), and every save
// can be undone from its history.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { clsx } from 'clsx'
import { FileText, History, Undo2 } from 'lucide-react'
import { useState } from 'react'
import { api } from '../../api'
import { Button, Card, inputClass, useToast } from '../../ui'
import CountdownPicker, { useCountdown } from '../CountdownPicker'

export default function ServerFiles({ serverId, running }: { serverId: string; running: boolean }) {
  const toast = useToast()
  const queryClient = useQueryClient()
  const files = useQuery({ queryKey: ['files', serverId], queryFn: () => api.files(serverId) })
  const [selected, setSelected] = useState<string | null>(null)
  const [filter, setFilter] = useState('')
  const [draft, setDraft] = useState<string | null>(null)
  const [restart, setRestart] = useState(false)
  const [countdown, setCountdown] = useCountdown()
  const content = useQuery({ queryKey: ['file', serverId, selected], queryFn: () => api.readFile(serverId, selected!), enabled: !!selected })
  const history = useQuery({ queryKey: ['file-history', serverId, selected], queryFn: () => api.fileHistory(serverId, selected!), enabled: !!selected })
  const choose = (path: string) => {
    setSelected(path)
    setDraft(null)
  }
  const save = useMutation({
    mutationFn: (text: string) => api.writeFile(serverId, selected!, text, { then: restart ? 'restart' : 'save', countdown }),
    onSuccess: (result) => {
      setDraft(null)
      ;['file', 'file-history', 'files', 'server'].forEach((key) => queryClient.invalidateQueries({ queryKey: [key] }))
      toast('green', result.outcome)
    },
    onError: (error) => toast('red', String(error)),
  })
  const shown = (files.data?.files ?? []).filter((file) => file.path.toLowerCase().includes(filter.toLowerCase()))
  const text = draft ?? content.data?.content ?? ''
  const dirty = draft !== null && draft !== content.data?.content
  return (
    <div className="grid gap-4 lg:grid-cols-[18rem_1fr]" data-testid="files">
      <Card className="flex max-h-[640px] flex-col overflow-hidden">
        <input className={inputClass + ' m-3 h-9'} placeholder="filter, e.g. create or .toml" value={filter} onChange={(event) => setFilter(event.target.value)} />
        <div className="scrollbar-thin flex-1 overflow-y-auto px-2 pb-2">
          {files.data?.files.length === 0 && <div className="p-3 text-sm text-zinc-500">No config files yet. Mods write theirs the first time the server starts.</div>}
          {shown.map((file) => (
            <button
              key={file.path}
              data-testid={`file-${file.path}`}
              onClick={() => choose(file.path)}
              className={clsx('flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left font-mono text-xs', selected === file.path ? 'bg-grass-500/10 text-grass-300' : 'text-zinc-400 hover:bg-ink-800 hover:text-zinc-100')}
            >
              <FileText className="size-3.5 shrink-0" /> <span className="truncate">{file.path}</span>
            </button>
          ))}
        </div>
      </Card>
      {selected ? (
        <div className="flex flex-col gap-3">
          <Card className="overflow-hidden">
            <div className="flex items-center justify-between border-b border-ink-700 px-4 py-2 font-mono text-xs text-zinc-400">
              {selected}
              {dirty && <span className="text-amber-300">unsaved</span>}
            </div>
            <textarea
              data-testid="file-editor"
              className="console scrollbar-thin h-[480px] w-full resize-none bg-ink-950 p-4 text-zinc-200 outline-none"
              spellCheck={false}
              value={text}
              onChange={(event) => setDraft(event.target.value)}
            />
          </Card>
          <Card className="flex flex-col gap-3 p-4">
            {running && (
              <label className="flex items-center gap-2 text-sm text-zinc-300">
                <input type="checkbox" checked={restart} onChange={(event) => setRestart(event.target.checked)} /> restart the server to apply it
              </label>
            )}
            {running && restart && <CountdownPicker value={countdown} onChange={setCountdown} />}
            <div className="flex justify-end gap-2">
              {dirty && (
                <Button variant="ghost" onClick={() => setDraft(null)}>
                  Discard
                </Button>
              )}
              <Button data-testid="save-file" variant="primary" disabled={!dirty} busy={save.isPending} onClick={() => save.mutate(text)}>
                Save
              </Button>
            </div>
          </Card>
          {history.data && history.data.edits.length > 0 && (
            <Card className="p-4">
              <div className="mb-2 flex items-center gap-2 text-sm font-semibold text-zinc-200">
                <History className="size-4" /> Earlier saves
              </div>
              {history.data.edits.map((edit) => (
                <div key={edit.id} className="flex items-center gap-3 py-1 text-xs text-zinc-400">
                  <span className="flex-1">{new Date(edit.edited_at).toLocaleString()}</span>
                  {edit.before !== null && (
                    <Button size="sm" variant="ghost" onClick={() => setDraft(edit.before)} title="load the text from before this save into the editor">
                      <Undo2 className="size-3.5" /> undo this save
                    </Button>
                  )}
                </div>
              ))}
            </Card>
          )}
        </div>
      ) : (
        <Card className="grid place-items-center p-10 text-sm text-zinc-500">Pick a file to edit it.</Card>
      )}
    </div>
  )
}
