import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  forbidOnly: !!process.env['CI'],
  retries: process.env['CI'] ? 1 : 0,
  use: {
    baseURL: 'http://localhost:4300',
    viewport: { width: 1240, height: 820 },
    locale: 'fr-FR',
    trace: 'retain-on-failure',
    launchOptions: { executablePath: process.env['CHROME_PATH'] },
  },
  webServer: {
    command: 'npx ng serve --configuration production --port 4300',
    port: 4300,
    reuseExistingServer: !process.env['CI'],
    timeout: 180_000,
  },
});
