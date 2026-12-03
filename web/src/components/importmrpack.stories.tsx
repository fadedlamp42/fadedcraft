// importing an .mrpack on the packs page: dropped on desktop, picked with the
// button on a phone, and a wrong file refused before anything uploads

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import type { MrpackImportReport } from '../api'
import Packs from '../pages/Packs'
import { pack, targets, verifiedPack } from '../storybook/fixtures'
import { requests } from '../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../storybook/phone'
import { importSummary } from './ImportMrpack'

const meta = preview.meta({ title: 'Packs/Import an .mrpack' })

const agedReport: MrpackImportReport = {
  name: 'Aged',
  source_version: '1.0.0',
  unmatched_files: ['mods/Essential_1-5-0-1_fabric_1-20-1.jar'],
  override_files: 2314,
  kept_non_mods: ['resourcepacks/Fancy Crops v1.3.zip', 'shaderpacks/photon_v1.3b.zip'],
  lockfile: { game_version: '1.20.1', loader: 'fabric', loader_version: '0.19.5', mods: [] },
}

const api = {
  '/api/packs': [verifiedPack, pack],
  '/api/meta/targets': targets,
  'POST /api/packs/import-file': { id: 'aged1', revision: 1, report: agedReport },
  'POST /api/packs/aged1/revisions/1/verify': { started: true, server_id: 's9' },
}

const mrpack = new File([new Uint8Array([80, 75, 3, 4])], 'Aged 1.0.0_broken.mrpack', { type: 'application/octet-stream' })

/** a real drag event carrying a file, as a browser fires it when a file is
 *  dragged in from the desktop. fireEvent cannot carry one: it copies a
 *  dataTransfer's own keys, and a real DataTransfer has none. */
const drag = (target: Element, type: 'dragover' | 'drop', file: File) => {
  const dataTransfer = new DataTransfer()
  dataTransfer.items.add(file)
  target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }))
}

const uploads = () => requests.filter((request) => request.path.startsWith('/api/packs/import-file'))

export const DropAnMrpack = meta.story({
  parameters: { api },
  render: () => <Packs />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const zone = await canvas.findByTestId('mrpack-drop-zone')
    drag(zone, 'dragover', mrpack)
    await expect(await canvas.findByTestId('mrpack-drop-hint')).toHaveTextContent('Drop the .mrpack')
    drag(zone, 'drop', mrpack)
    await waitFor(() => expect(uploads()).toHaveLength(1))
    await expect(uploads()[0].path).toContain('file_name=Aged%201.0.0_broken.mrpack')
    await expect(uploads()[0].body).toEqual({ file: 'Aged 1.0.0_broken.mrpack', size: 4 })
    // autofix starts by itself: a verification with autofix on
    await waitFor(() => expect(requests.find((request) => request.path === '/api/packs/aged1/revisions/1/verify')?.body).toEqual({ autofix: true }))
    await expect(await within(document.body).findByText(/Imported Aged: 0 mods pinned, kept as-is: 2314 config files/)).toBeInTheDocument()
  },
})

export const PickOneOnAPhone = meta.story({
  globals: atPhoneSize,
  parameters: { api },
  render: () => <Packs />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('import-mrpack')).toBeVisible()
    await expectPhoneFriendly()
    await userEvent.upload(canvas.getByTestId('import-mrpack-input'), mrpack)
    await waitFor(() => expect(uploads()).toHaveLength(1))
  },
})

export const AWrongFileIsRefused = meta.story({
  parameters: { api },
  render: () => <Packs />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const zone = await canvas.findByTestId('mrpack-drop-zone')
    const screenshot = new File(['x'], 'falcon.png', { type: 'image/png' })
    drag(zone, 'drop', screenshot)
    await expect(await within(document.body).findByText('falcon.png is not an .mrpack')).toBeInTheDocument()
    await expect(uploads()).toHaveLength(0)
  },
})

export const TheSummaryNamesWhatWasKept = meta.story({
  render: () => <div />,
  play: async () => {
    await expect(importSummary(agedReport)).toBe(
      'Imported Aged: 0 mods pinned, kept as-is: 2314 config files, 2 resource packs, shaders and datapacks, 1 mod Modrinth does not host. Test-booting it now; autofix repairs what it can.',
    )
  },
})
