// Fade, the ghost: every pose (for art direction), his particles, the corner
// greeting, the chat with a proposal card, the tired state, and the ai switch

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../../.storybook/preview'
import Settings from '../../pages/Settings'
import { requests } from '../../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../../storybook/phone'
import type { FadeStatus, FadeTurn } from '../../fadeApi'
import FadeChat from './FadeChat'
import FadeCorner from './FadeCorner'
import FadeGhost, { nextParticleKind } from './FadeGhost'
import { poses, type Pose } from './sprite'

const meta = preview.meta({ title: 'Fade' })

const awake: FadeStatus = { enabled: true, switch: true, has_key: true, model: 'deepseek-flash', spent_today_usd: 0.0123, daily_cap_usd: 1 }
const switchedOff: FadeStatus = { ...awake, enabled: false, switch: false }

const proposing: FadeTurn = {
  conversation_id: 'c1',
  reply: 'Ooh, more creatures! **Alex\'s Mobs** fits your pack. Tap Apply if you like it.',
  mood: 'ok',
  cards: [{ kind: 'pack_change', pack_id: 'p2', reason: 'Adds lots of friendly and spooky animals', edit: { add: ['alexs-mobs'], remove: [], message: 'Fade: more creatures' }, added: ["Alex's Mobs", 'Citadel'], removed: [] }],
  spent_today_usd: 0.004,
}

export const EveryPose = meta.story({
  render: () => (
    <div className="flex flex-wrap items-end gap-8">
      {(Object.keys(poses) as Pose[]).map((pose) => (
        <div key={pose} className="flex flex-col items-center gap-2 text-xs text-zinc-400">
          <FadeGhost pose={pose} pixel={6} particles={false} />
          {pose}
        </div>
      ))}
    </div>
  ),
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getAllByTestId('fade-ghost')).toHaveLength(Object.keys(poses).length)
  },
})

export const GhostlyParticlesWithTheOdd42 = meta.story({
  render: () => (
    <div className="pt-16">
      <FadeGhost pixel={6} />
    </div>
  ),
  play: async ({ canvasElement }) => {
    await expect(nextParticleKind(0.01)).toBe('four')
    await expect(nextParticleKind(0.1)).toBe('two')
    await expect(nextParticleKind(0.5)).toBe('wisp')
    await waitFor(() => expect(canvasElement.querySelectorAll('[data-particle]').length).toBeGreaterThan(0), { timeout: 4000 })
  },
})

export const TapHimAndHeWaves = meta.story({
  parameters: { api: { '/api/fade': awake } },
  render: () => <FadeCorner />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('fade'))
    await expect(canvas.getByTestId('fade-bubble')).toHaveTextContent('I can help!')
    await waitFor(() => expect(canvas.getByTestId('fade-ghost').dataset.pose).toMatch(/wave/), { timeout: 1000 })
    await expect(await canvas.findByTestId('fade-chat', {}, { timeout: 3000 })).toBeInTheDocument()
  },
})

export const OffMeansGone = meta.story({
  parameters: { api: { '/api/fade': switchedOff } },
  render: () => <FadeCorner />,
  play: async ({ canvasElement }) => {
    await new Promise((resolve) => setTimeout(resolve, 300))
    await expect(within(canvasElement).queryByTestId('fade')).toBeNull()
  },
})

export const HeProposesYouApply = meta.story({
  parameters: { api: { 'POST /api/fade/chat': proposing, 'POST /api/packs/p2/revisions': { committed: true, revision: 8, proposal: {} } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'more creatures please')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await expect(await canvas.findByText(/fits your pack/)).toBeInTheDocument()
    // markdown renders: the bold is a <strong>, never literal asterisks
    await expect(canvas.getByText("Alex's Mobs", { selector: 'strong' })).toBeInTheDocument()
    const card = canvas.getByTestId('fade-card-pack_change')
    await expect(card).toHaveTextContent("+ Alex's Mobs, Citadel")
    // nothing was committed yet: proposing never writes
    await expect(requests.some((request) => request.path === '/api/packs/p2/revisions')).toBe(false)
    await userEvent.click(within(card).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/packs/p2/revisions')?.body).toEqual({ add: ['alexs-mobs'], remove: [], message: 'Fade: more creatures' }))
    await expect(await within(card).findByText('Applied.')).toBeInTheDocument()
  },
})

export const TiredAfterTheDailyCap = meta.story({
  parameters: { api: { 'POST /api/fade/chat': { ...proposing, mood: 'tired', cards: [], reply: "I'm out of energy for today... I'll be floating around again tomorrow!" } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'hi')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await expect(await canvas.findByText(/out of energy/)).toBeInTheDocument()
    await waitFor(() => expect(canvas.getAllByTestId('fade-ghost')[0].dataset.pose).toBe('sad'))
  },
})

export const ChatOnAPhone = meta.story({
  globals: atPhoneSize,
  parameters: { api: { 'POST /api/fade/chat': proposing } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'more creatures please')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await canvas.findByTestId('fade-card-pack_change')
    await expectPhoneFriendly()
  },
})

export const TheAiSwitch = meta.story({
  parameters: { api: { '/api/fade': awake, 'PUT /api/fade': switchedOff } },
  render: () => <Settings />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('ai-spend')).toHaveTextContent('$0.0123 spent today of the $1.00 daily cap')
    const toggle = canvas.getByTestId('ai-switch')
    await expect(toggle).toHaveAttribute('aria-checked', 'true')
    await userEvent.click(toggle)
    await waitFor(() => expect(requests.find((request) => request.method === 'PUT' && request.path === '/api/fade')?.body).toEqual({ enabled: false }))
    await waitFor(() => expect(toggle).toHaveAttribute('aria-checked', 'false'))
  },
})
