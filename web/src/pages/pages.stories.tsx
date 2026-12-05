// whole pages against fixture data, so a layout or wiring change shows up here
// before it reaches a person: home, packs, a broken pack's verdict, a server's
// tabs, and a mod's in-app page

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import ModDrawer from '../components/ModDrawer'
import { agedGraph, agedRevision, agedServer, agedServerSeen, brokenRevision, clientFailedRevision, clientJoinedRevision, crashedServer, missingTexturesRevision, onlineServer, pack, projectPage, settings, targets, verifiedPack } from '../storybook/fixtures'
import { requests } from '../storybook/mockApi'
import Home from './Home'
import PackDetail from './PackDetail'
import Packs from './Packs'
import ServerDetail from './ServerDetail'
import Servers from './Servers'

const meta = preview.meta({ title: 'Pages' })

const everything = {
  '/api/packs': [verifiedPack, pack],
  '/api/servers': [onlineServer, crashedServer],
  '/api/meta/targets': targets,
  '/api/packs/p2': { pack: { ...verifiedPack, latest_revision: 6 }, revisions: [] },
}

export const HomePage = meta.story({
  parameters: { api: everything },
  render: () => <Home />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByText('Cozy Survival')).toBeInTheDocument()
    await expect(canvas.getByTestId('glossary')).toHaveTextContent('Mod loader')
  },
})

export const PacksPage = meta.story({
  parameters: { api: everything },
  render: () => <Packs />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('new-pack'))
    await expect(await canvas.findByTestId('new-pack-form')).toBeInTheDocument()
    await expect(canvas.getByTestId('create-pack')).toBeDisabled()
  },
})

export const BrokenPackWithTestedOptions = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/p1' },
    api: {
      ...everything,
      '/api/packs/p1/revisions/4/fix': { revision: 5, message: 'fix: remove Create Crafts & Additions (from r4)' },
      '/api/packs/p1/revisions/4': brokenRevision,
      '/api/packs/p1': { pack, revisions: [pack.latest] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('verification')).toHaveTextContent('r4 does not boot')
    await expect(canvas.getByTestId('tested-options')).toHaveTextContent('the pack without Create Crafts & Additions')
    // a broken verdict lists what autofix tried, never "repaired"
    await expect(canvas.getByTestId('repairs')).toHaveTextContent('What autofix tried')
    await userEvent.click(canvas.getByTestId('approve-option'))
    await waitFor(() => expect(requests.some((request) => request.method === 'POST' && request.path === '/api/packs/p1/revisions/4/fix')).toBe(true))
    const posted = requests.find((request) => request.path === '/api/packs/p1/revisions/4/fix')
    await expect(posted?.body).toEqual({ action: { kind: 'remove_mod', project_id: 'id-createaddition', title: 'Create Crafts & Additions' } })
  },
})

const summary = (revision: typeof clientFailedRevision) => ({ number: revision.number, message: revision.message, created_at: revision.created_at, game_version: '1.20.1', loader: 'fabric' as const, mod_count: 259, verification: revision.verification })

export const ClientHalfFails = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/p2' },
    api: {
      ...everything,
      '/api/packs/p2/revisions/6': clientFailedRevision,
      '/api/packs/p2': { pack: { ...verifiedPack, latest_revision: 6, latest: summary(clientFailedRevision) }, revisions: [summary(clientFailedRevision)] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    // the server half passed, and the panel still says the client could not play
    await expect(await canvas.findByTestId('verification')).toHaveTextContent('r6 boots')
    await expect(canvas.getByTestId('client-check')).toHaveTextContent('could not play')
    await expect(canvas.getByTestId('client-check')).toHaveTextContent('partyaddon.mixins.json')
    await expect(canvas.getAllByTestId('client-badge')[0]).toHaveTextContent('client fails')
  },
})

export const BothHalvesPass = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/p2' },
    api: {
      ...everything,
      '/api/packs/p2/revisions/7': clientJoinedRevision,
      '/api/packs/p2': { pack: { ...verifiedPack, latest_revision: 7, latest: summary(clientJoinedRevision) }, revisions: [summary(clientJoinedRevision), summary(clientFailedRevision)] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('client-check')).toHaveTextContent('joined and stayed in')
    await expect(canvas.getByTestId('client-check')).toHaveTextContent('loader 0.19.5')
    await expect(canvas.getByTestId('client-check')).toHaveTextContent('joined in 96s')
  },
})

export const ClientJoinsWithMissingTextures = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/p2' },
    api: {
      ...everything,
      '/api/packs/p2/revisions/8': missingTexturesRevision,
      '/api/packs/p2': { pack: { ...verifiedPack, latest_revision: 8, latest: summary(missingTexturesRevision) }, revisions: [summary(missingTexturesRevision)] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    // it joined, and the checkerboard menu is still called out by name
    await expect(await canvas.findByTestId('client-check')).toHaveTextContent('joined and stayed in')
    await expect(canvas.getByTestId('missing-textures')).toHaveTextContent('Missing textures (5)')
    await expect(canvas.getByTestId('missing-textures')).toHaveTextContent('aged (5)')
    await expect(canvas.getByTestId('missing-models')).toHaveTextContent('smallships (1)')
    await expect(canvas.getAllByTestId('client-badge')[0]).toHaveTextContent('5 missing textures')
  },
})

const agedPack = { ...verifiedPack, id: 'a1', name: 'Aged', latest_revision: 14, latest: { number: 14, message: agedRevision.message, created_at: agedRevision.created_at, game_version: '1.20.1', loader: 'fabric' as const, mod_count: 4, verification: null } }

export const DependenciesTabRemovesWhatNeedsIt = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/a1' },
    api: {
      ...everything,
      '/api/packs/a1/revisions/14/dependencies': agedGraph,
      '/api/packs/a1/revisions/14': agedRevision,
      'POST /api/packs/a1/revisions': { committed: true, revision: 15, proposal: { message: 'remove LevelZ, LevelZ Addon', kept: [] } },
      '/api/packs/a1': { pack: agedPack, revisions: [agedPack.latest] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    // the mods list says jobsaddon is off
    await expect(await canvas.findByTestId('off-jobsaddon')).toHaveTextContent('switched off')
    await userEvent.click(canvas.getByTestId('tab-dependencies'))
    const levelz = await canvas.findByTestId('dependency-id-levelz')
    await expect(levelz).toHaveTextContent('needed by LevelZ Addon')
    // a switched-off mod is shown, and marked as not counting
    await expect(canvas.getByTestId('dependency-id-jobsaddon')).toHaveTextContent('what it needs does not count')
    await userEvent.click(canvas.getByTestId('remove-with-dependents-id-levelz'))
    const confirm = await canvas.findByTestId('removal-confirm')
    await expect(confirm).toHaveTextContent('Remove LevelZ and what needs it?')
    await expect(confirm).toHaveTextContent('LevelZ Addon')
    await userEvent.click(canvas.getByTestId('confirm-removal'))
    await waitFor(() => expect(requests.some((request) => request.method === 'POST' && request.path === '/api/packs/a1/revisions')).toBe(true))
    const posted = requests.find((request) => request.method === 'POST' && request.path === '/api/packs/a1/revisions')
    await expect(posted?.body).toEqual({ remove: ['id-levelz'], remove_dependents: true, remove_exclusive_dependencies: false })
  },
})

export const RenameAPack = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/a1' },
    api: {
      ...everything,
      '/api/packs/a1/revisions/14': agedRevision,
      'PATCH /api/packs/a1': { ...agedPack, name: 'Aged (ours)' },
      '/api/packs/a1': { pack: agedPack, revisions: [agedPack.latest] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('pack-name')).toHaveTextContent('Aged')
    // the tab says which pack and which revision
    await waitFor(() => expect(document.title).toBe('Aged r14 - fadedcraft'))
    await userEvent.click(canvas.getByTestId('rename-pack'))
    const input = canvas.getByTestId('pack-name-input')
    await userEvent.clear(input)
    await userEvent.type(input, 'Aged (ours){Enter}')
    await waitFor(() => expect(requests.some((request) => request.method === 'PATCH' && request.path === '/api/packs/a1')).toBe(true))
    const sent = requests.find((request) => request.method === 'PATCH' && request.path === '/api/packs/a1')
    await expect(sent?.body).toEqual({ name: 'Aged (ours)' })
    await expect(await within(document.body).findByText('Renamed to Aged (ours)')).toBeInTheDocument()
  },
})

export const RemovalThatCannotHappenSaysWhy = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/a1' },
    api: {
      ...everything,
      '/api/packs/a1/revisions/14': agedRevision,
      'POST /api/packs/a1/revisions': { committed: false, reason: 'LevelZ stays: LevelZ Addon needs it', proposal: { message: 'no changes', kept: [] } },
      '/api/packs/a1': { pack: agedPack, revisions: [agedPack.latest] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('remove-levelz'))
    // the toast names the mod that needs it, never a bare "Nothing removed"
    await expect(await within(document.body).findByText(/LevelZ stays: LevelZ Addon needs it/)).toBeInTheDocument()
  },
})

export const CrashedServer = meta.story({
  parameters: {
    route: { path: '/servers/:id', entry: '/servers/s1' },
    api: { ...everything, '/api/servers/s1/logs': { lines: ['[main/ERROR]: Incompatible mods found!'] }, '/api/servers/s1': crashedServer },
  },
  render: () => <ServerDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('phase')).toHaveTextContent('crashed')
    await expect(canvas.getByTestId('repairs')).toHaveTextContent('install Balm')
    await expect(canvas.getByTestId('diagnosis-incompatible_mods')).toBeInTheDocument()
    await expect(canvas.getAllByTestId('join-address')).toHaveLength(2)
  },
})

export const WarningAlreadyNewestCanBeMarkedSeen = meta.story({
  parameters: {
    route: { path: '/servers/:id', entry: '/servers/s3' },
    api: { ...everything, '/api/servers/s3/logs': { lines: [] }, '/api/servers/s3': agedServer, 'PUT /api/packs/a1/seen-warnings': { seen: true } },
  },
  render: () => <ServerDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const warning = await canvas.findByTestId('diagnosis-mixin_skipped')
    // the newest build is already pinned: no "Update" button, and the card says why
    await expect(warning).toHaveTextContent('nothing to update to')
    await expect(canvas.queryByTestId('fix-update_mod')).toBeNull()
    await userEvent.click(canvas.getByTestId('seen-mixin_skipped'))
    await waitFor(() => expect(requests.some((request) => request.method === 'PUT' && request.path === '/api/packs/a1/seen-warnings/mixin_skipped%3A6b1f0c2a9e44')).toBe(true))
  },
})

export const SeenWarningIsFoldedAway = meta.story({
  parameters: {
    route: { path: '/servers/:id', entry: '/servers/s3' },
    api: { ...everything, '/api/servers/s3/logs': { lines: [] }, '/api/servers/s3': agedServerSeen },
  },
  render: () => <ServerDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('seen-warnings')).toHaveTextContent('1 warning you marked as seen')
    await expect(canvas.queryByTestId('diagnosis-mixin_skipped')).toBeNull()
    await userEvent.click(canvas.getByTestId('seen-warnings'))
    await expect(await canvas.findByTestId('diagnosis-mixin_skipped')).toHaveTextContent('Show it again')
  },
})

export const RunningServerSettings = meta.story({
  parameters: {
    route: { path: '/servers/:id', entry: '/servers/s2' },
    api: {
      ...everything,
      '/api/servers/s2/logs': { lines: ['[Server thread/INFO]: Done (2.907s)!'] },
      '/api/servers/s2/settings': settings,
      '/api/servers/s2': onlineServer,
    },
  },
  render: () => <ServerDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('scheduled')).toHaveTextContent('Restarting in')
    await userEvent.click(canvas.getByTestId('server-tab-settings'))
    const viewDistance = await canvas.findByTestId('property-view-distance')
    await userEvent.clear(viewDistance)
    await userEvent.type(viewDistance, '99')
    await expect(canvas.getByTestId('save-settings')).toBeDisabled()
    await expect(canvas.getByText(/View distance must be between 3 and 32/)).toBeInTheDocument()
    await userEvent.clear(viewDistance)
    await userEvent.type(viewDistance, '8')
    await expect(canvas.getByTestId('save-settings')).toBeEnabled()
    // a seed only matters for a new world, and this world exists
    await expect(canvas.getByTestId('property-level-seed')).toBeDisabled()
    await expect(canvas.getByTestId('setting-sleep')).toHaveDisplayValue('after 30 minutes with nobody on')
  },
})

const sleepingServer = { ...crashedServer, status: { ...crashedServer.status, phase: 'sleeping' as const, reason: null, error_lines: [], repairs: [] }, diagnoses: [] }

export const SleepingServerWakesOnATap = meta.story({
  parameters: {
    route: { path: '/servers/:id', entry: '/servers/s1' },
    api: { ...everything, '/api/servers/s1/logs': { lines: ['[fadedcraft] nobody on for 30 minutes: going to sleep to free its memory; joining wakes it'] }, 'POST /api/servers/s1/start': {}, '/api/servers/s1': sleepingServer },
  },
  render: () => <ServerDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('phase')).toHaveTextContent('sleeping')
    const wake = canvas.getByTestId('start')
    await expect(wake).toHaveTextContent('Wake now')
    await userEvent.click(wake)
    await waitFor(() => expect(requests.some((request) => request.method === 'POST' && request.path === '/api/servers/s1/start')).toBe(true))
  },
})

export const ServersPage = meta.story({ parameters: { api: everything }, render: () => <Servers /> })

export const ModPageInTheApp = meta.story({
  parameters: {
    route: { path: '*', entry: '/discover?mod=waystones' },
    api: { ...everything, '/api/mods/waystones/page': projectPage, '/api/mods/LOpKHB2A/fit': { fits: true, already: false, brings: ['Balm'] } },
  },
  render: () => <ModDrawer />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('drawer-title')).toHaveTextContent('Waystones')
    const body = canvas.getByTestId('mod-body')
    // a link to another modrinth mod stays in the app
    await expect(within(body).getByText('Balm').getAttribute('href')).toBe('?mod=balm')
    await expect(body).toHaveTextContent('centered html survives sanitizing')
  },
})
