import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: './e2e',
  outputDir: './node_modules/.cache/playwright',
  use: { baseURL: 'http://127.0.0.1:5186', channel: process.env.PLAYWRIGHT_CHANNEL },
  webServer: {
    command: 'pnpm dev --host 127.0.0.1 --port 5186 --strictPort',
    url: 'http://127.0.0.1:5186',
    reuseExistingServer: !process.env.CI,
  },
});
