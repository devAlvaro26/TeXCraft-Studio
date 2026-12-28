import { defineConfig } from '@playwright/test'

const baseURL = 'http://127.0.0.1:1420'

export default defineConfig({
  testDir: './tests',
  use: { baseURL, channel: 'chrome', viewport: { width: 1440, height: 900 } },
  webServer: { command: 'npm run dev', url: baseURL },
})
