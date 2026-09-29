import { defaultChromePath, evaluate, navigate, waitFor, withChrome } from "./lib/chrome.mjs";
import { uploadEpub } from "./lib/epub.mjs";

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

const seededBooks = [
  { title: "Zanzibar Chronicles", author: "Ada Quill" },
  { title: "Quokka Tales", author: "Bo Marsh" },
];

const bookTitles = "[...document.querySelectorAll('.book-card .book-title')].map(el => el.textContent.trim()).sort()";
const typeInto = (id, value) => `(() => { const el = document.getElementById(${JSON.stringify(id)}); el.focus(); el.value = ${JSON.stringify(value)}; el.dispatchEvent(new Event('input', { bubbles: true })); })()`;

const textOf = (selector) => `(document.querySelector(${JSON.stringify(selector)})?.textContent ?? '').trim()`;
const isDisplayed = (selector) => `(() => { const el = document.querySelector(${JSON.stringify(selector)}); return !!el && getComputedStyle(el).display !== 'none'; })()`;

const scenarios = [
  {
    name: "live search filters the grid, syncs the address bar and links, and clears",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      await waitFor(page, `${bookTitles}.length === 2`, "both seeded books in the grid");

      await evaluate(page, typeInto("search-input", "quokka"));
      await waitFor(page, `${bookTitles}.length === 1 && ${bookTitles}[0] === 'Quokka Tales'`, "grid filtered to Quokka Tales");
      await waitFor(page, "!document.getElementById('catalog-section').classList.contains('is-searching')", "searching state to end");
      const address = await evaluate(page, "location.search");
      if (address !== "?q=quokka") throw new Error(`address bar not synced: ${address}`);
      const chipHref = await evaluate(page, "document.querySelector('.filter-chips a[href*=\"format=epub\"]').getAttribute('href')");
      if (!chipHref.includes("q=quokka")) throw new Error(`filter chip did not keep the query: ${chipHref}`);
      const sortValue = await evaluate(page, "document.querySelector('#sort-select option').value");
      if (!sortValue.includes("q=quokka")) throw new Error(`sort option did not keep the query: ${sortValue}`);
      if (!(await evaluate(page, isDisplayed("#search-clear-btn")))) throw new Error("clear button hidden while a query is set");

      await evaluate(page, "document.getElementById('search-clear-btn').click()");
      await waitFor(page, `${bookTitles}.length === 2`, "grid restored after clearing");
      if ((await evaluate(page, "location.search")) !== "") throw new Error("query stayed in the address bar after clearing");
      if (await evaluate(page, isDisplayed("#search-clear-btn"))) throw new Error("clear button still visible after clearing");

      await evaluate(page, typeInto("search-input", "zanzibar"));
      await waitFor(page, `${bookTitles}.length === 1`, "grid filtered to Zanzibar Chronicles");
      await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await waitFor(page, `${bookTitles}.length === 2`, "Escape to clear the search");
      if ((await evaluate(page, "document.getElementById('search-input').value")) !== "") throw new Error("Escape left text in the input");

      await evaluate(page, typeInto("search-input", "no-such-book-anywhere"));
      await waitFor(page, `${bookTitles}.length === 0`, "empty result set");
    },
  },
  {
    name: "sort select navigates to the selected ordering",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      await evaluate(page, `(() => { const select = document.getElementById('sort-select'); select.value = [...select.options].find(o => o.value.includes('sort=title_asc')).value; select.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await waitFor(page, "location.search.includes('sort=title_asc')", "navigation to the title_asc ordering");
      await waitFor(page, `${bookTitles}.length === 2`, "grid after sorting");
    },
  },
  {
    name: "auth menu shows the signed-in user, signs out and signs back in",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      await waitFor(page, `${textOf("#auth-btn-label")} === ${JSON.stringify(username)}`, "signed-in username on the auth button");
      await evaluate(page, "document.getElementById('global-auth-btn').click()");
      await waitFor(page, "document.getElementById('auth-modal-dialog').open", "auth dialog to open");
      await waitFor(page, isDisplayed("#auth-logged-in-view"), "logged-in view");
      const role = await evaluate(page, textOf("#auth-display-role"));
      if (!/^(Administrator|Administrateur)$/.test(role)) throw new Error(`unexpected role label: ${role}`);

      await evaluate(page, "document.querySelector('#auth-logged-in-view button').click()");
      await waitFor(page, "!document.getElementById('auth-modal-dialog').open", "dialog to close after sign out");
      await waitFor(page, `/^(Sign in|Connexion)$/.test(${textOf("#auth-btn-label")})`, "signed-out button label");

      await evaluate(page, "document.getElementById('global-auth-btn').click()");
      await waitFor(page, isDisplayed("#auth-logged-out-view"), "login form");
      const beforeToggle = await evaluate(page, textOf("#auth-modal-title"));
      await evaluate(page, "document.getElementById('auth-toggle-mode-btn').click()");
      await waitFor(page, `${textOf("#auth-modal-title")} !== ${JSON.stringify(beforeToggle)}`, "register mode title");
      await evaluate(page, "document.getElementById('auth-toggle-mode-btn').click()");
      await waitFor(page, `${textOf("#auth-modal-title")} === ${JSON.stringify(beforeToggle)}`, "back to login mode");

      await evaluate(page, `(() => {
        const set = (id, value) => { const el = document.getElementById(id); el.value = value; el.dispatchEvent(new Event('input', { bubbles: true })); };
        set('auth-username-input', ${JSON.stringify(username)});
        set('auth-password-input', 'wrong-password-value');
        document.getElementById('auth-login-form').requestSubmit();
      })()`);
      await waitFor(page, isDisplayed("#auth-error-banner"), "error banner after bad credentials");
      if (await evaluate(page, "document.getElementById('auth-modal-dialog').open") !== true) throw new Error("dialog closed despite failed login");

      await evaluate(page, `(() => {
        const el = document.getElementById('auth-password-input');
        el.value = ${JSON.stringify(password)};
        el.dispatchEvent(new Event('input', { bubbles: true }));
        document.getElementById('auth-login-form').requestSubmit();
      })()`);
      await waitFor(page, "!document.getElementById('auth-modal-dialog').open", "dialog to close after login");
      await waitFor(page, `${textOf("#auth-btn-label")} === ${JSON.stringify(username)}`, "username after login");
    },
  },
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
  for (const book of seededBooks) await uploadEpub(baseUrl, sessionCookie, book.title, book.author);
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
