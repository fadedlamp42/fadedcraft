// what a pack changes (rule changers first) and building packs from bundles:
// using one goes through an ordinary revision, and a pack can turn some of its
// own mods into a new reusable bundle

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import type { Bundle, PackSummary } from '../bundlesApi'
import { brokenRevision } from '../storybook/fixtures'
import { requests } from '../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../storybook/phone'
import BundleDetail from '../pages/BundleDetail'
import Bundles from '../pages/Bundles'
import Shell from './Shell'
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

const always: Bundle = { id: 'b1', name: 'Always', description: '', created_at: '2026-12-02T09:00:00Z', mods: [{ project_id: 'sodium', title: 'Sodium', icon_url: null }, { project_id: 'mouse', title: 'Mouse Tweaks', icon_url: null }], used_by: [{ pack_id: 'p1', name: 'Aged' }] }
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
      'POST /api/packs/p1/revisions': { committed: true, revision: 5, proposal: { resolution: { unavailable: [{ project_id: 'farmers', title: "Farmer's Delight", required_by: null, reason: 'no file for forge 1.20.1' }], conflicts: [] } } },
    },
  },
  render: () => <PackBundles packId="p1" lockfile={brokenRevision.lockfile} editable onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('bundle-Always')).toHaveTextContent('Sodium, Mouse Tweaks')
    await userEvent.selectOptions(await canvas.findByTestId('bundle-choice'), 'b2')
    await userEvent.click(canvas.getByTestId('use-bundle'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs/p1/revisions')?.body).toEqual({ add: ['farmers'], message: 'bundle Home', allow_partial: true }))
    // the bundle is remembered only after its mods landed, with mods that have no file for this pack remembered as left out
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs/p1/bundles')?.body).toEqual({ bundle_id: 'b2', excluded: ['farmers'] }))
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

export const BundlesInTheSidebar = meta.story({
  parameters: { bare: true, api: { '/api/bundles': [always, home] }, route: { path: '*', entry: '/bundles' } },
  render: () => (
    <Shell onlineCount={0} bundleCount={2}>
      <Bundles />
    </Shell>
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('bundle-card-Always')).toHaveTextContent('in 1 pack')
    await expect(within(canvas.getByTestId('sidebar')).getByText('Bundles').closest('a')).toHaveAttribute('aria-current', 'page')
  },
})

export const BundlesOnAPhone = meta.story({
  globals: atPhoneSize,
  parameters: { bare: true, api: { '/api/bundles': [always, home] }, route: { path: '*', entry: '/bundles' } },
  render: () => (
    <Shell onlineCount={0} bundleCount={2}>
      <Bundles />
    </Shell>
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await canvas.findByTestId('bundle-card-Always')
    await expect(canvas.getByTestId('tab-bundles')).toBeVisible()
    await expectPhoneFriendly()
  },
})

export const ABundlesOwnPage = meta.story({
  parameters: {
    route: { path: '/bundles/:id', entry: '/bundles/b1' },
    api: {
      'GET /api/bundles/b1': always,
      'PUT /api/bundles/b1': { ...always, mods: [...always.mods, { project_id: 'ipn', title: 'Inventory Profiles Next', icon_url: null }] },
      '/api/mods/search': { hits: [{ project_id: 'ipn', slug: 'inventory-profiles-next', title: 'Inventory Profiles Next', description: 'Sorting', icon_url: null, author: 'a', downloads: 1, follows: 1, categories: [], client_side: 'required', server_side: 'optional', project_type: 'mod', date_modified: '', versions: [] }], offset: 0, limit: 8, total_hits: 1 },
    },
  },
  render: () => <BundleDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('used-by')).toHaveTextContent('Used by Aged')
    await userEvent.type(canvas.getByTestId('bundle-search'), 'inventory{enter}')
    await userEvent.click(await canvas.findByTestId('add-inventory-profiles-next'))
    await waitFor(() => expect(requests.find((request) => request.method === 'PUT' && request.path === '/api/bundles/b1')?.body).toEqual({ name: 'Always', description: '', project_ids: ['sodium', 'mouse', 'ipn'] }))
    await expect(await canvas.findByText('Inventory Profiles Next', { selector: 'button' })).toBeInTheDocument()
  },
})
