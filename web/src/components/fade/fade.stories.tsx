// Fade, the ghost: every pose (for art direction), his particles, the corner
// greeting, the chat with a proposal card, the tired state, and the ai switch

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../../.storybook/preview'
import Settings from '../../pages/Settings'
import { requests } from '../../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../../storybook/phone'
import type { FadeStatus, FadeTurn } from '../../fadeApi'
import { isAllowedClick, isAllowedPath, screenSnapshot } from '../../fadeDrive'
import FadeChat, { enterSends, faceFor } from './FadeChat'
import { revealTiming } from './SpookyReply'
import FadeCorner from './FadeCorner'
import FadeGhost, { nextParticleKind } from './FadeGhost'
import { poses, type Pose } from './sprite'

const meta = preview.meta({ title: 'Fade' })

/** a new reply appears word by word; a tap shows it whole, so its text can be read as one string */
async function finishReveal(canvas: ReturnType<typeof within>) {
  await userEvent.click(await canvas.findByTestId('spooky-reply'))
}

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
    await finishReveal(canvas)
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

export const ShiftEnterStartsANewLine = meta.story({
  parameters: { api: { 'POST /api/fade/chat': { ...proposing, cards: [], reply: 'Two questions, got it!' } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    const input = canvas.getByTestId('fade-input') as HTMLTextAreaElement
    await userEvent.type(input, 'first line{Shift>}{Enter}{/Shift}second line')
    await expect(input.value).toBe('first line\nsecond line')
    await expect(requests.some((request) => request.path === '/api/fade/chat')).toBe(false)
    // plain Enter sends, newline and all
    await userEvent.type(input, '{Enter}')
    await waitFor(() => expect(requests.some((request) => request.path === '/api/fade/chat')).toBe(true))
    const sent = requests.find((request) => request.path === '/api/fade/chat')?.body as { message: string }
    await expect(sent.message).toBe('first line\nsecond line')
    await finishReveal(canvas)
    await expect(await canvas.findByText('Two questions, got it!')).toBeInTheDocument()
    // his reply can be copied
    await expect(canvas.getAllByTestId('fade-copy').length).toBeGreaterThan(0)
    // on a phone the return key adds a line; the send button sends
    await expect(enterSends({ key: 'Enter', shiftKey: false }, true)).toBe(false)
    await expect(enterSends({ key: 'Enter', shiftKey: false, isComposing: true }, false)).toBe(false)
  },
})

export const ANewReplyAppearsWordByWord = meta.story({
  parameters: { api: { 'POST /api/fade/chat': proposing } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'more creatures please')
    await userEvent.click(canvas.getByTestId('fade-send'))
    const reply = await canvas.findByTestId('spooky-reply')
    const words = Array.from(reply.querySelectorAll<HTMLElement>('.spooky-word'))
    await expect(words.map((word) => word.textContent).join(' ')).toBe("Ooh, more creatures! Alex's Mobs fits your pack. Tap Apply if you like it.")
    // each word starts a little after the one before, with the keyframe that blurs and wobbles it in
    const delays = words.map((word) => parseInt(word.style.getPropertyValue('--spooky-delay')))
    await expect(delays[0]).toBe(0)
    await expect(delays.every((delay, index) => index === 0 || delay > delays[index - 1])).toBe(true)
    await expect(getComputedStyle(words[3]).animationName).toBe('spooky-in')
    // bold stays bold, its words animating inside it
    await expect(reply.querySelector('strong .spooky-word')).not.toBeNull()
    // the proposal card waits until the words have appeared
    const card = canvas.getByTestId('fade-card-pack_change').closest('.spooky-card') as HTMLElement
    await expect(parseInt(card.style.animationDelay)).toBeGreaterThan(delays[delays.length - 1])
    // a tap shows it all at once
    await userEvent.click(reply)
    await expect(canvas.queryByTestId('spooky-reply')).toBeNull()
    await expect(canvasElement.querySelectorAll('.spooky-word')).toHaveLength(0)
  },
})

export const AReopenedChatDoesNotReplay = meta.story({
  parameters: { api: { '/api/fade/conversations/c1': { messages: [{ role: 'user', content: 'hi' }, { role: 'assistant', content: 'Boo! Hello again.' }] } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.setItem('fade-conversation', 'c1')
    const canvas = within(canvasElement)
    await expect(await canvas.findByText('Boo! Hello again.')).toBeInTheDocument()
    await expect(canvas.queryByTestId('spooky-reply')).toBeNull()
    localStorage.removeItem('fade-conversation')
  },
})

export const TheRevealHasLimits = meta.story({
  render: () => <div />,
  play: async () => {
    // a long reply still finishes appearing within about three seconds
    await expect(revealTiming(400).totalMs).toBeLessThanOrEqual(3200)
    await expect(revealTiming(10)).toEqual({ stepMs: 35, totalMs: 1015 })
    await expect(revealTiming(1).totalMs).toBe(700)
    // "reduce motion" turns every part of it off
    const rules = Array.from(document.styleSheets).flatMap((sheet) => Array.from(sheet.cssRules))
    const reduced = rules.filter((rule) => rule instanceof CSSMediaRule && rule.conditionText.includes('prefers-reduced-motion')).map((rule) => rule.cssText).join(' ')
    for (const name of ['.spooky-word', '.spooky-glow', '.spooky-card']) await expect(reduced).toContain(name)
  },
})

export const WebSearchHasItsOwnSwitch = meta.story({
  parameters: {
    api: {
      'PUT /api/fade': { ...awake, web_search: { configured: true, enabled: false } },
      '/api/fade': { ...awake, web_search: { configured: true, enabled: true }, code_reading: true },
    },
  },
  render: () => <Settings />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const toggle = await canvas.findByTestId('web-search-switch')
    await expect(toggle).toHaveAttribute('aria-checked', 'true')
    await userEvent.click(toggle)
    await waitFor(() => expect(requests.some((request) => request.method === 'PUT' && JSON.stringify(request.body) === JSON.stringify({ web_search: false }))).toBe(true))
    await waitFor(() => expect(canvas.getByTestId('web-search-switch')).toHaveAttribute('aria-checked', 'false'))
  },
})

export const NoKeyNoWebSearchSwitch = meta.story({
  parameters: { api: { '/api/fade': { ...awake, web_search: { configured: false, enabled: false } } } },
  render: () => <Settings />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await canvas.findByTestId('ai-switch')
    await expect(canvas.queryByTestId('web-search-setting')).toBeNull()
  },
})

const fixingHearts: FadeTurn = {
  conversation_id: 'c1',
  reply: 'Found it: your save still has LevelZ\'s three hearts. Tap Apply to put them back.',
  mood: 'ok',
  cards: [
    { kind: 'reset_player_stats', server_id: 'pv', server_name: 'Aged (preview of r16)', player: 'fadedlamp42', players: [{ name: 'fadedlamp42', online: true, changes: ['max health is 6 (3 hearts) instead of 20 (10 hearts)'] }], reason: 'Put your hearts back' },
    { kind: 'command', server_id: 'pv', server_name: 'Aged (preview of r16)', command: 'gamerule keepInventory true', reason: 'Keep items on death' },
  ],
  spent_today_usd: 0.002,
}

export const HeFixesStatsAndRunsACommandOnApply = meta.story({
  parameters: {
    api: {
      'POST /api/fade/chat': fixingHearts,
      'POST /api/servers/pv/players/reset': { reset: ['fadedlamp42: max health reset to 20 (they are online, so it applies now)'] },
      'POST /api/servers/pv/command': { output: 'Gamerule keepInventory is now set to: true' },
    },
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'why do I have 3 hearts?')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await finishReveal(canvas)
    const reset = await canvas.findByTestId('fade-card-reset_player_stats')
    await expect(reset).toHaveTextContent('fadedlamp42: max health is 6 (3 hearts) instead of 20 (10 hearts) (online: fixed at once)')
    await userEvent.click(within(reset).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.some((request) => request.method === 'POST' && request.path === '/api/servers/pv/players/reset')).toBe(true))
    await expect(requests.find((request) => request.path === '/api/servers/pv/players/reset')?.body).toEqual({ player: 'fadedlamp42' })
    // a console command shows exactly what will run
    // applying sends "Applied: ..." back to him, and this mock answers with the cards again: use the first
    const command = canvas.getAllByTestId('fade-card-command')[0]
    await expect(within(command).getByTestId('fade-command')).toHaveTextContent('gamerule keepInventory true')
    await userEvent.click(within(command).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/servers/pv/command')?.body).toEqual({ command: 'gamerule keepInventory true' }))
  },
})

const tamingLag: FadeTurn = {
  conversation_id: 'c1',
  reply: 'Not memory: the game froze while Distant Horizons generated far terrain. Tap Apply to rein it in, then restart when nobody is on.',
  mood: 'ok',
  cards: [{ kind: 'config_change', server_id: 's3', server_name: 'Aged', path: 'config/DistantHorizons.toml', changes: [['maxGenerationRequestDistance', '4096', '1024'], ['threadRunTimeRatio', '"1.0"', '"0.5"']], reason: 'Less far-terrain generation competing with the game' }],
  spent_today_usd: 0.003,
}

export const HeTamesLagWithAConfigChange = meta.story({
  parameters: { api: { 'POST /api/fade/chat': tamingLag, 'POST /api/servers/s3/files/keys': { saved: false, queued: true, restart_needed: true, outcome: 'queued' } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'we keep rubberbanding')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await finishReveal(canvas)
    const card = await canvas.findByTestId('fade-card-config_change')
    await expect(within(card).getByTestId('config-change')).toHaveTextContent('maxGenerationRequestDistance: 4096 → 1024')
    await userEvent.click(within(card).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/servers/s3/files/keys')?.body).toEqual({ path: 'config/DistantHorizons.toml', changes: [['maxGenerationRequestDistance', '1024'], ['threadRunTimeRatio', '"0.5"']] }))
    // a running server's change waits for its next start, and Fade is told so
    await waitFor(() => {
      const applied = requests.filter((request) => request.path === '/api/fade/chat').map((request) => (request.body as { message: string }).message)
      expect(applied.some((message) => message.startsWith('Applied: queued') && message.includes('restart it to apply'))).toBe(true)
    })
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
    await finishReveal(canvas)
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

/** a stand-in page with things Fade may and may not press */
function PageWithTabs() {
  return (
    <div className="flex gap-3 p-6">
      <button data-testid="tab-summary" onClick={(event) => (event.currentTarget.dataset.pressed = 'yes')}>
        Summary
      </button>
      <button data-testid="save-settings" onClick={(event) => (event.currentTarget.dataset.pressed = 'yes')}>
        Save
      </button>
    </div>
  )
}

const driving = (steps: object[]): FadeTurn => ({ conversation_id: 'c2', reply: "Ooh, let me show you! :D", mood: 'ok', cards: [{ kind: 'drive', steps } as FadeTurn['cards'][number]], spent_today_usd: 0.001 })

export const HeFloatsOverAndClicks = meta.story({
  parameters: { api: { '/api/fade': awake, '/api/fade/conversations': { messages: [{ role: 'user', content: 'show me the summary' }, { role: 'assistant', content: 'Ooh, let me show you! :D' }] }, 'POST /api/fade/chat': driving([{ click: 'tab-summary', say: 'Summary is here!' }]) } },
  render: () => (
    <>
      <PageWithTabs />
      <FadeCorner />
    </>
  ),
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    // the snapshot he is sent names what he may press, and nothing he may not
    await expect(screenSnapshot().map((item) => item.target)).toContain('tab-summary')
    await expect(screenSnapshot().map((item) => item.target)).not.toContain('save-settings')
    await userEvent.click(await canvas.findByTestId('fade'))
    await userEvent.type(await canvas.findByTestId('fade-input', {}, { timeout: 3000 }), 'show me the summary')
    await userEvent.click(canvas.getByTestId('fade-send'))
    // the chat closes, he flies to the tab, spins, and presses it
    await waitFor(() => expect(canvas.getByTestId('fade').dataset.driving).toBe('true'), { timeout: 3000 })
    await waitFor(() => expect(canvas.getByTestId('fade-ghost').querySelector('[data-motion]')?.getAttribute('data-motion')).toBe('spin'), { timeout: 4000 })
    await waitFor(() => expect(canvas.getByTestId('tab-summary').dataset.pressed).toBe('yes'), { timeout: 6000 })
    await expect(await canvas.findByText(/Here you go/, {}, { timeout: 4000 })).toBeInTheDocument()
  },
})

export const HeWillNotPressSave = meta.story({
  parameters: { api: { '/api/fade': awake, '/api/fade/conversations': { messages: [] }, 'POST /api/fade/chat': driving([{ click: 'save-settings' }]) } },
  render: () => (
    <>
      <PageWithTabs />
      <FadeCorner />
    </>
  ),
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    await expect(isAllowedClick('save-settings')).toBe(false)
    await expect(isAllowedPath('//evil.example')).toBe(false)
    await expect(isAllowedPath('/packs/p1')).toBe(true)
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('fade'))
    await userEvent.type(await canvas.findByTestId('fade-input', {}, { timeout: 3000 }), 'save it')
    await userEvent.click(canvas.getByTestId('fade-send'))
    // even if the model asked, the page refuses: saving stays with the person
    await expect(await canvas.findByText(/not allowed to press save-settings/, {}, { timeout: 5000 })).toBeInTheDocument()
    await expect(canvas.getByTestId('save-settings').dataset.pressed).toBeUndefined()
  },
})

export const EmoticonsBecomeFaces = meta.story({
  parameters: { api: { 'POST /api/fade/chat': { ...proposing, cards: [], reply: 'Found it ;)' } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    await expect(faceFor('yay :D')).toBe('grin')
    await expect(faceFor('meow :3')).toBe('catFace')
    await expect(faceFor('plain words')).toBeNull()
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'find it')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await waitFor(() => expect(canvas.getAllByTestId('fade-ghost')[0].dataset.pose).toBe('wink'))
  },
})

export const HeProposesABundle = meta.story({
  parameters: {
    api: {
      'POST /api/fade/chat': {
        ...proposing,
        reply: 'A Creatures bundle, coming up :3',
        cards: [{ kind: 'bundle_change', bundle_id: null, name: 'Creatures', description: '', project_ids: ['am', 'naturalist'], added: ["Alex's Mobs", 'Naturalist'], removed: [], reason: 'Animals for every pack' }],
      },
      'POST /api/bundles': { id: 'b1', name: 'Creatures', description: '', created_at: '', mods: [], used_by: [] },
    },
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'make me a creatures bundle')
    await userEvent.click(canvas.getByTestId('fade-send'))
    const card = await canvas.findByTestId('fade-card-bundle_change')
    await expect(card).toHaveTextContent('New bundle Creatures')
    await expect(requests.some((request) => request.method === 'POST' && request.path === '/api/bundles')).toBe(false)
    await userEvent.click(within(card).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/bundles')?.body).toEqual({ name: 'Creatures', description: '', project_ids: ['am', 'naturalist'] }))
  },
})

/** Fade's side of the walk from bundle to server: each "Applied:" message gets the next step's card */
function walkthrough(_url: URL, init?: RequestInit): FadeTurn {
  const message = JSON.parse(String(init?.body)).message as string
  const turn = (reply: string, card: FadeTurn['cards'][number]): FadeTurn => ({ conversation_id: 'c3', reply, mood: 'ok', cards: [card], spent_today_usd: 0.001 })
  if (message.startsWith('Applied: made the pack'))
    return turn('Made! Next is the pre-flight: a throwaway boot to prove it starts.', { kind: 'verify', pack_id: 'p7', pack_name: 'Cozy', revision: 1, reason: 'Prove it boots before hosting' })
  if (message.startsWith('Applied: started the pre-flight'))
    return turn('Booting it now. Want the server card ready?', { kind: 'new_server', pack_id: 'p7', pack_name: 'Cozy', revision: 1, name: 'Cozy r1', memory: null, preflight: 'running', reason: 'Our cozy world' })
  return turn('Here is a pack from your Always and Home bundles :D', {
    kind: 'new_pack', name: 'Cozy', game_version: '1.21.1', loader: 'fabric', mods: ['sodium', 'farmers'], bundle_ids: ['b1'], mod_count: 3, left_out: [], reason: 'Both bundles, Fabric 1.21.1',
  })
}

export const FromBundleToPackToServer = meta.story({
  parameters: {
    route: { path: '*', entry: '/bundles' },
    api: {
      'POST /api/fade/chat': walkthrough,
      '/api/fade/conversations': { messages: [] },
      'POST /api/packs/p7/revisions/1/verify': { started: true, server_id: 'verify-p7' },
      'POST /api/packs/p7/bundles': [],
      'POST /api/packs': { created: true, id: 'p7', revision: 1, proposal: { lockfile: { mods: [{}, {}, {}] }, resolution: { unavailable: [], conflicts: [] } } },
    },
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'make our bundles into a pack and a server')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await userEvent.click(within(await canvas.findByTestId('fade-card-new_pack')).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs')?.body).toMatchObject({ name: 'Cozy', mods: ['sodium', 'farmers'], allow_partial: true }))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/packs/p7/bundles')?.body).toEqual({ bundle_id: 'b1', excluded: [] }))
    // applying tells Fade, and he answers with the next step: the pre-flight
    await userEvent.click(within(await canvas.findByTestId('fade-card-verify')).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.some((request) => request.path === '/api/packs/p7/revisions/1/verify')).toBe(true))
    const server = await canvas.findByTestId('fade-card-new_server')
    await expect(within(server).getByTestId('card-preflight')).toHaveTextContent('Pre-flight still running')
    const said = requests.filter((request) => request.path === '/api/fade/chat').map((request) => (request.body as { message: string }).message)
    await expect(said[1]).toMatch(/^Applied: made the pack Cozy/)
    await expect(said[2]).toMatch(/^Applied: started the pre-flight of Cozy r1/)
  },
})

export const HeRunsServersAndTestFlights = meta.story({
  parameters: {
    api: {
      'POST /api/fade/chat': {
        conversation_id: 'c4',
        reply: 'Cozy Crops has 2 of you on and uses 1.4 GB. Here is the plan :3',
        mood: 'ok',
        spent_today_usd: 0.002,
        cards: [
          { kind: 'server_action', server_id: 's1', server_name: 'Cozy Crops', action: 'stop', countdown_seconds: 30, reason: 'Stop it so the world can move' },
          { kind: 'preview', server_id: 's1', server_name: 'Cozy Crops', revision: 2, reason: 'Try r2 on a copy first' },
          { kind: 'move', server_id: 's1', server_name: 'Cozy Crops', revision: 2, could_not_load: ['waystones:waystone'], reason: 'Move the real world to r2' },
        ],
      },
      'POST /api/servers/s1/stop': { stopping: true },
    },
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'move cozy crops to the new version')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await expect(await canvas.findByTestId('card-lost')).toHaveTextContent('These turn to air: waystones:waystone')
    await expect(canvas.getByTestId('fade-card-preview')).toHaveTextContent('Test flight')
    const stop = canvas.getByTestId('fade-card-server_action')
    await expect(stop).toHaveTextContent('warning players 30s ahead in chat')
    await userEvent.click(within(stop).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/servers/s1/stop')?.body).toEqual({ delay_seconds: 30, announce: true }))
  },
})

/** the 12-17 outage, as she would see it now: what broke, and the raw error one tap away */
const refused: FadeTurn = {
  conversation_id: 'c9',
  reply: 'DeepSeek refused the request (400): insufficient tool messages following tool_calls message.',
  mood: 'oops',
  cards: [],
  spent_today_usd: 0.4,
  failure: { kind: 'refused', detail: 'deepseek said 400 Bad Request: insufficient tool messages following tool_calls message' },
}

export const AFailureSaysWhatBroke = meta.story({
  globals: atPhoneSize,
  parameters: { api: { 'POST /api/fade/chat': refused } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'get rid of temprature mod')
    await userEvent.click(canvas.getByTestId('fade-send'))
    const failure = await canvas.findByTestId('fade-failure')
    await expect(failure).toHaveTextContent('DeepSeek refused the request (400)')
    await expect(failure).not.toHaveTextContent(/ghost brain|fizzled/)
    await userEvent.click(canvas.getByTestId('fade-failure-details'))
    await expect(failure).toHaveTextContent('refused: deepseek said 400 Bad Request')
    await expectPhoneFriendly()
  },
})

export const HeWritesDownWhatSheSaid = meta.story({
  beforeEach: () => localStorage.setItem('fadedcraft.player', 'Bri'),
  parameters: {
    api: {
      'POST /api/fade/chat': {
        conversation_id: 'c10',
        reply: 'Noted: AppleSkin as a pain, 8. Tap Apply to save it.',
        mood: 'ok',
        cards: [{ kind: 'rating', project_id: 'EsAfCjCV', title: 'AppleSkin', who: 'Bri', pack_id: null, ratings: [['liking', 2], ['a pain', 8]], reason: 'She finds the hunger numbers annoying' }],
        spent_today_usd: 0.002,
      },
      'PUT /api/taste/ratings': { ratings: [] },
    },
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'i hate the appleskin numbers')
    await userEvent.click(canvas.getByTestId('fade-send'))
    // the chat says who is talking, so the rating is written under her name
    await waitFor(() => expect(requests.find((request) => request.path === '/api/fade/chat')?.body).toMatchObject({ player: 'Bri' }))
    const card = await canvas.findByTestId('fade-card-rating')
    await expect(card).toHaveTextContent('how much I like it: 2 (not for me)')
    await userEvent.click(within(card).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.filter((request) => request.method === 'PUT' && request.path === '/api/taste/ratings').map((request) => request.body)).toEqual([
      { project_id: 'EsAfCjCV', title: 'AppleSkin', word: 'liking', strength: 2, who: 'Bri', pack_id: null },
      { project_id: 'EsAfCjCV', title: 'AppleSkin', word: 'a pain', strength: 8, who: 'Bri', pack_id: null },
    ]))
  },
})
