// the whole product, end to end, through the ui only: build a pack from mods,
// prove it boots, retarget it to a newer minecraft, host it, and catch a
// pack that does not boot. screenshots land in ../docs/screenshots for the readme.

import { expect, test, type Page } from '@playwright/test'

const SHOTS = '../docs/screenshots'
const stamp = Date.now().toString(36).slice(-4)

async function shot(page: Page, name: string) {
  await page.waitForTimeout(600)
  await page.screenshot({ path: `${SHOTS}/${name}.png` })
}

async function createPack(page: Page, name: string, version: string, loader: string) {
  await page.goto('/packs')
  await page.getByTestId('new-pack').click()
  await page.getByTestId('pack-name').fill(name)
  await page.getByTestId('pack-version').selectOption(version)
  await page.getByTestId('pack-loader').selectOption(loader)
  await page.getByTestId('create-pack').click()
  await expect(page).toHaveURL(/discover/)
}

async function addMod(page: Page, query: string, slug: string, title: string) {
  const searched = page.waitForResponse(
    (response) => response.url().includes('/api/mods/search') && new URL(response.url()).searchParams.get('query') === query,
  )
  await page.getByTestId('search').fill(query)
  await searched
  const add = page.getByTestId(`add-${slug}`)
  await expect(add).toBeVisible()
  await add.click()
  await expect(page.getByTestId('toast').filter({ hasText: `Added ${title}` })).toBeVisible()
}

async function openPack(page: Page, name: string) {
  await page.goto('/packs')
  await page.getByTestId(`pack-${name}`).click()
}

async function verifyAndWait(page: Page, expected: 'boots' | 'broken') {
  await page.getByTestId('verify').click()
  await expect(page.getByText('verifying').first()).toBeVisible()
  await expect(page.getByTestId('verification')).toBeVisible({ timeout: 25 * 60_000 })
  const panel = page.getByTestId('verification')
  await expect(panel).toContainText(expected === 'boots' ? 'boots: a real server loaded it' : 'does not boot')
}

test('build, verify, retarget and host a fabric pack', async ({ page }) => {
  const name = `Cozy Survival ${stamp}`
  await createPack(page, name, '1.21.1', 'fabric')
  await addMod(page, 'lithium', 'lithium', 'Lithium')
  await addMod(page, 'waystones', 'waystones', 'Waystones') // pulls in balm as a dependency
  await addMod(page, 'appleskin', 'appleskin', 'AppleSkin')
  await addMod(page, 'sodium', 'sodium', 'Sodium') // client-only: the server must skip it
  await page.getByTestId('search').fill('')
  await shot(page, '01-discover')

  await openPack(page, name)
  await expect(page.getByTestId('mod-balm')).toContainText('needed by Waystones')
  await shot(page, '02-pack-mods')

  await verifyAndWait(page, 'boots')
  await expect(page.getByTestId('verification')).toContainText('Sodium')
  await shot(page, '03-verified')

  await page.getByTestId('tab-retarget').click()
  await page.getByTestId('retarget-version').selectOption('1.21.10')
  await page.getByTestId('retarget-preview').click()
  await expect(page.getByTestId('proposal')).toContainText('target')
  await shot(page, '04-retarget-preview')
  await page.getByTestId('commit').click()
  await expect(page.getByTestId('toast').filter({ hasText: 'Retargeted' })).toBeVisible()
  await expect(page.getByTestId('revision-select')).toHaveValue('6')
  await page.getByTestId('tab-mods').click()
  await verifyAndWait(page, 'boots')

  await page.getByTestId('tab-history').click()
  await expect(page.getByTestId('revision-1')).toBeVisible()
  await shot(page, '05-history')

  await page.getByTestId('host').click()
  await expect(page).toHaveURL(/servers\//)
  await expect(page.getByTestId('console')).toContainText('[init]', { timeout: 5 * 60_000 })
  await expect(page.getByText('online').first()).toBeVisible({ timeout: 20 * 60_000 })
  await expect(page.getByTestId('ping')).toContainText('ms', { timeout: 60_000 })
  await shot(page, '06-server-online')

  await page.goto('/servers')
  await shot(page, '07-servers')

  // free its memory for the next test; stopping is part of the product too
  await page.getByTestId(`server-${name} r6`).click()
  await page.getByTestId('stop').click()
  await expect(page.getByText('stopped').first()).toBeVisible({ timeout: 3 * 60_000 })
})

test('a pack whose mods disagree is caught by booting it', async ({ page }) => {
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
  await verifyAndWait(page, 'broken')
  await shot(page, '08-broken')

  await page.getByTestId('tab-history').click()
  await page.getByTestId('restore-3').click()
  await expect(page.getByTestId('toast').filter({ hasText: 'Restored r3' })).toBeVisible()
  await expect(page.getByTestId('revision-select')).toHaveValue('5')
  await page.getByTestId('tab-mods').click()
  await verifyAndWait(page, 'boots')
  await shot(page, '09-restored-verified')
})

test('import a real modrinth modpack and prove it boots', async ({ page }) => {
  await page.goto('/discover')
  await page.getByTestId('target-pack').selectOption('')
  await page.getByTestId('kind-modpack').click()
  const searched = page.waitForResponse(
    (response) => response.url().includes('/api/mods/search') && new URL(response.url()).searchParams.get('query') === 'cobblemon',
  )
  await page.getByTestId('search').fill('cobblemon')
  await searched
  await shot(page, '10-modpacks')
  await page.getByTestId('import-cobblemon-fabric').click()
  await expect(page).toHaveURL(/packs\//, { timeout: 120_000 })
  await expect(page.getByTestId('toast').filter({ hasText: 'Imported' })).toBeVisible()
  await verifyAndWait(page, 'boots')
  await shot(page, '11-modpack-verified')
})
