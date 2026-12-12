import { defineConfig } from "@playwright/test";
import { browserOptions } from "./fixtures.mjs";

export default defineConfig({
  testDir: ".",
  testMatch: "ui-check.spec.mjs",
  outputDir: "test-results/ui-check",
  workers: 1,
  forbidOnly: !!process.env.CI,
  timeout: 0,
  reporter: process.env.CI ? [["list"], ["github"]] : "list",
  use: {
    trace: "off",
    ...browserOptions(process.env.UI_CHECK_CHROME),
  },
});
