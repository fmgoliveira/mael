import { defineConfig, devices } from '@playwright/test';

// Node's `process`, declared here so the web tsconfig does not need @types/node.
declare const process: { env: Record<string, string | undefined> };

// Set PW_CHROMIUM to use a Chromium that is already installed instead of `npx playwright install`.
const executablePath = process.env.PW_CHROMIUM || undefined;

const TIMING = /motion\.spec\.ts$/;

export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  reporter: process.env.CI ? 'github' : 'list',
  use: {
    baseURL: 'http://127.0.0.1:4173',
    trace: 'off',
    ...devices['Desktop Chrome'],
    launchOptions: { executablePath },
  },
  projects: [
    { name: 'functional', testIgnore: TIMING },
    // Specs that measure the main thread run alone, after everything else, so that parallel workers
    // cannot cause the long tasks they look for (no retries needed; a real regression still fails).
    { name: 'timing', testMatch: TIMING, dependencies: ['functional'], fullyParallel: false },
  ],
  // The app is exercised against an in-browser mock of the server API (e2e/mock.ts).
  webServer: {
    command: 'npm run build && npx vite preview --port 4173 --strictPort --host 127.0.0.1',
    url: 'http://127.0.0.1:4173',
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
});
