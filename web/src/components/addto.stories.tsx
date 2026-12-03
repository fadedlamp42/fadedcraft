// "Add to" on a mod's page: packs, bundles, and making a new pack or bundle
// with the mod already in it, without leaving the page

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import type { Bundle } from '../bundlesApi'
import { pack, targets, verifiedPack } from '../storybook/fixtures'
import { requests } from '../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../storybook/phone'
import AddTo, { newestRelease } from './AddTo'

const meta = preview.meta({ title: 'Mods/Add to a pack or bundle' })

const creatures: Bundle = { id: 'b9', name: 'Creatures', description: '', created_at: '2026-12-02T09:00:00Z', mods: [{ project_id: 'am', title: "Alex's Mobs", icon_url: null }], used_by: [] }
const waystones = { id: 'LOpKHB2A', title: 'Waystones', loaders: ['fabric', 'forge', 'neoforge'], game_versions: ['1.20.1', '1.21', '1.21.1', '24w33a'] }
const api = { '/api/packs': [verifiedPack, pack], '/api/bundles': [creatures], '/api/meta/targets': targets }

export const AddToABundle = meta.story({
  parameters: { api: { ...api, 'PUT /api/bundles/b9': { ...creatures, mods: [...creatures.mods, { project_id: 'LOpKHB2A', title: 'Waystones', icon_url: null }] } } },
  render: () => <AddTo project={waystones} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fadedcraft.target')
    const canvas = within(canvasElement)
    await waitFor(() => expect(canvas.getByRole('option', { name: /Creatures/ })).toBeInTheDocument())
    await userEvent.selectOptions(canvas.getByTestId('drawer-target'), 'bundle:b9')
    await userEvent.click(canvas.getByTestId('drawer-add-to-bundle'))
    await waitFor(() => expect(requests.find((request) => request.method === 'PUT')?.body).toEqual({ name: 'Creatures', description: '', project_ids: ['am', 'LOpKHB2A'] }))
  },
})

export const NewBundleRightHere = meta.story({
  parameters: { api: { ...api, 'POST /api/bundles': { ...creatures, id: 'b10', name: 'Travel', mods: [] } } },
  render: () => <AddTo project={waystones} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.selectOptions(canvas.getByTestId('drawer-target'), '+bundle')
    await userEvent.type(canvas.getByTestId('drawer-new-bundle-name'), 'Travel')
    await userEvent.click(canvas.getByTestId('drawer-create-bundle'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/bundles')?.body).toEqual({ name: 'Travel', description: '', project_ids: ['LOpKHB2A'] }))
  },
})

export const NewPackRightHere = meta.story({
  globals: atPhoneSize,
  parameters: { api: { ...api, 'POST /api/packs': { created: true, id: 'p9', proposal: { resolution: { unavailable: [], conflicts: [] } } } } },
  render: () => <AddTo project={waystones} />,
  play: async ({ canvasElement }) => {
    await expect(newestRelease(waystones.game_versions)).toBe('1.21.1')
    const canvas = within(canvasElement)
    await userEvent.selectOptions(canvas.getByTestId('drawer-target'), '+pack')
    await userEvent.type(canvas.getByTestId('drawer-new-pack-name'), 'Travel Pack')
    await expectPhoneFriendly()
    await userEvent.click(canvas.getByTestId('drawer-create-pack'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs')?.body).toMatchObject({ name: 'Travel Pack', mods: ['LOpKHB2A'], loader: 'fabric' }))
    // the new pack becomes the target, so the fit panel for it shows next
    await waitFor(() => expect(localStorage.getItem('fadedcraft.target')).toBe('p9'))
  },
})
