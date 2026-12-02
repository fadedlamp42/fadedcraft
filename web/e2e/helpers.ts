// shared steps for the end-to-end journeys: every one goes through the ui as a
// person would, against a real fadedcraft (real docker, real modrinth)

import { expect, type Page } from '@playwright/test'

export const SHOTS = '../docs/screenshots'
export const stamp = Date.now().toString(36).slice(-4)

export async function shot(page: Page, name: string) {
  await page.waitForTimeout(600)
  await page.screenshot({ path: `${SHOTS}/${name}.png` })
}

export async function createPack(page: Page, name: string, version: string, loader: string) {
  await page.goto('/packs')
  await page.getByTestId('new-pack').click()
  await page.getByTestId('pack-name').fill(name)
  await page.getByTestId(`pack-loader-${loader}`).click()
  await expect(page.getByTestId('pack-version').locator(`option[value="${version}"]`)).toHaveCount(1)
  await page.getByTestId('pack-version').selectOption(version)
  await page.getByTestId('create-pack').click()
  await expect(page).toHaveURL(/discover/)
}

export async function search(page: Page, query: string) {
  const searched = page.waitForResponse(
    (response) => response.url().includes('/api/mods/search') && new URL(response.url()).searchParams.get('query') === query,
  )
  await page.getByTestId('search').fill(query)
  await searched
}

export async function addMod(page: Page, query: string, slug: string, title: string) {
  await search(page, query)
  const add = page.getByTestId(`add-${slug}`)
  await expect(add).toBeVisible()
  await add.click()
  await expect(page.getByTestId('toast').filter({ hasText: `Added ${title}` })).toBeVisible()
}

export async function openPack(page: Page, name: string) {
  await page.goto('/packs')
  await page.getByTestId(`pack-${name}`).click()
}

export async function verifyAndWait(page: Page, expected: 'boots' | 'broken', autofix = true) {
  const toggle = page.getByTestId('verify-autofix')
  if ((await toggle.isChecked()) !== autofix) await toggle.click()
  await page.getByTestId('verify').click()
  await expect(page.getByText('verifying').first()).toBeVisible()
  const panel = page.getByTestId('verification')
  await expect(panel).toBeVisible({ timeout: 25 * 60_000 })
  await expect(panel).toContainText(expected === 'boots' ? 'boots: a real server loaded it' : 'does not boot', { timeout: 25 * 60_000 })
}

export async function waitOnline(page: Page) {
  await expect(page.getByTestId('console')).toContainText('[fadedcraft]', { timeout: 5 * 60_000 })
  await expect(page.getByTestId('phase')).toHaveText(/online/, { timeout: 20 * 60_000 })
  await expect(page.getByTestId('ping')).toContainText('ms', { timeout: 60_000 })
}

/// the server on this page has been launched more times than `before` and is online again
export async function waitRelaunched(page: Page, before: number) {
  const id = page.url().split('/').pop()
  await expect
    .poll(
      async () => {
        const { status } = await (await page.request.get(`/api/servers/${id}`)).json()
        return status.generation > before && status.phase === 'ready'
      },
      { timeout: 10 * 60_000, intervals: [2000] },
    )
    .toBe(true)
}

export async function generation(page: Page) {
  const id = page.url().split('/').pop()
  return (await (await page.request.get(`/api/servers/${id}`)).json()).status.generation as number
}
