// Fade and pre-flights: the app tells the chat when one finishes (so nobody
// comes back to ask), the corner says when there is news, and a card can set
// one mod to another build instead of removing it. born on Aged, 12-15: nine
// "I'll read the verdict when it lands", none of which he could keep.

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../../.storybook/preview'
import { requests } from '../../storybook/mockApi'
import type { FadeMessage, FadeStatus, FadeThread, FadeTurn } from '../../fadeApi'
import FadeChat, { withNewsFromServer } from './FadeChat'
import FadeCorner from './FadeCorner'

const meta = preview.meta({ title: 'Fade/Pre-flights' })

const awake: FadeStatus = { enabled: true, switch: true, has_key: true, model: 'deepseek-v4-pro', spent_today_usd: 0.21, daily_cap_usd: 5 }
const report = 'Finished: the pre-flight of Aged r47. The server booted. Players cannot join: the client exited (code 1).'
const started: FadeMessage[] = [
  { role: 'user', content: 'Applied: started the pre-flight of Aged r47' },
  { role: 'assistant', content: "Started. I'll tell you here when it's done." },
]
const finished: FadeMessage[] = [
  ...started,
  { role: 'user', content: report },
  { role: 'assistant', content: '**Small Ships** crashed the game while starting up. It ran an older build when players could last join (r35): want that build back?' },
]
const thread = (messages: number): FadeThread => ({ id: 'c1', title: 'Aged pre-flight', title_source: 'auto', created_at: '2026-12-15T18:28:00Z', last_active_at: '2026-12-15T18:34:00Z', opening: 'Applied: started the pre-flight', messages })

/** this device has the thread c1 open, from before the story renders until it is over */
function onThreadC1() {
  localStorage.setItem('fade-conversation', 'c1')
  return () => localStorage.removeItem('fade-conversation')
}

/** answers with `first` once, then with `later`: the thread growing on the server while the screen is idle */
function growing<T>(first: T, later: T) {
  let asked = 0
  return () => (asked++ === 0 ? first : later)
}

export const TheAppsReportIsNotShownAsHerWords = meta.story({
  beforeEach: onThreadC1,
  parameters: { api: { '/api/fade/conversations/c1': { messages: finished }, '/api/fade/threads/c1': thread(4) } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const note = await canvas.findByTestId('fade-app-report')
    await expect(note).toHaveTextContent(report)
    // her own messages sit on the right in green; the report is a centred note
    await expect(note.className).not.toContain('bg-grass-500')
    await expect(note.className).toContain('self-center')
    await expect(canvas.getByText(/crashed the game while starting up/)).toBeInTheDocument()
  },
})

export const AFinishedPreflightArrivesInAnOpenChat = meta.story({
  beforeEach: onThreadC1,
  parameters: { api: { '/api/fade/conversations/c1': growing({ messages: started }, { messages: finished }), '/api/fade/threads/c1': thread(2) } },
  render: () => <FadeChat onClose={() => {}} pollMs={150} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByText("Started. I'll tell you here when it's done.")).toBeInTheDocument()
    // nobody types anything: the report and his answer appear by themselves
    await expect(await canvas.findByTestId('fade-app-report', {}, { timeout: 4000 })).toHaveTextContent('Players cannot join')
    await waitFor(() => expect(canvasElement.textContent).toContain('Small Ships'))
    // what was already on screen is not replayed, what is new animates in
    const seen = (messages: FadeMessage[]) => messages.map((message) => JSON.stringify(message))
    await expect(withNewsFromServer(seen(started), finished).messages?.map((message) => message.fresh === true)).toEqual([false, false, true, true])
    // right after this screen's own turn the server's messages are only recorded, never drawn over the screen
    await expect(withNewsFromServer(null, finished).messages).toBeNull()
    await expect(withNewsFromServer(seen(finished), finished).messages).toBeNull()
    // the same number of messages with different words is news too
    const reworded = [...finished.slice(0, 3), { role: 'assistant' as const, content: 'r51 already has the old build and passes.' }]
    await expect(withNewsFromServer(seen(finished), reworded).messages?.[3]).toMatchObject({ content: 'r51 already has the old build and passes.' })
  },
})

export const TheCornerSaysWhenThereIsNews = meta.story({
  beforeEach: onThreadC1,
  parameters: { api: { '/api/fade': awake, '/api/fade/threads/c1': growing(thread(2), thread(4)) } },
  render: () => <FadeCorner newsPollMs={150} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await canvas.findByTestId('fade')
    await expect(await canvas.findByTestId('fade-news', {}, { timeout: 4000 })).toHaveTextContent('I have news!')
  },
})

const offeringThePreflight: FadeTurn = {
  conversation_id: 'c1',
  reply: 'Saved. Next is the pre-flight: tap Apply and I will tell you here when it is done.',
  mood: 'ok',
  cards: [{ kind: 'verify', pack_id: 'p2', pack_name: 'Aged', revision: 51, reason: 'Prove r51 boots and a player can join' }],
  spent_today_usd: 0.01,
}

export const AStartedPreflightKnowsWhichChatToTell = meta.story({
  parameters: { api: { 'POST /api/fade/chat': offeringThePreflight, 'POST /api/packs/p2/revisions/51/verify': { started: true, server_id: 'verify-p2' } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'Applied: Saved as r51')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await userEvent.click(await canvas.findByTestId('spooky-reply'))
    const card = await canvas.findByTestId('fade-card-verify')
    await expect(card).toHaveTextContent('Fade tells you here when it is done')
    await userEvent.click(within(card).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/packs/p2/revisions/51/verify')?.body).toEqual({ conversation_id: 'c1' }))
    localStorage.removeItem('fade-conversation')
  },
})

const pinning: FadeTurn = {
  conversation_id: 'c1',
  reply: 'Older build it is. Tap Apply and Small Ships goes back to the build players last joined with.',
  mood: 'ok',
  cards: [
    {
      kind: 'pack_change',
      pack_id: 'p2',
      reason: 'Set Small Ships back to 2.0.0-b1.4, the build players last joined with',
      edit: { add: [], remove: [], message: 'Fade: Small Ships back to 2.0.0-b1.4', pin: { rGWEHQrP: 'gpbYUuEr' } },
      added: [],
      removed: [],
      updated: 1,
      builds_changed: ['Small Ships: 2.0.2-fabric-1.20.1 -> 2.0.0-b1.4'],
    },
  ],
  spent_today_usd: 0.01,
}

export const ACardSetsOneModToAnotherBuild = meta.story({
  parameters: { api: { 'POST /api/fade/chat': pinning, 'POST /api/packs/p2/revisions': { committed: true, revision: 52 } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'older')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await userEvent.click(await canvas.findByTestId('spooky-reply'))
    const card = await canvas.findByTestId('fade-card-pack_change')
    // the card names the build, not just "updates 1 mods"
    await expect(within(card).getByTestId('card-build-changed')).toHaveTextContent('Small Ships: 2.0.2-fabric-1.20.1 → 2.0.0-b1.4')
    await userEvent.click(within(card).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs/p2/revisions')?.body).toMatchObject({ pin: { rGWEHQrP: 'gpbYUuEr' } }))
    localStorage.removeItem('fade-conversation')
  },
})

const goingBack: FadeTurn = {
  conversation_id: 'c1',
  reply: 'r37 was the last set a player joined with. Tap Apply to go back to its builds.',
  mood: 'ok',
  cards: [
    {
      kind: 'pack_change',
      pack_id: 'p2',
      reason: 'Go back to the builds of r37, the last revision a player joined',
      edit: { add: [], remove: [], message: 'Fade: back to r37', restore_from: 37 },
      added: ['Astrocraft', 'Naturalist', 'SeasonHud-Fabric', 'Small Ships'],
      removed: ['Shippy Ships'],
      updated: 49,
      builds_changed: Array.from({ length: 49 }, (_, index) => `Mod ${index}: 2 -> 1`),
      restores: 37,
    },
  ],
  spent_today_usd: 0.01,
}

export const ACardGoesBackToAnEarlierRevision = meta.story({
  parameters: { api: { 'POST /api/fade/chat': goingBack, 'POST /api/packs/p2/revisions': { committed: true, revision: 50 } } },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    localStorage.removeItem('fade-conversation')
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByTestId('fade-input'), 'just make it work again')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await userEvent.click(await canvas.findByTestId('spooky-reply'))
    const card = await canvas.findByTestId('fade-card-pack_change')
    await expect(card).toHaveTextContent("Goes back to r37's builds, as a new revision")
    // 49 builds are counted, not listed
    await expect(card).toHaveTextContent('Changes the build of 49 mods')
    await expect(within(card).queryByTestId('card-build-changed')).toBeNull()
    await userEvent.click(within(card).getByTestId('fade-apply'))
    await waitFor(() => expect(requests.find((request) => request.method === 'POST' && request.path === '/api/packs/p2/revisions')?.body).toMatchObject({ restore_from: 37 }))
    localStorage.removeItem('fade-conversation')
  },
})
