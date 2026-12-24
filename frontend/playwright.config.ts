import { defineConfig, devices } from "@playwright/test";

// Tests of what is drawn, in a real browser. The frontend runs on its own
// dev server, on another port than the one the app's window uses, so a
// running `pnpm dev` is left alone. There is no Rust backend behind it: each
// test answers the commands itself (tests/backend.ts).
const PORT = 1422;

export default defineConfig({
  testDir: "tests",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    viewport: { width: 1280, height: 900 },
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 900 } },
    },
  ],
  webServer: {
    // Vite refuses a second dev server for one project unless told to allow it.
    command: `pnpm exec vite dev --port ${PORT} --strictPort --bypass-lock`,
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: !process.env.CI,
  },
});
