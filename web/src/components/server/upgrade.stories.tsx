// moving a world to a newer pack revision: the plan names what a removed mod
// owns in the world, the preview is a copy you can join, and the move only
// unlocks once the preview booted and the real server is stopped

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../../.storybook/preview'
import type { DescribedServer } from '../../api'
import { crashedServer, verifiedPack } from '../../storybook/fixtures'
import { requests } from '../../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../../storybook/phone'
import type { UpgradePlan } from '../../upgradeApi'
import UpgradePanel from './Upgrade'

const meta = preview.meta({ title: 'Server/Move to a newer pack' })

const stopped: DescribedServer = { ...crashedServer, status: { ...crashedServer.status, phase: 'stopped', reason: null } }
const previewServer: DescribedServer = {
  ...crashedServer,
  server: { ...crashedServer.server, id: 'pv', name: 'Cozy Survival r6 (preview of r7)', revision: 7, port: 25566, preview_of: 's1' },
  status: {
    ...crashedServer.status,
    phase: 'ready',
    boot_seconds: 41.2,
    reason: null,
    players: ['fadedlamp'],
    repairs: [],
    // the real line minecraft 1.21.1 printed when the move test's preview met a waystone (2026-12-02)
    error_lines: ['[09:30:33] [Server thread/ERROR]: Recoverable errors when loading section [0, 7, 0]: (Unknown registry key in ResourceKey[minecraft:root / minecraft:block]: waystones:waystone -> using default)'],
  },
  addresses: [{ label: 'Tailscale', address: '100.64.0.15:25566' }],
}

const mod = (project_id: string, title: string) => ({ ...verifiedPackMod, project_id, title, slug: project_id })
const verifiedPackMod = {
  project_id: 'x', slug: 'x', title: 'x', icon_url: null, version_id: 'v', version_number: '1.0.0', file_name: 'x.jar', url: '', sha1: '', sha512: '', size: 1,
  client_side: 'required' as const, server_side: 'required' as const, required_by: null,
}

const plan = (withPreview: boolean): UpgradePlan => ({
  from_revision: 6,
  to_revision: 7,
  diff: { target_changed: null, added: [mod('farmers', "Farmer's Delight")], removed: [mod('tough', 'Tough As Nails'), mod('jei', 'Just Enough Items')], changed: [{ project_id: 'sodium', title: 'Sodium', from: '0.6.0', to: '0.6.3' }] },
  leaving: [
    { project_id: 'tough', title: 'Tough As Nails', mod_ids: ['toughasnails'], footprints: [{ mod_id: 'toughasnails', chunks: 41, entity_chunks: 0, examples: ['the overworld -488, 24'], players: ['Ana'], dimensions: [], mentions: 96 }] },
    { project_id: 'jei', title: 'Just Enough Items', mod_ids: ['jei'], footprints: [] },
  ],
  scan: { worlds: ['world'], chunks_read: 2304, unreadable_chunks: 0 },
  preview: withPreview ? previewServer.server : null,
  preview_booted: withPreview,
})

const packAnswer = { pack: { ...verifiedPack, latest_revision: 7 }, revisions: [6, 7].map((number) => ({ ...verifiedPack.latest!, number, message: number === 7 ? "add Farmer's Delight; remove Tough As Nails, JEI" : 'r6' })) }

export const WhatTheMoveWouldDelete = meta.story({
  parameters: { api: { '/api/packs/p2': packAnswer, '/api/servers/s1/upgrade': plan(false), 'POST /api/servers/s1/preview': previewServer } },
  render: () => <UpgradePanel described={stopped} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('leaving-tough')).toHaveTextContent('blocks in 41 chunks (e.g. the overworld -488, 24); items carried by Ana')
    await expect(canvas.getByTestId('leaving-jei')).toHaveTextContent('nothing of it in the world')
    await expect(canvas.getByTestId('upgrade-target')).toHaveValue('7')
    await userEvent.click(canvas.getByTestId('start-preview'))
    await waitFor(() => expect(requests.some((request) => request.method === 'POST' && request.path === '/api/servers/s1/preview')).toBe(true))
    await expect(requests.find((request) => request.path === '/api/servers/s1/preview')?.body).toEqual({ revision: 7 })
  },
})

export const PreviewBootedMoveUnlocks = meta.story({
  parameters: { api: { '/api/packs/p2': packAnswer, '/api/servers/s1/upgrade': plan(true), '/api/servers/pv': previewServer, 'POST /api/servers/s1/move': { description: 'moved', server: stopped } } },
  render: () => <UpgradePanel described={stopped} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('preview-phase')).toHaveTextContent('online')
    await expect(canvas.getByTestId('preview')).toHaveTextContent('fadedlamp looking around')
    await expect(canvas.getByTestId('lost-on-load')).toHaveTextContent('could not load waystones:waystone')
    window.confirm = () => true
    const move = canvas.getByTestId('move-server')
    await expect(move).toBeEnabled()
    await userEvent.click(move)
    await waitFor(() => expect(requests.some((request) => request.method === 'POST' && request.path === '/api/servers/s1/move')).toBe(true))
  },
})

/** aged after LevelZ: her save still says three hearts */
const threeHearts = { uuid: 'd1ee', name: 'fadedlamp42', changed: [{ attribute: 'minecraft:generic.max_health', label: 'max health', base: 6, vanilla: 20, likely_source: 'config/levelz.json5: "healthBase": 6.0,' }] }

export const AMoveResetsStatsARemovedModLeft = meta.story({
  parameters: { api: { '/api/packs/p2': packAnswer, '/api/servers/s1/upgrade': { ...plan(true), players: [threeHearts] }, '/api/servers/pv': previewServer, 'POST /api/servers/s1/move': { description: 'moved; fadedlamp42: max health reset to 20', server: stopped } } },
  render: () => <UpgradePanel described={stopped} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('changed-players')).toHaveTextContent('fadedlamp42: max health 6 instead of 20 (probably config/levelz.json5)')
    const reset = canvas.getByTestId('reset-player-stats')
    await expect(reset).toBeChecked()
    window.confirm = () => true
    await userEvent.click(canvas.getByTestId('move-server'))
    await waitFor(() => expect(requests.some((request) => request.method === 'POST' && request.path === '/api/servers/s1/move')).toBe(true))
    await expect(requests.find((request) => request.path === '/api/servers/s1/move')?.body).toEqual({ reset_player_stats: true })
  },
})

export const RunningServerMustStopFirst = meta.story({
  parameters: { api: { '/api/packs/p2': packAnswer, '/api/servers/s1/upgrade': plan(true), '/api/servers/pv': previewServer } },
  render: () => <UpgradePanel described={{ ...stopped, status: { ...stopped.status, phase: 'ready' } }} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await canvas.findByTestId('preview-phase')
    await expect(canvas.getByTestId('move-server')).toBeDisabled()
    await expect(canvas.getByTestId('preview')).toHaveTextContent('Stop Cozy Survival r6 first')
  },
})

export const AlreadyOnTheNewest = meta.story({
  parameters: { api: { '/api/packs/p2': { ...packAnswer, pack: { ...packAnswer.pack, latest_revision: 6 } } } },
  render: () => <UpgradePanel described={stopped} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    // the picker must say what is true: staying put, not an older revision it will not move to
    await waitFor(() => expect(canvas.getByTestId('upgrade-target')).toHaveDisplayValue('stay on r6'))
    await expect(canvas.queryByTestId('start-preview')).toBeNull()
  },
})

export const OnAPhone = meta.story({
  globals: atPhoneSize,
  parameters: { api: { '/api/packs/p2': packAnswer, '/api/servers/s1/upgrade': plan(true), '/api/servers/pv': previewServer } },
  render: () => <UpgradePanel described={stopped} />,
  play: async ({ canvasElement }) => {
    await within(canvasElement).findByTestId('preview-phase')
    await expectPhoneFriendly()
  },
})
