// the whole product, end to end, through the ui only: build a pack from mods
// (reading them in the in-app mod page), prove it boots, retarget it, host it,
// and run the server: settings, console, an announced restart, a backup.
// screenshots land in ../docs/screenshots for the readme.

import { expect, test } from '@playwright/test'
import { addMod, createPack, generation, openPack, search, shot, stamp, verifyAndWait, waitOnline, waitRelaunched } from './helpers'

test('the home page explains the product and every term', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByTestId('home')).toContainText('Verify it boots')
  await expect(page.getByTestId('glossary')).toContainText('Mod loader')
  await shot(page, '00-home')
})

test('only loader and version pairs that exist can be picked', async ({ page }) => {
  await page.goto('/packs')
  await page.getByTestId('new-pack').click()
  await page.getByTestId('pack-loader-neoforge').click()
  const versions = page.getByTestId('pack-version')
  await expect(versions.locator('option[value="1.21.1"]')).toHaveCount(1)
  await expect(versions.locator('option[value="1.12.2"]')).toHaveCount(0)
  await page.getByTestId('pack-loader-forge').click()
  await expect(versions.locator('option[value="1.12.2"]')).toHaveCount(1)
  await shot(page, '01-new-pack-constrained')
})

test('build, verify, retarget, host and run a fabric pack', async ({ page, context }) => {
  const name = `Cozy Survival ${stamp}`
  await createPack(page, name, '1.21.1', 'fabric')
  await addMod(page, 'lithium', 'lithium', 'Lithium')

  // read a mod without leaving fadedcraft: the drawer, not a new tab
  await search(page, 'waystones')
  await page.getByTestId('open-waystones').click()
  await expect(page.getByTestId('drawer-title')).toHaveText('Waystones')
  await expect(page.getByTestId('mod-body')).not.toBeEmpty()
  await expect(page.getByTestId('fit-ok')).toContainText('Balm')
  expect(context.pages()).toHaveLength(1)
  await shot(page, '02-mod-drawer')
  await page.getByTestId('drawer-add').click()
  await expect(page.getByTestId('toast').filter({ hasText: 'Added Waystones' })).toBeVisible()
  await page.getByTestId('drawer-close').click()

  await addMod(page, 'appleskin', 'appleskin', 'AppleSkin')
  await addMod(page, 'sodium', 'sodium', 'Sodium') // client-only: the server must skip it
  await page.getByTestId('search').fill('')
  await shot(page, '03-discover')

  await openPack(page, name)
  await expect(page.getByTestId('mod-balm')).toContainText('needed by Waystones')
  await shot(page, '04-pack-mods')
  await verifyAndWait(page, 'boots')
  await expect(page.getByTestId('verification')).toContainText('Sodium')
  await shot(page, '05-verified')

  await page.getByTestId('tab-retarget').click()
  await page.getByTestId('retarget-version').selectOption('1.21.10')
  await page.getByTestId('retarget-preview').click()
  await expect(page.getByTestId('proposal')).toContainText('target')
  await page.getByTestId('commit').click()
  await expect(page.getByTestId('toast').filter({ hasText: 'Retargeted' })).toBeVisible()
  await page.getByTestId('tab-mods').click()
  await verifyAndWait(page, 'boots')

  await page.getByTestId('host').click()
  await expect(page).toHaveURL(/servers\//)
  await waitOnline(page)
  await shot(page, '06-server-online')

  // settings: a validated form; saved while running, applied by an announced restart
  await page.getByTestId('server-tab-settings').click()
  await page.getByTestId('property-difficulty').selectOption('hard')
  await page.getByTestId('property-view-distance').fill('99')
  await expect(page.getByTestId('save-settings')).toBeDisabled()
  await page.getByTestId('property-view-distance').fill('8')
  await page.getByTestId('countdown-delay').selectOption('10')
  await shot(page, '07-server-settings')
  const launches = await generation(page)
  await page.getByTestId('save-settings').click()
  await expect(page.getByTestId('toast').filter({ hasText: 'restarts to apply' })).toBeVisible()
  await expect(page.getByTestId('scheduled')).toBeVisible()
  await shot(page, '08-restart-countdown')
  await page.getByTestId('server-tab-console').click()
  await expect(page.getByTestId('console')).toContainText('restarting in 5 seconds', { timeout: 30_000 })
  await expect(page.getByTestId('console')).toContainText('restart: stopping the server', { timeout: 30_000 })
  await waitRelaunched(page, launches)

  // the console takes commands
  await page.getByTestId('command').fill('difficulty')
  await page.getByTestId('command').press('Enter')
  await expect(page.getByTestId('console')).toContainText('The difficulty is Hard')
  await shot(page, '09-console')

  await page.getByTestId('server-tab-files').click()
  await page.getByTestId('file-server.properties').click()
  await expect(page.getByTestId('file-editor')).toHaveValue(/difficulty=hard/)
  await shot(page, '10-files')

  await page.getByTestId('server-tab-backups').click()
  await page.getByTestId('backup-now').click()
  await expect(page.getByTestId('backup-row').first()).toBeVisible()
  await shot(page, '11-backups')

  await page.getByTestId('stop').click()
  await page.getByTestId('countdown-delay').selectOption('0')
  await page.getByTestId('confirm-countdown').click()
  await expect(page.getByTestId('phase')).toHaveText(/stopped/, { timeout: 3 * 60_000 })
})

test('import a real modrinth modpack and prove it boots', async ({ page }) => {
  await page.goto('/discover')
  await page.getByTestId('target-pack').selectOption('')
  await page.getByTestId('kind-modpack').click()
  await search(page, 'cobblemon')
  await shot(page, '15-modpacks')
  await page.getByTestId('import-cobblemon-fabric').click()
  await expect(page).toHaveURL(/packs\//, { timeout: 120_000 })
  await expect(page.getByTestId('toast').filter({ hasText: 'Imported' })).toBeVisible()
  await verifyAndWait(page, 'boots')
  await shot(page, '16-modpack-verified')
})
