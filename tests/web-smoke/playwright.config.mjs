// Playwright config for the web smoke test. `scripts/web_smoke_test.sh`
// stages the web build in WEB_SMOKE_DIR and runs this.
import { defineConfig, devices } from "@playwright/test";

const dir = process.env.WEB_SMOKE_DIR;
if (!dir) throw new Error("WEB_SMOKE_DIR is not set; run scripts/web_smoke_test.sh");
const port = Number(process.env.WEB_SMOKE_PORT || 3536);
// net-game/main.lua names this port too, and expects nothing on the next one.
const ECHO_PORT = 3537;

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.mjs",
  timeout: 60_000,
  retries: 0,
  reporter: [["list"]],
  outputDir: `${dir}/results`,
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    headless: true,
  },
  webServer: [
    {
      command: `node serve.mjs "${dir}" ${port}`,
      url: `http://127.0.0.1:${port}/index.html`,
      reuseExistingServer: false,
    },
    {
      command: `node echo.mjs ${ECHO_PORT}`,
      port: ECHO_PORT,
      reuseExistingServer: false,
    },
  ],
  // Each engine with autoplay allowed, so the AudioContext may start
  // without waiting on the browser's gesture heuristics.
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        launchOptions: { args: ["--autoplay-policy=no-user-gesture-required"] },
      },
    },
    {
      name: "firefox",
      use: {
        ...devices["Desktop Firefox"],
        // Headless Firefox finds no GL driver on a GPU-less CI runner, so CI
        // runs it headed under Xvfb (software GL through Mesa).
        headless: !process.env.WEB_SMOKE_FIREFOX_HEADED,
        launchOptions: {
          firefoxUserPrefs: {
            "media.autoplay.default": 0,
            "media.autoplay.block-webaudio": false,
            // No GPU on CI runners: let WebGL fall back to software GL
            // (Mesa llvmpipe) instead of refusing the context.
            "webgl.force-enabled": true,
            "webgl.disable-fail-if-major-performance-caveat": true,
          },
        },
      },
    },
    {
      // WebKit has no autoplay switch; the overlay click is a trusted user
      // gesture, which is what its policy asks for.
      name: "webkit",
      use: { ...devices["Desktop Safari"] },
    },
  ],
});
