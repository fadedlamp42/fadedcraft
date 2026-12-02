// the pickers that keep bad configurations impossible: loader + version, and how
// a running server takes a change

import { useState } from 'react'
import { expect, userEvent, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import type { Countdown, Loader } from '../api'
import { MOD_LOADERS, SERVER_LOADERS } from '../api'
import { targets } from '../storybook/fixtures'
import CountdownPicker from './CountdownPicker'
import TargetPicker from './TargetPicker'

const meta = preview.meta({ title: 'Components/Forms', parameters: { api: { '/api/meta/targets': targets } } })

function Picker({ loaders }: { loaders: Loader[] }) {
  const [state, setState] = useState<{ loader: Loader; version: string }>({ loader: 'fabric', version: '1.21.1' })
  return (
    <div className="max-w-2xl">
      <TargetPicker loaders={loaders} loader={state.loader} gameVersion={state.version} testIds={{ version: 'version', loader: 'loader' }} onChange={(loader, version) => setState({ loader, version })} />
      <div data-testid="chosen" className="mt-3 text-xs text-zinc-500">
        {state.loader} {state.version}
      </div>
    </div>
  )
}

export const PackTarget = meta.story({
  render: () => <Picker loaders={MOD_LOADERS} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const versions = await canvas.findByTestId('version')
    await userEvent.click(await canvas.findByTestId('loader-neoforge'))
    await expect(versions.querySelector('option[value="1.12.2"]')).toBeNull()
    await expect(versions.querySelector('option[value="1.21.1"]')).not.toBeNull()
    await userEvent.click(canvas.getByTestId('loader-forge'))
    await expect(versions.querySelector('option[value="1.12.2"]')).not.toBeNull()
    await userEvent.selectOptions(versions, '1.12.2')
    // a loader that cannot run the chosen version moves it to that loader's newest
    await userEvent.click(canvas.getByTestId('loader-neoforge'))
    await expect(canvas.getByTestId('chosen')).toHaveTextContent('neoforge 1.21.4')
  },
})

export const ServerTarget = meta.story({ render: () => <Picker loaders={SERVER_LOADERS} /> })

export const UnknownLoaderList = meta.story({
  parameters: { api: { '/api/meta/targets': { ...targets, loaders: { ...targets.loaders, quilt: null }, unknown_because: { quilt: 'meta.quiltmc.org answered 503' } } } },
  render: () => <Picker loaders={MOD_LOADERS} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByTestId('loader-quilt'))
    await expect(await canvas.findByText(/Could not ask Quilt/)).toBeInTheDocument()
  },
})

function CountdownHarness() {
  const [value, setValue] = useState<Countdown>({ delay_seconds: 30, announce: true })
  return (
    <div className="max-w-2xl">
      <CountdownPicker value={value} onChange={setValue} />
      <pre data-testid="value" className="mt-3 text-xs text-zinc-500">
        {JSON.stringify(value)}
      </pre>
    </div>
  )
}

export const RestartCountdown = meta.story({
  render: () => <CountdownHarness />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.selectOptions(canvas.getByTestId('countdown-delay'), '60')
    await userEvent.type(canvas.getByPlaceholderText(/Reason players see/), 'new mods')
    await expect(canvas.getByTestId('value')).toHaveTextContent('"delay_seconds":60')
    await expect(canvas.getByTestId('value')).toHaveTextContent('"message":"new mods"')
    await userEvent.click(canvas.getByTestId('countdown-announce'))
    await expect(canvas.queryByPlaceholderText(/Reason players see/)).toBeNull()
  },
})
