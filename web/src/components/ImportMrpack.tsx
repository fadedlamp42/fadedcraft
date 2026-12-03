// importing an .mrpack someone already has: drop it anywhere on the packs
// page, or pick it with the button (phones cannot drag). the file becomes r1
// of a new pack, then a verification with autofix starts right away, so a
// broken pack gets test-booted and repaired without another click.

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { FileUp } from 'lucide-react'
import { useRef, useState, type DragEvent, type ReactNode } from 'react'
import { useNavigate } from 'react-router-dom'
import { api, type MrpackImportReport } from '../api'
import { Button, useToast } from '../ui'

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`

/** one sentence saying what came in and what was kept as-is */
export function importSummary(report: MrpackImportReport): string {
  const kept = [
    report.override_files > 0 && count(report.override_files, 'config file', 'config files'),
    report.kept_non_mods.length > 0 && count(report.kept_non_mods.length, 'resource pack, shader or datapack', 'resource packs, shaders and datapacks'),
    report.unmatched_files.length > 0 && count(report.unmatched_files.length, 'mod Modrinth does not host', 'mods Modrinth does not host'),
  ].filter(Boolean)
  const keptText = kept.length > 0 ? `, kept as-is: ${kept.join(', ')}` : ''
  return `Imported ${report.name}: ${count(report.lockfile.mods.length, 'mod', 'mods')} pinned${keptText}. Test-booting it now; autofix repairs what it can.`
}

const isMrpack = (file: File) => file.name.toLowerCase().endsWith('.mrpack')

function useImportMrpack() {
  const navigate = useNavigate()
  const toast = useToast()
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async (file: File) => {
      const imported = await api.importFile(file)
      // the verification is a convenience; the pack exists even if it cannot start
      await api.verifyWith(imported.id, imported.revision, true).catch(() => undefined)
      return imported
    },
    onSuccess: ({ id, report }) => {
      queryClient.invalidateQueries({ queryKey: ['packs'] })
      toast('green', importSummary(report))
      navigate(`/packs/${id}`)
    },
    onError: (error) => toast('red', `Could not import: ${String(error).replace(/^Error: /, '')}`),
  })
}

/** the button half: opens a file picker limited to .mrpack */
function ImportMrpackButton({ onPick, busy }: { onPick: (file: File) => void; busy: boolean }) {
  const input = useRef<HTMLInputElement>(null)
  return (
    <>
      <input
        ref={input}
        type="file"
        accept=".mrpack"
        className="hidden"
        data-testid="import-mrpack-input"
        onChange={(event) => {
          const file = event.target.files?.[0]
          if (file) onPick(file)
          event.target.value = ''
        }}
      />
      <Button data-testid="import-mrpack" busy={busy} onClick={() => input.current?.click()}>
        <FileUp className="size-4" /> Import .mrpack
      </Button>
    </>
  )
}

/**
 * wraps a page so an .mrpack dropped anywhere on it imports. the page gets
 * the import button to place itself (in its header). while a file is
 * dragged over, an outline says where it will go; anything that is not an
 * .mrpack is refused with a toast instead of uploading.
 */
export function MrpackDropZone({ children }: { children: (importButton: ReactNode) => ReactNode }) {
  const importMrpack = useImportMrpack()
  const toast = useToast()
  const [dragging, setDragging] = useState(false)
  const take = (file: File) => {
    if (!isMrpack(file)) {
      toast('red', `${file.name} is not an .mrpack`)
      return
    }
    importMrpack.mutate(file)
  }
  const onDrop = (event: DragEvent) => {
    event.preventDefault()
    setDragging(false)
    const file = event.dataTransfer.files[0]
    if (file) take(file)
  }
  return (
    <div
      data-testid="mrpack-drop-zone"
      className="relative"
      onDragOver={(event) => {
        event.preventDefault()
        setDragging(true)
      }}
      onDragLeave={(event) => {
        if (event.currentTarget === event.target) setDragging(false)
      }}
      onDrop={onDrop}
    >
      {children(<ImportMrpackButton onPick={take} busy={importMrpack.isPending} />)}
      {(dragging || importMrpack.isPending) && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center rounded-xl border-2 border-dashed border-grass-500/70 bg-zinc-950/80">
          <div className="flex flex-col items-center gap-2 text-zinc-100">
            <FileUp className="size-8 text-grass-400" />
            <div className="font-semibold" data-testid="mrpack-drop-hint">
              {importMrpack.isPending ? 'Importing…' : 'Drop the .mrpack to import it as a new pack'}
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
