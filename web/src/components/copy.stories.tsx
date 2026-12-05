// copying: on https it copies and says so; over plain http (how fadedcraft is
// reached on the tailnet) the browser blocks the clipboard, so the text opens
// as a selected block instead of a toast claiming it was copied

import { expect, userEvent, waitFor, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import { CopyButton } from './CopyButton'

const meta = preview.meta({ title: 'Copying' })

/** pretend this page is (or is not) https for one story, with a clipboard that records what it got */
function pageIs(secure: boolean) {
  const copied: string[] = []
  Object.defineProperty(window, 'isSecureContext', { value: secure, configurable: true })
  Object.defineProperty(navigator, 'clipboard', {
    value: secure ? { writeText: async (text: string) => void copied.push(text) } : undefined,
    configurable: true,
  })
  return copied
}

const address = '100.64.0.1:25567'

export const OnHttpsItCopies = meta.story({
  render: () => (
    <CopyButton text={address} testId="copy" className="font-mono text-zinc-100">
      {address}
    </CopyButton>
  ),
  play: async ({ canvasElement }) => {
    const copied = pageIs(true)
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByTestId('copy'))
    await waitFor(() => expect(copied).toEqual([address]))
    await expect(within(document.body).getByText(`Copied ${address}`)).toBeInTheDocument()
    await expect(canvas.queryByTestId('copy-block')).toBeNull()
  },
})

export const OnHttpItShowsTheTextToCopy = meta.story({
  render: () => (
    <CopyButton text={address} testId="copy" className="font-mono text-zinc-100">
      {address}
    </CopyButton>
  ),
  play: async ({ canvasElement }) => {
    pageIs(false)
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByTestId('copy'))
    const block = await canvas.findByTestId('copy-block')
    const area = within(block).getByRole('textbox') as HTMLTextAreaElement
    await expect(area.value).toBe(address)
    // selected, ready for ctrl+c or a long press
    await waitFor(() => expect(area.selectionEnd - area.selectionStart).toBe(address.length))
    await expect(block).toHaveTextContent('not https')
    // and nothing claims it was copied
    await expect(within(document.body).queryByText(/^Copied/)).toBeNull()
  },
})
