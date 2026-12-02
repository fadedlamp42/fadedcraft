// what a pack changes (rule changers first) and building packs from bundles:
// using one goes through an ordinary revision, and a pack can turn some of its
// own mods into a new reusable bundle

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import type { Bundle, PackSummary } from '../bundlesApi'
import { brokenRevision } from '../storybook/fixtures'
import { requests } from '../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../storybook/phone'
import PackBundles from './PackBundles'
import PackSummaryView from './PackSummary'

const meta = preview.meta({ title: 'Packs/Summary and bundles' })

const summary: PackSummary = {
  rule_changers: [{ project_id: 'tan', title: 'Tough As Nails', summary: 'Adds thirst and temperature, and starts you at three hearts', icon_url: null, required_by: null }],
  topics: [
    { key: 'survival', title: 'Health, hunger and survival', mods: [{ project_id: 'tan', title: 'Tough As Nails', summary: 'Adds thirst and temperature, and starts you at three hearts', icon_url: null, required_by: null }] },
    { key: 'mobs', title: 'Creatures', mods: [{ project_id: 'am', title: "Alex's Mobs", summary: 'Lots of new animals', icon_url: null, required_by: null }] },
  ],
}

const always: Bundle = { id: 'b1', name: 'Always', description: '', created_at: '2026-12-02T09:00:00Z', mods: [{ project_id: 'sodium', title: 'Sodium', icon_url: null }, { project_id: 'mouse', title: 'Mouse Tweaks', icon_url: null }] }
const home: Bundle = { ...always, id: 'b2', name: 'Home', mods: [{ project_id: 'farmers', title: "Farmer's Delight", icon_url: null }] }

export const RuleChangersComeFirst = meta.story({
  parameters: { api: { '/api/packs/p1/revisions/4/summary': summary } },
  render: () => <PackSummaryView packId="p1" revision={4} openMod={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('rule-changers')).toHaveTextContent('three hearts')
    await expect(canvas.getByTestId('topic-mobs')).toHaveTextContent("Alex's Mobs")
  },
})

export const UseABundle = meta.story({
  parameters: {
    api: {
      '/api/bundles': [always, home],
      'GET /api/packs/p1/bundles': [{ bundle: always, excluded: [], missing: [] }],
      'POST /api/packs/p1/bundles': [{ bundle: always, excluded: [], missing: [] }, { bundle: home, excluded: [], missing: [] }],
      'POST /api/packs/p1/revisions': { committed: true, revision: 5, proposal: { resolution: { unavailable: [], conflicts: [] } } },
    },
  },
  render: () => <PackBundles packId="p1" lockfile={brokenRevision.lockfile} editable onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('bundle-Always')).toHaveTextContent('Sodium, Mouse Tweaks')
    await userEvent.selectOptions(await canvas.findByTestId('bundle-choice'), 'b2')
    await userEvent.click(canvas.getByTestId('use-bundle'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs/p1/revisions')?.body).toEqual({ add: ['farmers'], message: 'bundle Home' }))
    // the bundle is remembered only after its mods landed in a revision
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs/p1/bundles')?.body).toEqual({ bundle_id: 'b2', excluded: [] }))
  },
})

export const MakeABundleFromThisPack = meta.story({
  globals: atPhoneSize,
  parameters: { api: { '/api/bundles': [], 'GET /api/packs/p1/bundles': [], 'POST /api/bundles': { ...home, name: 'Tech', id: 'b3' }, 'POST /api/packs/p1/bundles': [] } },
  render: () => <PackBundles packId="p1" lockfile={brokenRevision.lockfile} editable onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('make-bundle'))
    await userEvent.type(canvas.getByTestId('bundle-name'), 'Tech')
    await userEvent.click(within(canvas.getByTestId('bundle-form')).getAllByRole('checkbox')[0])
    await expectPhoneFriendly()
    await userEvent.click(canvas.getByTestId('save-bundle'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/bundles')?.body).toMatchObject({ name: 'Tech' }))
  },
})
