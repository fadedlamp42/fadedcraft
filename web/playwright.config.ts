import { defineConfig } from '@playwright/test'

// end-to-end against a running fadedcraft (real docker, real modrinth):
//   FADEDCRAFT_URL=http://host:8425 npx playwright test
// booting real minecraft servers takes minutes, hence the long timeouts
export default defineConfig({
  testDir: './e2e',
  timeout: 40 * 60_000,
  expect: { timeout: 30_000 },
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: process.env.FADEDCRAFT_URL ?? 'http://127.0.0.1:8425',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 2,
    video: { mode: 'on', size: { width: 1440, height: 900 } },
    screenshot: 'off',
  },
})
