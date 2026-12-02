// every page inside the real app frame at phone size. fadedcraft is phone first:
// each story fails if anything runs past the right edge or a button is too small
// for a thumb. the desktop story proves the sidebar still comes back.

import type { ReactNode } from 'react'
import { expect, userEvent, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import ModDrawer from '../components/ModDrawer'
import Shell from '../components/Shell'
import { brokenRevision, crashedServer, onlineServer, pack, projectPage, settings, targets, verifiedPack } from '../storybook/fixtures'
import { atDesktopSize, atPhoneSize, atSmallPhoneSize, expectPhoneFriendly } from '../storybook/phone'
import Discover from './Discover'
import Home from './Home'
import PackDetail from './PackDetail'
import Packs from './Packs'
import ServerDetail from './ServerDetail'
import Servers from './Servers'

const meta = preview.meta({ title: 'Phone', parameters: { bare: true }, globals: atPhoneSize })

const everything = {
  '/api/packs': [verifiedPack, pack],
  '/api/servers': [onlineServer, crashedServer],
  '/api/meta/targets': targets,
  '/api/packs/p2': { pack: { ...verifiedPack, latest_revision: 6 }, revisions: [] },
  '/api/meta/categories': [],
  '/api/meta/game-versions': [],
  '/api/mods/search': { hits: [], total_hits: 0 },
}

const framed = (page: ReactNode) => (
  <Shell packCount={2} serverCount={2} onlineCount={1}>
    {page}
    <ModDrawer />
  </Shell>
)

export const HomeOnAPhone = meta.story({
  parameters: { api: everything },
  render: () => framed(<Home />),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await canvas.findByText('Cozy Survival')
    await expect(canvas.getByTestId('tabbar')).toBeVisible()
    await expect(canvas.getByTestId('sidebar')).not.toBeVisible()
    await expectPhoneFriendly()
  },
})

export const HomeOnASmallPhone = meta.story({
  globals: atSmallPhoneSize,
  parameters: { api: everything },
  render: () => framed(<Home />),
  play: async ({ canvasElement }) => {
    await within(canvasElement).findByText('Cozy Survival')
    await expectPhoneFriendly()
  },
})

export const DiscoverOnAPhone = meta.story({
  parameters: { api: everything, route: { path: '*', entry: '/discover' } },
  render: () => framed(<Discover />),
  play: async () => {
    await new Promise((resolve) => setTimeout(resolve, 300))
    await expectPhoneFriendly()
  },
})

export const PacksOnAPhone = meta.story({
  parameters: { api: everything },
  render: () => framed(<Packs />),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('new-pack'))
    await canvas.findByTestId('new-pack-form')
    await expectPhoneFriendly()
  },
})

export const BrokenPackOnAPhone = meta.story({
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/p1' },
    api: { ...everything, '/api/packs/p1/revisions/4': brokenRevision, '/api/packs/p1': { pack, revisions: [pack.latest] } },
  },
  render: () => framed(<PackDetail />),
  play: async ({ canvasElement }) => {
    await within(canvasElement).findByTestId('verification')
    await expectPhoneFriendly()
  },
})

export const ServersOnAPhone = meta.story({
  parameters: { api: everything },
  render: () => framed(<Servers />),
  play: async ({ canvasElement }) => {
    await within(canvasElement).findAllByText(/Cozy Survival/)
    await expectPhoneFriendly()
  },
})

export const CrashedServerOnAPhone = meta.story({
  parameters: {
    route: { path: '/servers/:id', entry: '/servers/s1' },
    api: { ...everything, '/api/servers/s1/logs': { lines: ['[main/ERROR]: Incompatible mods found!'] }, '/api/servers/s1': crashedServer },
  },
  render: () => framed(<ServerDetail />),
  play: async ({ canvasElement }) => {
    await within(canvasElement).findByTestId('phase')
    await expectPhoneFriendly()
  },
})

export const ServerSettingsOnAPhone = meta.story({
  parameters: {
    route: { path: '/servers/:id', entry: '/servers/s2' },
    api: {
      ...everything,
      '/api/servers/s2/logs': { lines: ['[Server thread/INFO]: Done (2.907s)!'] },
      '/api/servers/s2/settings': settings,
      '/api/servers/s2': onlineServer,
    },
  },
  render: () => framed(<ServerDetail />),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('server-tab-settings'))
    await canvas.findByTestId('property-view-distance')
    await expectPhoneFriendly()
  },
})

export const ModPageOnAPhone = meta.story({
  parameters: {
    route: { path: '*', entry: '/discover?mod=waystones' },
    api: { ...everything, '/api/mods/waystones/page': projectPage, '/api/mods/LOpKHB2A/fit': { fits: true, already: false, brings: ['Balm'] } },
  },
  render: () => framed(<Discover />),
  play: async ({ canvasElement }) => {
    await within(canvasElement).findByTestId('drawer-title')
    await expectPhoneFriendly()
  },
})

export const DesktopKeepsTheSidebar = meta.story({
  globals: atDesktopSize,
  parameters: { api: everything },
  render: () => framed(<Home />),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await canvas.findByText('Cozy Survival')
    await expect(canvas.getByTestId('sidebar')).toBeVisible()
    await expect(canvas.getByTestId('tabbar')).not.toBeVisible()
  },
})
