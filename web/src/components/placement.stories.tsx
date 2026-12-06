// where a mod runs: both sides, server only or clients only. choosing commits
// a new revision with the placement, the way pinning a version does

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import { requests } from '../storybook/mockApi'
import { c2me } from '../storybook/fixtures'
import PlacementPicker from './PlacementPicker'

const meta = preview.meta({ title: 'Components/Placement' })

export const ServerOnlyCommitsARevision = meta.story({
  parameters: {
    api: { 'POST /api/packs/p1/revisions': { committed: true, revision: 22, proposal: { message: 'Concurrent Chunk Management Engine (Fabric) runs on server only' } } },
  },
  render: () => <PlacementPicker packId="p1" mod={c2me} onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const picker = canvas.getByLabelText('Where Concurrent Chunk Management Engine (Fabric) runs')
    // optional on clients reads as both sides: launchers install it
    await expect(picker).toHaveValue('both')
    await userEvent.selectOptions(picker, 'server_only')
    await waitFor(() => expect(requests.find((request) => request.method === 'POST')?.body).toEqual({ placements: { 'id-c2me-fabric': 'server_only' } }))
  },
})

export const ServerOnlyAlready = meta.story({
  render: () => <PlacementPicker packId="p1" mod={{ ...c2me, client_side: 'unsupported' }} onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('combobox')).toHaveValue('server_only')
  },
})
