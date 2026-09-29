import { defaultChromePath, evaluate, navigate, waitFor, withChrome } from "./lib/chrome.mjs";

const baseUrl = process.env.ISLANDS_E2E_BASE_URL;
const username = process.env.ISLANDS_E2E_USERNAME;
const password = process.env.ISLANDS_E2E_PASSWORD;
const chromePath = process.env.ISLANDS_E2E_CHROME ?? defaultChromePath;
const debugPort = Number(process.env.ISLANDS_E2E_DEBUG_PORT ?? 9444);

if (!baseUrl || !username || !password) {
  console.error("ISLANDS_E2E_BASE_URL, ISLANDS_E2E_USERNAME and ISLANDS_E2E_PASSWORD are required");
  process.exit(2);
}

async function sessionCookieFor(user, pass) {
  const response = await fetch(`${baseUrl}/api/auth/login`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ username: user, password: pass }),
  });
  if (!response.ok) throw new Error(`login failed with ${response.status}`);
  const cookie = response.headers.getSetCookie().find((c) => c.startsWith("calibre_session="));
  if (!cookie) throw new Error("login did not set calibre_session");
  return cookie.split(";")[0].split("=")[1];
}

async function openHydrated(page, url) {
  await navigate(page, url);
  await waitFor(page, "document.documentElement.dataset.islands === 'ready'", "islands to hydrate");
}

const scenarios = [
  {
    name: "theme toggle cycles dark -> light -> black -> dark and persists",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      const readState = `({
        attr: document.documentElement.getAttribute('data-theme'),
        stored: localStorage.getItem('calibre-theme'),
        label: document.getElementById('theme-toggle-label').textContent.trim(),
      })`;
      const click = `document.getElementById('global-theme-toggle').click()`;
      const lang = await evaluate(page, "document.documentElement.lang");
      const labels = lang === "fr" ? { light: "Clair", dark: "Sombre" } : { light: "Light", dark: "Dark" };
      const expectations = [
        { attr: "light", stored: "light", label: labels.light },
        { attr: "black", stored: "black", label: "OLED" },
        { attr: null, stored: "dark", label: labels.dark },
      ];
      for (const expected of expectations) {
        await evaluate(page, click);
        await waitFor(page, `${readState}.label === ${JSON.stringify(expected.label)}`, `label ${expected.label}`);
        const state = await evaluate(page, readState);
        if (state.attr !== expected.attr || state.stored !== expected.stored) {
          throw new Error(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(state)}`);
        }
      }
      await evaluate(page, click);
      await openHydrated(page, `${baseUrl}/`);
      await waitFor(page, `document.getElementById('theme-toggle-label').textContent.trim() === ${JSON.stringify(labels.light)}`, "persisted light label after reload");
      const attr = await evaluate(page, "document.documentElement.getAttribute('data-theme')");
      if (attr !== "light") throw new Error(`theme not restored after reload: ${attr}`);
    },
  },
];

async function main() {
  const sessionCookie = await sessionCookieFor(username, password);
  const failures = [];
  await withChrome({ chromePath, debugPort, sessionCookie, baseUrl }, async (page) => {
    const consoleErrors = [];
    page.on((m) => {
      if (m.method === "Runtime.exceptionThrown") consoleErrors.push(m.params.exceptionDetails.text + " " + (m.params.exceptionDetails.exception?.description ?? ""));
    });
    for (const scenario of scenarios) {
      try {
        await scenario.run(page);
        console.log(`PASS ${scenario.name}`);
      } catch (error) {
        failures.push(`${scenario.name}: ${error.message}`);
        console.log(`FAIL ${scenario.name}: ${error.message}`);
      }
    }
    consoleErrors.forEach((e) => failures.push(`uncaught page exception: ${e}`));
  });
  process.exit(failures.length === 0 ? 0 : 1);
}

main().catch((error) => {
  console.error(error);
  process.exit(2);
});
