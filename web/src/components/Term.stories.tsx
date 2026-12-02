// the glossary tooltip, inside the kind of layout that once hid it: a grid of cards,
// each with backdrop-blur (its own stacking context). the interaction tests assert
// the tooltip is the topmost thing on screen where it is drawn, and stays on screen.

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import { Card } from '../ui'
import Term from './Term'

const meta = preview.meta({ title: 'Components/Term', component: Term })

/// true when the element painted at the centre of `element` is `element` or inside it
function paintedOnTop(element: Element) {
  const box = element.getBoundingClientRect()
  const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)
  return hit !== null && (hit === element || element.contains(hit))
}

export const InsideCards = meta.story({
  render: () => (
    <div className="grid max-w-3xl grid-cols-2 gap-3">
      <Card className="p-4 text-sm text-zinc-300">
        Choose a <Term id="loader">mod loader</Term> first.
      </Card>
      <Card className="p-4 text-sm text-zinc-300">The card right of it, which used to cover the tooltip.</Card>
      <Card className="col-span-2 h-40 p-4 text-sm text-zinc-300">The card below it, which used to cover the tooltip too.</Card>
    </div>
  ),
  play: async ({ canvasElement }) => {
    await userEvent.hover(within(canvasElement).getByTestId('term-loader'))
    const tooltip = await within(document.body).findByRole('tooltip')
    await expect(tooltip).toHaveTextContent('Mod loader')
    await waitFor(() => expect(paintedOnTop(tooltip)).toBe(true))
    // also the parts of the tooltip that overlap the neighbouring cards
    const box = tooltip.getBoundingClientRect()
    const lowerRight = document.elementFromPoint(box.right - 6, box.bottom - 6)
    await expect(tooltip.contains(lowerRight)).toBe(true)
    await userEvent.unhover(within(canvasElement).getByTestId('term-loader'))
    await waitFor(() => expect(within(document.body).queryByRole('tooltip')).toBeNull())
  },
})

export const NearTheRightEdge = meta.story({
  render: () => (
    <div className="flex justify-end">
      <Card className="p-4 text-sm text-zinc-300">
        <Term id="autofix" />
      </Card>
    </div>
  ),
  play: async ({ canvasElement }) => {
    await userEvent.hover(within(canvasElement).getByTestId('term-autofix'))
    const tooltip = await within(document.body).findByRole('tooltip')
    const box = tooltip.getBoundingClientRect()
    await expect(box.right).toBeLessThanOrEqual(window.innerWidth)
    await expect(box.left).toBeGreaterThanOrEqual(0)
  },
})

export const UnknownTermIsPlainText = meta.story({
  render: () => <Term id="not-a-term">just words</Term>,
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText('just words')).toBeInTheDocument()
    await expect(within(canvasElement).queryByTestId('term-not-a-term')).toBeNull()
  },
})
