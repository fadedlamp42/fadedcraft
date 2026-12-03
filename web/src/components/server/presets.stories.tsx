// settings presets and forking: save a server's setup, start a new server
// from it, and fork a server onto a newer revision without touching it

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../../.storybook/preview'
import type { Preset } from '../../api'
import Servers from '../../pages/Servers'
import { crashedServer, pack, verifiedPack } from '../../storybook/fixtures'
import { requests } from '../../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../../storybook/phone'
import ForkServer from './ForkServer'
import ServerPresets, { presetSummary } from './ServerPresets'

const meta = preview.meta({ title: 'Servers/Presets and forks' })

// the Aged server's real choices: 6G, two players, no spawn protection
const agedSetup: Preset = {
  id: 'pr1',
  name: 'Aged setup',
  created_at: '2026-12-03T12:00:00Z',
  source_server: 's1',
  settings: { memory: '6G', java_tag: null, autofix: true, backup_interval_hours: 6, sleep_after_minutes: 30 },
  properties: [
    ['max-players', '2'],
    ['spawn-protection', '0'],
  ],
  files: [{ path: 'config/DistantHorizons.toml', content: 'x' }],
}

const stoppedServer = { ...crashedServer, status: { ...crashedServer.status, phase: 'stopped' as const } }

export const SaveThisServerAsAPreset = meta.story({
  parameters: { api: { '/api/presets': [], 'POST /api/presets': agedSetup } },
  render: () => <ServerPresets serverId="s1" serverName="Aged r3" running={false} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByTestId('preset-name')).toHaveValue('Aged r3 setup')
    await userEvent.click(canvas.getByTestId('save-preset'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/presets')?.body).toEqual({ name: 'Aged r3 setup', server_id: 's1' }))
    await expect(await within(document.body).findByText(/Saved Aged setup: 6G memory, max-players 2, spawn-protection 0, 1 config file/)).toBeInTheDocument()
  },
})

export const ApplyOnlyWhileStopped = meta.story({
  parameters: { api: { '/api/presets': [agedSetup], 'POST /api/servers/s1/preset': stoppedServer } },
  render: () => <ServerPresets serverId="s1" serverName="Cozy" running={true} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('apply-preset')).toBeDisabled()
    await expect(canvas.getByTestId('preset-summary')).toHaveTextContent('6G memory, max-players 2, spawn-protection 0, 1 config file, sleeps after 30 min')
  },
})

export const ForkOntoANewerRevisionWithAFreshWorld = meta.story({
  globals: atPhoneSize,
  parameters: { api: { '/api/packs': [verifiedPack, pack], 'POST /api/servers/s1/fork': { ...stoppedServer, server: { ...stoppedServer.server, id: 's9', name: 'Cozy Survival (r4)', port: 25570 } } } },
  render: () => <ForkServer server={crashedServer.server} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await waitFor(() => expect(canvas.getByTestId('fork-revision')).toHaveDisplayValue('r4 (latest)'))
    await userEvent.click(canvas.getByTestId('fork-world-fresh'))
    await expectPhoneFriendly()
    await userEvent.click(canvas.getByTestId('fork-start'))
    await waitFor(() =>
      expect(requests.find((request) => request.path === '/api/servers/s1/fork')?.body).toEqual({ name: 'Cozy Survival r6 (r4)', pack_id: 'p2', revision: 4, world: 'fresh' }),
    )
    await expect(await within(document.body).findByText(/Cozy Survival \(r4\) is starting on port 25570; Cozy Survival r6 is unchanged/)).toBeInTheDocument()
  },
})

export const StartANewServerFromAPreset = meta.story({
  parameters: { api: { '/api/packs': [verifiedPack], '/api/servers': [], '/api/presets': [agedSetup], 'POST /api/servers': stoppedServer } },
  render: () => <Servers />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('new-server'))
    await userEvent.selectOptions(await canvas.findByTestId('server-preset'), 'pr1')
    await expect(canvas.getByTestId('server-preset-summary')).toHaveTextContent(`Starts with ${presetSummary(agedSetup)}`)
    await userEvent.click(canvas.getByTestId('start-server'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/servers')?.body).toMatchObject({ pack_id: 'p2', preset_id: 'pr1' }))
  },
})
