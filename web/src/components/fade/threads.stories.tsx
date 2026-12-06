// Fade's threads and screenshots: attaching a picture, seeing it again in a
// reopened chat, the list of chats, renaming one, new chat, a thread link,
// and the chat filling a phone's screen

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../../.storybook/preview'
import type { FadeStatus, FadeThread, FadeTurn } from '../../fadeApi'
import { requests } from '../../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../../storybook/phone'
import { fittedSize } from './attachImages'
import FadeChat, { CONVERSATION_KEY } from './FadeChat'
import FadeCorner from './FadeCorner'
import { threadName, whenUsed } from './FadeThreads'

const meta = preview.meta({ title: 'Fade/Threads and screenshots' })

const awake: FadeStatus = { enabled: true, switch: true, has_key: true, model: 'deepseek-flash', spent_today_usd: 0.01, daily_cap_usd: 1 }
const lookedAtIt: FadeTurn = { conversation_id: 't-java', reply: "I see the Java settings page: it's using Java 17 already, so that's fine :3", mood: 'ok', cards: [], spent_today_usd: 0.002 }

const javaThread: FadeThread = { id: 't-java', title: 'Startup crash on Aged', title_source: 'auto', created_at: '2026-12-05T23:00:00Z', last_active_at: '2026-12-05T23:40:00Z', opening: 'my game crashes when it starts', messages: 6 }
const lagThread: FadeThread = { id: 't-lag', title: null, title_source: null, created_at: '2026-12-04T10:00:00Z', last_active_at: '2026-12-04T11:00:00Z', opening: 'why does the server rubberband so much when we ride boats around', messages: 12 }

/** a small real png, made the way a pasted screenshot arrives */
async function screenshotFile(): Promise<File> {
  const canvas = document.createElement('canvas')
  canvas.width = 2400
  canvas.height = 1200
  const context = canvas.getContext('2d')!
  context.fillStyle = '#1e3a8a'
  context.fillRect(0, 0, 2400, 1200)
  const blob = await new Promise<Blob>((resolve) => canvas.toBlob((made) => resolve(made!), 'image/png'))
  return new File([blob], 'launcher.png', { type: 'image/png' })
}

export const ShrinkingKeepsTheShape = meta.story({
  render: () => <div />,
  play: async () => {
    await expect(fittedSize(3200, 1800)).toEqual({ width: 1600, height: 900 })
    await expect(fittedSize(800, 600)).toEqual({ width: 800, height: 600 })
    await expect(fittedSize(1080, 2400)).toEqual({ width: 720, height: 1600 })
    await expect(threadName({ title: null, opening: lagThread.opening })).toBe('why does the server rubberband so much w…')
    await expect(threadName(null)).toBe('New chat')
    await expect(whenUsed('2026-12-05T23:00:00Z', new Date('2026-12-05T23:05:00Z'))).toBe('5 min ago')
  },
})

export const AttachAScreenshot = meta.story({
  parameters: { api: { 'POST /api/fade/chat': lookedAtIt, '/api/fade/threads/t-java': javaThread } },
  beforeEach: () => {
    localStorage.removeItem(CONVERSATION_KEY)
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.upload(canvas.getByTestId('fade-image-input'), await screenshotFile())
    const attached = await canvas.findByTestId('fade-attached')
    await expect(within(attached).getAllByRole('img')).toHaveLength(1)
    // a picture alone can be sent, with no words
    await expect(canvas.getByTestId('fade-send')).toBeEnabled()
    await userEvent.type(canvas.getByTestId('fade-input'), 'is this the right java?')
    await userEvent.click(canvas.getByTestId('fade-send'))
    await waitFor(() => expect(requests.some((request) => request.path === '/api/fade/chat')).toBe(true))
    const sent = requests.find((request) => request.path === '/api/fade/chat')!.body as { images: string[]; message: string }
    await expect(sent.message).toBe('is this the right java?')
    await expect(sent.images).toHaveLength(1)
    await expect(sent.images[0].startsWith('data:image/jpeg;base64,')).toBe(true)
    // shrunk in the browser: a 2400px screenshot goes out at 1600px
    const sentImage = new Image()
    sentImage.src = sent.images[0]
    await sentImage.decode()
    await expect(sentImage.naturalWidth).toBe(1600)
    // the person's bubble shows the picture, the composer is empty again
    await expect(await canvas.findByTestId('fade-message-images')).toBeInTheDocument()
    await expect(canvas.queryByTestId('fade-attached')).not.toBeInTheDocument()
    await expect(await canvas.findByText('Startup crash on Aged')).toBeInTheDocument()
  },
})

export const RemoveAPictureBeforeSending = meta.story({
  beforeEach: () => {
    localStorage.removeItem(CONVERSATION_KEY)
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const file = await screenshotFile()
    await userEvent.upload(canvas.getByTestId('fade-image-input'), [file, file, file, file])
    await expect(await canvas.findByTestId('fade-attach-problem')).toHaveTextContent('Up to 3 pictures')
    await waitFor(() => expect(within(canvas.getByTestId('fade-attached')).getAllByRole('img')).toHaveLength(3))
    await expect(canvas.getByTestId('fade-attach')).toBeDisabled()
    await userEvent.click(canvas.getAllByTestId('fade-remove-image')[0])
    await expect(within(canvas.getByTestId('fade-attached')).getAllByRole('img')).toHaveLength(2)
  },
})

export const AReopenedChatShowsItsScreenshots = meta.story({
  parameters: {
    api: {
      '/api/fade/conversations/t-java': { messages: [{ role: 'user', content: 'this one?', images: ['img123'] }, { role: 'assistant', content: 'Yep, that one.' }], thread: javaThread },
      '/api/fade/threads/t-java': javaThread,
    },
  },
  beforeEach: () => {
    localStorage.setItem(CONVERSATION_KEY, 't-java')
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const images = await canvas.findByTestId('fade-message-images')
    await expect(within(images).getByRole('img')).toHaveAttribute('src', '/api/fade/images/img123')
    await expect(canvas.getByTestId('fade-thread-title')).toHaveTextContent('Startup crash on Aged')
  },
})

export const PickAnOldChatOrStartANewOne = meta.story({
  parameters: {
    api: {
      '/api/fade/threads': { threads: [javaThread, lagThread] },
      '/api/fade/threads/t-java': javaThread,
      '/api/fade/threads/t-lag': lagThread,
      '/api/fade/conversations/t-java': { messages: [{ role: 'user', content: 'my game crashes when it starts' }, { role: 'assistant', content: 'Let us look at the crash.' }], thread: javaThread },
      '/api/fade/conversations/t-lag': { messages: [{ role: 'user', content: lagThread.opening }, { role: 'assistant', content: 'Distant Horizons is generating while you sail.' }], thread: lagThread },
    },
  },
  beforeEach: () => {
    localStorage.setItem(CONVERSATION_KEY, 't-java')
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await canvas.findByText('Let us look at the crash.')
    await userEvent.click(canvas.getByTestId('fade-show-threads'))
    const rows = await canvas.findAllByTestId('fade-thread')
    await expect(rows).toHaveLength(2)
    await expect(rows[0]).toHaveTextContent('Startup crash on Aged')
    // an unnamed thread shows its opening words
    await expect(rows[1]).toHaveTextContent('why does the server rubberband')
    await expect(canvas.getByTestId('fade-thread-link')).toBeInTheDocument()
    await userEvent.click(rows[1])
    await expect(await canvas.findByText('Distant Horizons is generating while you sail.')).toBeInTheDocument()
    await expect(localStorage.getItem(CONVERSATION_KEY)).toBe('t-lag')
    await userEvent.click(canvas.getByTestId('fade-new-chat'))
    await expect(await canvas.findByText(/Attach a screenshot/)).toBeInTheDocument()
    await expect(canvas.getByTestId('fade-thread-title')).toHaveTextContent('New chat')
    await expect(localStorage.getItem(CONVERSATION_KEY)).toBeNull()
  },
})

export const TapTheTitleToRename = meta.story({
  parameters: {
    api: {
      '/api/fade/conversations/t-java': { messages: [{ role: 'user', content: 'hi' }, { role: 'assistant', content: 'Boo!' }], thread: javaThread },
      'GET /api/fade/threads/t-java': javaThread,
      'PATCH /api/fade/threads/t-java': { ...javaThread, title: 'Her Java question', title_source: 'person' },
    },
  },
  beforeEach: () => {
    localStorage.setItem(CONVERSATION_KEY, 't-java')
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await waitFor(() => expect(canvas.getByTestId('fade-thread-title')).toHaveTextContent('Startup crash on Aged'))
    await userEvent.click(canvas.getByTestId('fade-thread-title'))
    const input = await canvas.findByTestId('fade-rename-input')
    await userEvent.clear(input)
    await userEvent.type(input, 'Her Java question{Enter}')
    await waitFor(() => expect(canvas.getByTestId('fade-thread-title')).toHaveTextContent('Her Java question'))
    const patch = requests.find((request) => request.method === 'PATCH')
    await expect(patch?.body).toEqual({ title: 'Her Java question' })
  },
})

export const AThreadLinkOpensThatChat = meta.story({
  parameters: {
    route: { path: '*', entry: '/?thread=t-lag' },
    api: {
      '/api/fade': awake,
      '/api/fade/threads/t-lag': lagThread,
      '/api/fade/conversations/t-lag': { messages: [{ role: 'user', content: lagThread.opening }, { role: 'assistant', content: 'Distant Horizons is generating while you sail.' }], thread: lagThread },
    },
  },
  render: () => <FadeCorner />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByText('Distant Horizons is generating while you sail.')).toBeInTheDocument()
    await expect(localStorage.getItem(CONVERSATION_KEY)).toBe('t-lag')
  },
})

export const TheChatFillsAPhone = meta.story({
  globals: atPhoneSize,
  parameters: { api: { '/api/fade/threads': { threads: [javaThread, lagThread] } } },
  beforeEach: () => {
    localStorage.removeItem(CONVERSATION_KEY)
  },
  render: () => <FadeChat onClose={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const chat = canvas.getByTestId('fade-chat')
    const box = chat.getBoundingClientRect()
    await expect(box.top).toBe(0)
    await expect(Math.round(box.height)).toBe(window.innerHeight)
    await expectPhoneFriendly()
    await userEvent.click(canvas.getByTestId('fade-show-threads'))
    await canvas.findAllByTestId('fade-thread')
    await expectPhoneFriendly()
  },
})
