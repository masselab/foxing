import { defineConfig } from "@playwright/test";
import { baseUrl, browserOptions } from "./fixtures.mjs";

const server = process.env.ISLANDS_E2E_SERVER;

export default defineConfig({
  testDir: ".",
  testMatch: ["islands.spec.mjs", "keyboard.spec.mjs"],
  outputDir: "test-results/artifacts",
  workers: 1,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  timeout: 90_000,
  reporter: process.env.CI ? [["list"], ["github"]] : "list",
  globalSetup: "./global-setup.mjs",
  use: {
    baseURL: baseUrl,
    trace: "retain-on-failure",
    ...browserOptions(process.env.ISLANDS_E2E_CHROME),
  },
  webServer: server
    ? { command: `"${server}"`, url: `${baseUrl}/healthz`, timeout: 60_000, reuseExistingServer: false, stdout: "ignore", stderr: "pipe" }
    : undefined,
});
