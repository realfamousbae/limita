import { defineConfig } from "@playwright/test";

const baseURL = "http://127.0.0.1:1439";
export default defineConfig({
  testDir: "./tests",
  use: {
    baseURL,
    viewport: { width: 1200, height: 900 },
    reducedMotion: "reduce",
    screenshot: "only-on-failure",
  },
  webServer: {
    command: "npm run dev -- --host 127.0.0.1 --port 1439",
    url: baseURL,
    reuseExistingServer: false,
  },
});
