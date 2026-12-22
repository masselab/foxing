import { defineConfig } from "@playwright/test";
import { browserOptions, islandsServer, metadataStandInUrl, uiCheckServer } from "./fixtures.mjs";

const web = process.env.E2E_WEB_BINARY;
const work = process.env.E2E_WORK_DIR;

const quietly = { timeout: 60_000, reuseExistingServer: false, stdout: "ignore", stderr: "pipe" };

const appServer = (server, env = {}) => ({
  ...quietly,
  command: `"${web}"`,
  url: `${server.url}/healthz`,
  cwd: `${work}/${server.name}`,
  env: {
    PORT: new URL(server.url).port,
    DATABASE_URL: `sqlite://${work}/${server.name}/library.db?mode=rwc`,
    LIBRARY_PATH: `${work}/${server.name}/library`,
    PLUGINS_PATH: `${work}/${server.name}/plugins`,
    ISLANDS_PATH: `${work}/islands-pkg`,
    ADMIN_USERNAME: server.username,
    ADMIN_PASSWORD: server.password,
    RUST_LOG: "warn",
    ...env,
  },
});

export default defineConfig({
  testDir: ".",
  outputDir: "test-results/artifacts",
  workers: 1,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [["list"], ["github"]] : "list",
  globalSetup: "./global-setup.mjs",
  use: browserOptions(),
  projects: [
    {
      name: "islands",
      testMatch: ["islands.spec.mjs", "keyboard.spec.mjs"],
      timeout: 90_000,
      use: { baseURL: islandsServer.url, trace: "retain-on-failure" },
    },
    {
      name: "ui-check",
      testMatch: "ui-check.spec.mjs",
      timeout: 0,
      use: { trace: "off" },
    },
  ],
  webServer: web
    ? [
        appServer(islandsServer),
        appServer(uiCheckServer, {
          APP_SECRET: "0".repeat(64),
          OPEN_LIBRARY_URL: metadataStandInUrl,
          OPEN_LIBRARY_COVERS_URL: metadataStandInUrl,
          GOOGLE_BOOKS_URL: metadataStandInUrl,
          GOOGLE_BOOKS_COVERS_URL: metadataStandInUrl,
          GOOGLE_BOOKS_API_KEY: "ui-check",
        }),
        { ...quietly, command: `node metadata-stand-in.mjs ${new URL(metadataStandInUrl).port}`, url: `${metadataStandInUrl}/search.json` },
      ]
    : undefined,
});
