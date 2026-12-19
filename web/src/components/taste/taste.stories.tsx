// her taste (12-18): the two-level word picker, who is playing, the rating page,
// and the pack page's theme, keep locks, fit scores and overlap warning

import { expect, fireEvent, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../../.storybook/preview'
import PackDetail from '../../pages/PackDetail'
import { agedRevision, targets, verifiedPack } from '../../storybook/fixtures'
import { requests } from '../../storybook/mockApi'
import { atPhoneSize, expectPhoneFriendly } from '../../storybook/phone'
import type { ModRating, PackTaste, TasteWord } from '../../tasteApi'
import RateMods from './RateMods'
import WordPicker, { SAVE_AFTER_MS } from './WordPicker'

const meta = preview.meta({ title: 'Taste' })

const words: TasteWord[] = ['liking', 'cozy', 'useful', 'pretty', 'replayable', 'convenient', 'a pain'].map((word, index) => ({ word, starter: true, hidden: false, uses: 7 - index }))
const bri = (word: string, strength: number, project_id = 'sa'): ModRating => ({ project_id, title: 'Spawn Animations', word, strength, who: 'Bri', pack_id: null, valid_from: '2026-12-19T08:00:00Z' })

/** the device says Bri is playing, before the story renders (a component reads it once, on mount) */
const asBri = () => {
  localStorage.setItem('fadedcraft.player', 'Bri')
}

export const TapAWordThenSlide = meta.story({
  beforeEach: asBri,
  globals: atPhoneSize,
  parameters: { api: { 'PUT /api/taste/ratings': { ratings: [bri('cozy', 8)] } } },
  render: () => <WordPicker projectId="sa" title="Spawn Animations" packId="a1" ratings={[bri('pretty', 9), { ...bri('cozy', 6), who: 'Peter' }]} words={words} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    // her own rating shows on its word; someone else's is listed under the row
    await expect(await canvas.findByTestId('word-pretty')).toHaveTextContent('9')
    await expect(canvas.getByTestId('others-ratings')).toHaveTextContent('Peter: cozy 6')
    await userEvent.click(canvas.getByTestId('word-cozy'))
    fireEvent.change(canvas.getByTestId('strength-slider'), { target: { value: '8' } })
    await expect(canvas.getByTestId('strength-value')).toHaveTextContent('8 · love it')
    await expectPhoneFriendly()
    // saved once, a moment after the last move
    await waitFor(() => expect(requests.filter((request) => request.method === 'PUT')).toHaveLength(1), { timeout: SAVE_AFTER_MS + 1500 })
    await expect(requests.find((request) => request.method === 'PUT')?.body).toEqual({ project_id: 'sa', title: 'Spawn Animations', word: 'cozy', strength: 8, who: 'Bri', pack_id: null })
  },
})

export const HerOwnWord = meta.story({
  beforeEach: asBri,
  parameters: { api: { 'POST /api/taste/words': { word: 'kitschy' } } },
  render: () => <WordPicker projectId="sa" title="Spawn Animations" ratings={[]} words={words} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('add-a-word'))
    await userEvent.type(canvas.getByTestId('new-word'), 'Kitschy')
    await userEvent.click(canvas.getByTestId('add-word'))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/taste/words')?.body).toEqual({ word: 'Kitschy', who: 'Bri' }))
    // the new word opens its slider straight away
    await expect(await canvas.findByTestId('strength')).toHaveTextContent('How kitschy')
  },
})

export const OnlyInThisPack = meta.story({
  beforeEach: asBri,
  parameters: { api: { 'PUT /api/taste/ratings': { ratings: [] } } },
  render: () => <WordPicker projectId="sa" title="Spawn Animations" packId="a1" ratings={[bri('liking', 9)]} words={words} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('word-liking'))
    await userEvent.click(canvas.getByTestId('only-this-pack'))
    fireEvent.change(canvas.getByTestId('strength-slider'), { target: { value: '3' } })
    // the general 9 is closed and a pack-only 3 is written, so it is never in both
    await waitFor(() => expect(requests.filter((request) => request.method === 'PUT')).toHaveLength(2), { timeout: SAVE_AFTER_MS + 1500 })
    const [closed, written] = requests.filter((request) => request.method === 'PUT').map((request) => request.body)
    await expect(closed).toMatchObject({ word: 'liking', strength: null, pack_id: null })
    await expect(written).toMatchObject({ word: 'liking', strength: 3, pack_id: 'a1' })
  },
})

export const WhoIsPlayingIsAskedOnce = meta.story({
  beforeEach: () => localStorage.removeItem('fadedcraft.player'),
  globals: atPhoneSize,
  parameters: { api: { '/api/taste': { words, categories: [], players: ['Peter'] } } },
  render: () => <WordPicker projectId="sa" title="Spawn Animations" ratings={[]} words={words} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('player-picker')).toHaveTextContent("Who's playing")
    await expect(await canvas.findByTestId('player-Peter')).toBeInTheDocument()
    await expectPhoneFriendly()
    await userEvent.type(canvas.getByTestId('player-name'), 'Bri')
    await userEvent.click(canvas.getByTestId('player-save'))
    await expect(await canvas.findByTestId('word-picker')).toBeInTheDocument()
    await expect(localStorage.getItem('fadedcraft.player')).toBe('Bri')
  },
})

const agedTaste: PackTaste = {
  revision: 14,
  theme: 'action-adventure, but cozy at the same time: he fights a world-ending boss, she makes wine bottles and a fancy cup',
  words,
  categories: [{ category: 'food', who: 'Bri', since: '2026-12-19T08:00:00Z' }],
  overlaps: [{ mechanic: 'temperature', mods: ['EnvironmentZ: hurts players who get too cold or too hot', 'Fabric Seasons: cools biomes in fall and winter'], project_ids: ['TggYmc6t', 'KJe6y9Eu'] }],
  unread: 2,
  fits_pending: false,
  mods: agedRevision.lockfile.mods.map((mod, index) => ({
    project_id: mod.project_id,
    slug: mod.slug,
    title: mod.title,
    icon_url: null,
    required_by: mod.required_by,
    categories: index === 0 ? ['food'] : [],
    ratings: index === 1 ? [bri('liking', 9, mod.project_id)] : [],
    kept: index === 1 ? { project_id: mod.project_id, title: mod.title, who: 'Bri', since: '2026-12-19T08:00:00Z' } : null,
    protected: index === 0 ? `${mod.title} is food, a category Bri calls non-negotiable` : index === 1 ? `Bri marked ${mod.title} keep in this pack` : null,
    fit: { score: Math.max(1, 9 - index * 3), reason: index === 0 ? 'the cozy half' : 'adventure' },
    summary: `What ${mod.title} adds`,
  })),
}

export const TheRatingPage = meta.story({
  beforeEach: asBri,
  globals: atPhoneSize,
  parameters: { api: { '/api/packs/a1/taste': agedTaste } },
  render: () => <RateMods packId="a1" onChanged={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const kept = agedTaste.mods[1]
    // not rated yet comes first: the mod she rated is not in that list
    await expect(await canvas.findByTestId('rate-mods')).toHaveTextContent('1 of')
    await expect(canvas.queryByTestId(`rate-${kept.slug}`)).toBeNull()
    await userEvent.click(canvas.getByTestId('rate-show-rated'))
    await expect(await canvas.findByTestId(`rate-${kept.slug}`)).toBeInTheDocument()
    await userEvent.click(within(canvas.getByTestId(`rate-${kept.slug}`)).getByRole('button', { expanded: false }))
    await expect(await canvas.findByTestId('word-picker')).toBeInTheDocument()
    await expectPhoneFriendly()
  },
})

export const ThemeKeepLocksFitAndOverlaps = meta.story({
  beforeEach: asBri,
  parameters: {
    route: { path: '/packs/:id', entry: '/packs/a1' },
    api: {
      '/api/packs': [verifiedPack],
      '/api/meta/targets': targets,
      '/api/packs/a1/taste': agedTaste,
      '/api/packs/a1/revisions/14/dependencies': { nodes: [] },
      '/api/packs/a1/revisions/14': { ...agedRevision, theme: agedTaste.theme },
      'POST /api/packs/a1/theme': { revision: 15, changed: true },
      'PUT /api/packs/a1/keeps': { kept: [] },
      '/api/packs/a1': { pack: { ...verifiedPack, id: 'a1', name: 'Aged', latest_revision: 14 }, revisions: [] },
    },
  },
  render: () => <PackDetail />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('theme')).toHaveTextContent('Theme: action-adventure')
    await expect(await canvas.findByTestId('overlap-temperature')).toHaveTextContent('Fabric Seasons')
    const [inFood, kept, plain] = agedTaste.mods
    // a kept mod has a closed lock and no remove button; a plain one has both
    await expect(await canvas.findByTestId(`keep-${kept.slug}`)).toHaveAttribute('aria-pressed', 'true')
    await expect(canvas.queryByTestId(`remove-${kept.slug}`)).toBeNull()
    await expect(canvas.getByTestId(`mod-${inFood.slug}`)).toHaveTextContent('protected')
    await expect(canvas.getByTestId(`mod-${inFood.slug}`)).toHaveTextContent('fit 9')
    await userEvent.click(canvas.getByTestId(`keep-${plain.slug}`))
    await waitFor(() => expect(requests.find((request) => request.method === 'PUT' && request.path === `/api/packs/a1/keeps/${plain.project_id}`)?.body).toEqual({ who: 'Bri' }))
    await userEvent.click(canvas.getByTestId('theme-edit'))
    await userEvent.clear(canvas.getByTestId('theme-input'))
    await userEvent.type(canvas.getByTestId('theme-input'), 'cozy farming with a bit of adventure')
    await userEvent.click(canvas.getByTestId('theme-save'))
    await waitFor(() => expect(requests.find((request) => request.path === '/api/packs/a1/theme')?.body).toEqual({ theme: 'cozy farming with a bit of adventure' }))
  },
})

export const ThePackPageOnAPhone = meta.story({
  ...ThemeKeepLocksFitAndOverlaps.input,
  globals: atPhoneSize,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(await canvas.findByTestId('overlap-temperature')).toBeInTheDocument()
    await canvas.findByTestId(`keep-${agedTaste.mods[1].slug}`)
    await expectPhoneFriendly()
  },
})
