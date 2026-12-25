import { defineConfig, devices } from "@playwright/test";

const phone = { viewport: { width: 360, height: 740 } };

export default defineConfig({
  testDir: "tests/e2e",
  outputDir: "test-results",
  globalSetup: "./tests/e2e/setup.ts",
  timeout: 240_000,
  expect: { timeout: 30_000 },
  workers: 2,
  reporter: [["list"]],
  use: { baseURL: "http://localhost:4173", ignoreHTTPSErrors: true, locale: "en-US", trace: "retain-on-failure" },
  webServer: { command: "npm run build && npm run preview", url: "http://localhost:4173", reuseExistingServer: false },
  projects: [
    { name: "chromium-desktop", use: { ...devices["Desktop Chrome"] } },
    { name: "firefox-desktop", use: { ...devices["Desktop Firefox"] } },
    { name: "chromium-phone", use: { ...devices["Pixel 7"], ...phone } },
    { name: "webkit-desktop", use: { ...devices["Desktop Safari"] } },
    { name: "webkit-phone", use: { ...devices["iPhone 13"], ...phone } },
  ],
});
