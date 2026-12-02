// autofix against real failures: a pack whose mods disagree (only a boot finds
// out), and a hosted server missing a library its mod needs. both are repaired
// without a person choosing anything, and every repair is visible.

import { expect, test } from '@playwright/test'
import { addMod, createPack, openPack, shot, stamp, verifyAndWait, waitOnline } from './helpers'

test('a pack whose mods disagree is diagnosed, then repaired by autofix', async ({ page }) => {
  // modrinth records THAT create addons need create, not WHICH create: pinning
  // create to 0.5 under an addon built for create 6 resolves cleanly and only
  // a real boot finds out
  const name = `Create Mismatch ${stamp}`
  await createPack(page, name, '1.20.1', 'forge')
  await addMod(page, 'create', 'create', 'Create')
  await addMod(page, 'create crafts additions', 'createaddition', 'Create Crafts & Additions')
  await openPack(page, name)
  const pin = page.getByTestId('pin-create')
  await expect(pin.locator('option')).not.toHaveCount(1)
  const oldCreate = await pin.locator('option').filter({ hasText: /0\.5\.1/ }).first().getAttribute('value')
  await pin.selectOption(oldCreate!)
  await expect(page.getByTestId('toast').filter({ hasText: 'set Create' })).toBeVisible()
  await expect(page.getByTestId('revision-select')).toHaveValue('4')

  // without autofix: the verdict explains what is wrong and offers the fix
  await verifyAndWait(page, 'broken', false)
  await expect(page.getByTestId('diagnosis-forge_dependency')).toContainText('wrong version')
  await expect(page.getByTestId('fix-update_mod').first()).toBeVisible()
  await shot(page, '12-diagnosed')

  // with autofix: it updates create itself (as r5) and proves r5 boots
  await verifyAndWait(page, 'boots', true)
  await expect(page.getByTestId('revision-select')).toHaveValue('5')
  await expect(page.getByTestId('repairs')).toContainText('update Create')
  await shot(page, '13-autofixed')
})

test('a hosted server missing a library is repaired and booted again', async ({ page }) => {
  const name = `Missing Library ${stamp}`
  await createPack(page, name, '1.21.1', 'fabric')
  await addMod(page, 'waystones', 'waystones', 'Waystones')
  await openPack(page, name)
  // break it the way a mis-labelled mod does: balm stays in the pack but is skipped on servers
  const packId = page.url().split('/').pop()!
  const latest = (await (await page.request.get(`/api/packs/${packId}`)).json()).pack.latest_revision
  const revision = await (await page.request.get(`/api/packs/${packId}/revisions/${latest}`)).json()
  const balm = revision.lockfile.mods.find((entry: { slug: string }) => entry.slug === 'balm')
  const broken = await page.request.post(`/api/packs/${packId}/revisions/${latest}/fix`, {
    data: { action: { kind: 'make_client_only', project_id: balm.project_id, title: 'Balm' } },
  })
  expect((await broken.json()).revision).toBe(latest + 1)
  await page.reload()
  await page.getByTestId('host').click()
  await expect(page).toHaveURL(/servers\//)
  await waitOnline(page)
  await expect(page.getByTestId('repairs')).toContainText('install Balm on servers again')
  await expect(page.getByTestId('console')).toContainText('which is missing')
  await shot(page, '14-hosted-autofix')
  await page.getByTestId('stop').click()
  await page.getByTestId('countdown-delay').selectOption('0')
  await page.getByTestId('confirm-countdown').click()
  await expect(page.getByTestId('phase')).toHaveText(/stopped/, { timeout: 3 * 60_000 })
})
