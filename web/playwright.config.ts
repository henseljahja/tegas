import { defineConfig, devices } from "@playwright/test";

const sweeps = "sweep.spec.ts";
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
  // The app alone, as a host serves it, and then the whole site, as GitHub Pages
  // serves it. The second one needs the build of the first.
  webServer: [
    { command: "npm run build && npm run preview", url: "http://localhost:4173", reuseExistingServer: false },
    { command: "npx vite preview --outDir dist --base /tegas/ --port 4174 --strictPort --bypass-lock", url: "http://localhost:4174/tegas/", reuseExistingServer: false },
  ],
  // The sweeps look for faults of the pages, not of a browser: Chromium does them alone.
  projects: [
    { name: "chromium-desktop", use: { ...devices["Desktop Chrome"] } },
    { name: "firefox-desktop", testIgnore: sweeps, use: { ...devices["Desktop Firefox"] } },
    { name: "chromium-phone", testIgnore: sweeps, use: { ...devices["Pixel 7"], ...phone } },
    { name: "webkit-desktop", testIgnore: sweeps, use: { ...devices["Desktop Safari"] } },
    { name: "webkit-phone", testIgnore: sweeps, use: { ...devices["iPhone 13"], ...phone } },
  ],
});
