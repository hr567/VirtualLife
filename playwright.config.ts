import { defineConfig } from '@playwright/test';
import os from 'node:os';
import path from 'node:path';
const port = process.env.PORT ?? '4173';
const baseURL = `http://127.0.0.1:${port}/VirtualLife/`;

export default defineConfig({
  testDir: './tests/bevy-web',
  outputDir: process.env.PLAYWRIGHT_OUTPUT_DIR ?? path.join(os.tmpdir(), 'virtual-life-web-qa'),
  timeout: 120_000,
  expect: { timeout: 20_000 },
  fullyParallel: false,
  workers: 1,
  reporter: 'list',
  use: {
    baseURL,
    launchOptions: process.env.PLAYWRIGHT_EXECUTABLE_PATH
      ? { executablePath: process.env.PLAYWRIGHT_EXECUTABLE_PATH } : {},
    viewport: { width: 1100, height: 820 },
    channel: process.env.PLAYWRIGHT_CHANNEL,
    screenshot: 'only-on-failure',
  },
  webServer: process.env.PLAYWRIGHT_EXTERNAL_SERVER ? undefined : {
    command: 'node tools/serve-test-site.mjs',
    url: baseURL,
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
});
