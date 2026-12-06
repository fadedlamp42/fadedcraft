// where a mod runs: both sides, server only or clients only. choosing commits
// a new revision with the placement, the way pinning a version does. the
// server-only suggestions move many at once into one revision and test it

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import { requests } from '../storybook/mockApi'
import { c2me } from '../storybook/fixtures'
import PlacementPicker from './PlacementPicker'
import ServerOnlySuggestions from './ServerOnlySuggestions'
import { atPhoneSize, expectPhoneFriendly } from '../storybook/phone'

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

const suggestions = {
  revision: 22,
  candidates: [
    { project_id: 'nVxObSbX', slug: 'chunky', title: 'Chunky', label: 'server only' as const, why: 'its author says it does nothing on players\' computers' },
    { project_id: 'ZVzW5oNS', slug: 'yungs-better-dungeons', title: "YUNG's Better Dungeons", label: 'optional on clients' as const, why: 'its author says players do not need it; it only does work on the server' },
    { project_id: 'fPetb5Kh', slug: 'lootr', title: 'Lootr', label: 'optional on clients' as const, why: 'its author says players do not need it; it only does work on the server' },
  ],
}

export const SuggestionsBecomeOneTestedRevision = meta.story({
  parameters: {
    api: {
      '/api/packs/p1/revisions/22/server-only': suggestions,
      'POST /api/packs/p1/revisions/23/verify': { started: true, server_id: 'v23' },
      'POST /api/packs/p1/revisions': { committed: true, revision: 23, proposal: { message: 'server only' } },
    },
  },
  render: () => <ServerOnlySuggestions packId="p1" revision={22} onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByText("3 mods could stay off players' computers"))
    // Lootr's chests are something players see: untick it and keep it on both sides
    await userEvent.click(within(canvas.getByTestId('server-only-lootr')).getByRole('checkbox'))
    const apply = canvas.getByTestId('server-only-apply')
    await expect(apply).toHaveTextContent('Make r23 with 2 server only and test it')
    await userEvent.click(apply)
    await waitFor(() => expect(requests.some((request) => request.path === '/api/packs/p1/revisions/23/verify')).toBe(true))
    const commit = requests.find((request) => request.path === '/api/packs/p1/revisions')?.body as { placements: Record<string, string>; message: string }
    await expect(commit.placements).toEqual({ nVxObSbX: 'server_only', ZVzW5oNS: 'server_only' })
    await expect(commit.message).toContain('the client check proves it')
    // tested exactly as changed: no autofix
    await expect(requests.find((request) => request.path.endsWith('/23/verify'))?.body).toEqual({ autofix: false })
  },
})

export const NoSuggestionsNoPanel = meta.story({
  parameters: { api: { '/api/packs/p1/revisions/22/server-only': { revision: 22, candidates: [] } } },
  render: () => <ServerOnlySuggestions packId="p1" revision={22} onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    await waitFor(() => expect(requests.some((request) => request.path.endsWith('/server-only'))).toBe(true))
    await expect(within(canvasElement).queryByTestId('server-only')).toBeNull()
  },
})

export const SuggestionsOnAPhone = meta.story({
  globals: atPhoneSize,
  parameters: { api: { '/api/packs/p1/revisions/22/server-only': suggestions } },
  render: () => <ServerOnlySuggestions packId="p1" revision={22} onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    await userEvent.click(await within(canvasElement).findByTestId('server-only-toggle'))
    await expectPhoneFriendly()
  },
})
