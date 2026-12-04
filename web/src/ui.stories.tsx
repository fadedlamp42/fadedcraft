// the shared building blocks every page uses, in every state they can be in

import { Boxes } from 'lucide-react'
import { expect, fn, userEvent, within } from 'storybook/test'
import preview from '../.storybook/preview'
import { brokenRevision, clientFailedRevision, clientJoinedRevision, missingTexturesRevision, verifiedPack } from './storybook/fixtures'
import { Badge, Button, Card, ClientBadge, Empty, LoaderBadge, PhaseBadge, SideBadges, VerificationBadge, useToast } from './ui'

const meta = preview.meta({ title: 'UI/Building blocks' })

export const Buttons = meta.story({
  args: { onClick: fn() },
  render: (args) => (
    <div className="flex flex-wrap gap-2">
      <Button variant="primary" onClick={args.onClick}>
        Primary
      </Button>
      <Button>Secondary</Button>
      <Button variant="ghost">Ghost</Button>
      <Button variant="danger">Danger</Button>
      <Button variant="primary" busy>
        Busy
      </Button>
      <Button size="sm" disabled>
        Disabled
      </Button>
    </div>
  ),
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByText('Primary'))
    await expect(args.onClick).toHaveBeenCalledOnce()
    await expect(canvas.getByText('Busy').closest('button')).toBeDisabled()
  },
})

export const Badges = meta.story({
  render: () => (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        {(['neutral', 'green', 'amber', 'red', 'sky', 'violet'] as const).map((tone) => (
          <Badge key={tone} tone={tone}>
            {tone}
          </Badge>
        ))}
      </div>
      <div className="flex flex-wrap gap-2">
        {(['vanilla', 'paper', 'fabric', 'quilt', 'forge', 'neoforge'] as const).map((loader) => (
          <LoaderBadge key={loader} loader={loader} version="1.21.1" />
        ))}
      </div>
      <div className="flex flex-wrap gap-2">
        {(['preparing', 'installing', 'starting', 'ready', 'crashed', 'stopped'] as const).map((phase) => (
          <PhaseBadge key={phase} phase={phase} />
        ))}
      </div>
      <div className="flex flex-wrap gap-2">
        <VerificationBadge verification={null} />
        <VerificationBadge verification={verifiedPack.latest!.verification} />
        <VerificationBadge verification={brokenRevision.verification} />
        <ClientBadge client={clientJoinedRevision.verification!.client} />
        <ClientBadge client={clientFailedRevision.verification!.client} />
        <ClientBadge client={missingTexturesRevision.verification!.client} />
        <ClientBadge client={{ status: 'skipped', reason: 'client checks cover Fabric and Quilt packs so far', join_seconds: null, loader_version: null, log_excerpt: [], diagnoses: [], missing_textures: [], missing_models: [] }} />
        <SideBadges client="required" server="unsupported" />
        <SideBadges client="optional" server="required" />
      </div>
    </div>
  ),
})

export const EmptyState = meta.story({
  render: () => (
    <Empty icon={<Boxes className="size-10" />} title="No packs yet">
      A pack is a Minecraft version, a loader, and a set of mods pinned to exact files.
    </Empty>
  ),
})

function ToastButton() {
  const toast = useToast()
  return (
    <Card className="p-4">
      <Button onClick={() => toast('green', 'Added Waystones as r3')}>Show a toast</Button>
    </Card>
  )
}

export const Toasts = meta.story({
  render: () => <ToastButton />,
  play: async ({ canvasElement }) => {
    await userEvent.click(within(canvasElement).getByText('Show a toast'))
    await expect(await within(document.body).findByTestId('toast')).toHaveTextContent('Added Waystones')
  },
})
