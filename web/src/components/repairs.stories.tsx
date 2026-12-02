// how fadedcraft explains a failure and what it can do about it: diagnoses with
// their fixes, the repairs autofix made, the options it tested for approval, and
// whether a mod fits a pack before anything is written

import { expect, fn, userEvent, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import { forgeDependency, incompatible, testedOptions } from '../storybook/fixtures'
import FitPanel from './FitPanel'
import { DiagnosisCard, Repairs } from './server/Diagnoses'
import TestedOptions from './TestedOptions'

const meta = preview.meta({ title: 'Components/Repairs' })

export const Diagnosis = meta.story({
  args: { onFix: fn() },
  render: (args) => (
    <div className="flex max-w-3xl flex-col gap-3">
      <DiagnosisCard diagnosis={forgeDependency} onFix={args.onFix} />
      <DiagnosisCard diagnosis={incompatible} onFix={args.onFix} />
    </div>
  ),
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByText('Update Create'))
    await expect(args.onFix).toHaveBeenCalledWith(forgeDependency.fixes[0])
    await userEvent.click(canvas.getAllByText('show the log lines that say so')[0])
    await expect(canvas.getByText(/Expected range/)).toBeInTheDocument()
  },
})

export const AutofixRepairs = meta.story({
  render: () => <Repairs repairs={['memory 3G -> 4G (servers of this pack now get 4G)', 'autofix: update Create (from r4) -> r5']} />,
})

export const TestedForApproval = meta.story({
  args: { onApprove: fn() },
  render: (args) => <TestedOptions options={testedOptions} onApprove={args.onApprove} approving={null} />,
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    // only the option that booted can be approved
    const approve = canvas.getAllByTestId('approve-option')
    await expect(approve).toHaveLength(1)
    await userEvent.click(approve[0])
    await expect(args.onApprove).toHaveBeenCalledWith(testedOptions[1])
    await expect(canvas.getByText(/still broken/)).toBeInTheDocument()
  },
})

export const FitsWithDependencies = meta.story({
  parameters: { api: { '/api/mods/id-waystones/fit': { fits: true, already: false, brings: ['Balm', 'Fabric API'], unavailable: [], conflicts: [], changes_others: [] } } },
  render: () => <FitPanel projectId="id-waystones" title="Waystones" packId="p2" />,
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByTestId('fit-ok')).toHaveTextContent('Balm, Fabric API')
  },
})

export const RefusedInPlainWords = meta.story({
  parameters: {
    api: {
      '/api/mods/id-sodium/fit': {
        fits: false,
        already: false,
        unavailable: [{ project_id: 'id-sodium', title: 'Sodium', required_by: null, reason: 'no version for 1.12.2 on forge' }],
        conflicts: [],
      },
    },
  },
  render: () => <FitPanel projectId="id-sodium" title="Sodium" packId="p1" />,
  play: async ({ canvasElement }) => {
    const refused = await within(canvasElement).findByTestId('fit-refused')
    await expect(refused).toHaveTextContent('has not released a build for forge on Minecraft 1.12.2')
    await expect(refused).toHaveTextContent('Nothing was changed')
  },
})

export const AlreadyInThePack = meta.story({
  parameters: { api: { '/api/mods/id-balm/fit': { fits: true, already: true } } },
  render: () => <FitPanel projectId="id-balm" title="Balm" packId="p2" />,
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByText('already in this pack')).toBeInTheDocument()
  },
})
