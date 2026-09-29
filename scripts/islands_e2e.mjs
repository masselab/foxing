import { defaultChromePath, evaluate, navigate, waitFor, withChrome } from "./lib/chrome.mjs";
import { buildEpub, uploadEpub } from "./lib/epub.mjs";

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
  { title: "Editable Tome", author: "Cy Vale" },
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
      await waitFor(page, `${bookTitles}.length === ${seededBooks.length}`, "both seeded books in the grid");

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

      await evaluate(page, "document.querySelector('.book-card .cover-wrapper').click()");
      await waitFor(page, "document.querySelector('.book-card dialog').open", "a card injected by the search to open its modal (fragment rehydration)");
      await evaluate(page, "document.querySelector('.book-card .btn-modal-close').click()");

      await evaluate(page, "document.getElementById('search-clear-btn').click()");
      await waitFor(page, `${bookTitles}.length === ${seededBooks.length}`, "grid restored after clearing");
      if ((await evaluate(page, "location.search")) !== "") throw new Error("query stayed in the address bar after clearing");
      if (await evaluate(page, isDisplayed("#search-clear-btn"))) throw new Error("clear button still visible after clearing");

      await evaluate(page, typeInto("search-input", "zanzibar"));
      await waitFor(page, `${bookTitles}.length === 1`, "grid filtered to Zanzibar Chronicles");
      await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await waitFor(page, `${bookTitles}.length === ${seededBooks.length}`, "Escape to clear the search");
      if ((await evaluate(page, "document.getElementById('search-input').value")) !== "") throw new Error("Escape left text in the input");

      await evaluate(page, typeInto("search-input", "no-such-book-anywhere"));
      await waitFor(page, `${bookTitles}.length === 0`, "empty result set");
    },
  },
  {
    name: "book card opens its modal, edits metadata inline and persists it",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      const byTitle = `[...document.querySelectorAll('.book-card')].find(c => c.querySelector('.book-title').textContent.trim() === 'Editable Tome')`;
      await waitFor(page, `!!(${byTitle})`, "the Editable Tome card");
      const bookId = await evaluate(page, `${byTitle}.dataset.bookId`);
      const card = `document.querySelector('.book-card[data-book-id="${bookId}"]')`;
      await evaluate(page, `${card}.querySelector('.cover-wrapper').click()`);
      await waitFor(page, `${card}.querySelector('dialog').open`, "the details modal to open");
      if ((await evaluate(page, `${card}.querySelector('.modal-title').textContent.trim()`)) !== "Editable Tome") throw new Error("modal title mismatch");
      if (await evaluate(page, isDisplayed(`#modal-edit-${bookId}`))) throw new Error("edit pane visible before pressing edit");

      await evaluate(page, `${card}.querySelector('.btn-edit-toggle').click()`);
      await waitFor(page, isDisplayed(`#modal-edit-${bookId}`), "edit pane");
      await waitFor(page, `document.activeElement && document.activeElement.id === 'edit-title-${bookId}'`, "title input focus");

      const setField = (id, value) => `(() => { const el = document.getElementById(${JSON.stringify(id)}); el.value = ${JSON.stringify(value)}; el.dispatchEvent(new Event('input', { bubbles: true })); })()`;
      await evaluate(page, setField(`edit-title-${bookId}`, "Rewritten Tome"));
      await evaluate(page, setField(`edit-author-${bookId}`, "Dana Reed"));
      await evaluate(page, setField(`edit-desc-${bookId}`, "A freshly written synopsis."));
      await evaluate(page, `${card}.querySelector('.btn-save-metadata').click()`);

      await waitFor(page, `${card}.querySelector('.book-title').textContent.trim() === 'Rewritten Tome'`, "card title update");
      await waitFor(page, `${card}.querySelector('.book-author').textContent.trim() === 'Dana Reed'`, "card author update");
      await waitFor(page, `${card}.querySelector('.book-desc-preview')?.textContent.trim() === 'A freshly written synopsis.'`, "card description preview");
      await waitFor(page, `${card}.querySelector('.modal-title').textContent.trim() === 'Rewritten Tome'`, "modal title update");
      await waitFor(page, `${card}.querySelector('.synopsis-text')?.textContent.trim() === 'A freshly written synopsis.'`, "modal synopsis update");
      await waitFor(page, `!(${isDisplayed(`#modal-edit-${bookId}`)})`, "edit pane to close after saving");

      await openHydrated(page, `${baseUrl}/`);
      await waitFor(page, `${bookTitles}.includes('Rewritten Tome')`, "the edit to persist across a reload");
    },
  },
  {
    name: "book card refuses to save a blank title",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      const dialogs = [];
      page.on((m) => {
        if (m.method === "Page.javascriptDialogOpening") dialogs.push(m.params.message);
      });
      await page.send("Page.enable");
      const card = `[...document.querySelectorAll('.book-card')].find(c => c.querySelector('.book-title').textContent.trim() === 'Rewritten Tome')`;
      await evaluate(page, `${card}.querySelector('.cover-wrapper').click()`);
      await evaluate(page, `${card}.querySelector('.btn-edit-toggle').click()`);
      const bookId = await evaluate(page, `${card}.dataset.bookId`);
      await evaluate(page, `(() => { const el = document.getElementById('edit-title-${bookId}'); el.value = '   '; el.dispatchEvent(new Event('input', { bubbles: true })); })()`);
      const dialogSeen = new Promise((resolve) => page.on((m) => m.method === "Page.javascriptDialogOpening" && resolve(m.params.message)));
      const clickPromise = evaluate(page, `${card}.querySelector('.btn-save-metadata').click()`);
      const message = await Promise.race([dialogSeen, new Promise((r) => setTimeout(() => r(null), 3000))]);
      await page.send("Page.handleJavaScriptDialog", { accept: true }).catch(() => {});
      await clickPromise.catch(() => {});
      if (!message || !/title/i.test(message) && !/titre/i.test(message)) throw new Error(`no blank-title alert, got: ${message}`);
      if ((await evaluate(page, `${card}.querySelector('.book-title').textContent.trim()`)) !== "Rewritten Tome") throw new Error("title changed despite validation");
    },
  },
  {
    name: "compress button reports the saving and locks itself",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      const card = `[...document.querySelectorAll('.book-card')].find(c => c.querySelector('.book-title').textContent.trim() === 'Zanzibar Chronicles')`;
      await evaluate(page, `${card}.querySelector('.cover-wrapper').click()`);
      await evaluate(page, `${card}.querySelector('.btn-compress-modal').click()`);
      await waitFor(page, `${card}.querySelector('.btn-compress-modal').textContent.includes('✅')`, "compression result", 15000);
      if (!(await evaluate(page, `${card}.querySelector('.btn-compress-modal').disabled`))) throw new Error("compress button not disabled after completion");
    },
  },
  {
    name: "send to e-reader opens the shared picker, lists devices and reports failures",
    async run(page) {
      const create = await fetch(`${baseUrl}/api/devices`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Cookie: `calibre_session=${await sessionCookieFor(username, password)}` },
        body: JSON.stringify({ name: "Test Kindle", email: "reader@kindle.com", kind: "kindle" }),
      });
      if (!create.ok) throw new Error(`device creation failed: ${create.status} ${await create.text()}`);

      await openHydrated(page, `${baseUrl}/`);
      const card = `[...document.querySelectorAll('.book-card')].find(c => c.querySelector('.book-title').textContent.trim() === 'Quokka Tales')`;
      await evaluate(page, `${card}.querySelector('.cover-wrapper').click()`);
      await evaluate(page, `${card}.querySelector('.btn-send-modal').click()`);
      await waitFor(page, "document.getElementById('device-picker-dialog').open", "the device picker to open");
      await waitFor(page, `${textOf("#device-picker-book-title")} === 'Quokka Tales'`, "book title in the picker");
      await waitFor(page, "document.querySelectorAll('input[name=target_device_email]').length === 2", "device radios plus the custom choice");
      if (!(await evaluate(page, "document.querySelector('input[name=target_device_email]').checked"))) throw new Error("first device is not preselected");
      if (await evaluate(page, isDisplayed("#custom-email-wrapper"))) throw new Error("custom email field visible before choosing it");

      await evaluate(page, "document.querySelector('input[name=target_device_email][value=__custom__]').click()");
      await waitFor(page, isDisplayed("#custom-email-wrapper"), "custom email field");
      await evaluate(page, "document.querySelector('input[name=target_device_email]').click()");
      await waitFor(page, `!(${isDisplayed("#custom-email-wrapper")})`, "custom email field to hide again");

      await evaluate(page, "document.getElementById('btn-submit-send-device').click()");
      await waitFor(page, `${textOf("#device-picker-status")}.length > 0 && ${isDisplayed("#device-picker-status")}`, "a send status");
      await waitFor(page, `/Retry|Réessayer|Sent successfully|Envoyé avec succès/.test(document.getElementById('device-picker-status').textContent + document.getElementById('btn-submit-send-device').textContent)`, "a final send outcome", 15000);
      await evaluate(page, "document.querySelector('#device-picker-dialog .btn-modal-close').click()");
      await waitFor(page, "!document.getElementById('device-picker-dialog').open", "the picker to close");
    },
  },
  {
    name: "drop zone appears while dragging and uploads a dropped ebook",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      const before = await evaluate(page, `${bookTitles}.length`);
      await evaluate(page, "window.dispatchEvent(new DragEvent('dragenter', { bubbles: true, cancelable: true }))");
      await waitFor(page, isDisplayed("#upload-dropzone"), "the drop overlay");
      await evaluate(page, "window.dispatchEvent(new DragEvent('dragleave', { bubbles: true, cancelable: true }))");
      await waitFor(page, `!(${isDisplayed("#upload-dropzone")})`, "the drop overlay to hide");

      const epub = buildEpub("Dropped Volume", "Eli Frost").toString("base64");
      await evaluate(page, `(() => {
        const bytes = Uint8Array.from(atob(${JSON.stringify(epub)}), c => c.charCodeAt(0));
        const transfer = new DataTransfer();
        transfer.items.add(new File([bytes], 'dropped.epub', { type: 'application/epub+zip' }));
        window.dispatchEvent(new DragEvent('dragenter', { bubbles: true, cancelable: true, dataTransfer: transfer }));
        window.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
      })()`);
      await waitFor(page, `${bookTitles}.includes('Dropped Volume')`, "the dropped ebook to appear in the catalog", 15000);
      const after = await evaluate(page, `${bookTitles}.length`);
      if (after !== before + 1) throw new Error(`expected ${before + 1} books after the drop, got ${after}`);
    },
  },
  {
    name: "add book button opens the native file chooser",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      await page.send("Page.setInterceptFileChooserDialog", { enabled: true });
      const opened = new Promise((resolve) => page.on((m) => m.method === "Page.fileChooserOpened" && resolve(true)));
      const { x, y } = await evaluate(page, "(() => { const r = document.querySelector('.btn-upload-trigger').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()");
      await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
      await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
      const result = await Promise.race([opened, new Promise((r) => setTimeout(() => r(false), 4000))]);
      await page.send("Page.setInterceptFileChooserDialog", { enabled: false });
      if (!result) throw new Error("clicking the add-book button did not open a file chooser");
    },
  },
  {
    name: "delete buttons ask for confirmation before removing a device",
    async run(page) {
      const cookie = await sessionCookieFor(username, password);
      const create = await fetch(`${baseUrl}/api/devices`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Cookie: `calibre_session=${cookie}` },
        body: JSON.stringify({ name: "Doomed Kobo", email: "doomed@kobo.com", kind: "kobo" }),
      });
      if (!create.ok) throw new Error(`device creation failed: ${create.status}`);

      await openHydrated(page, `${baseUrl}/settings/devices`);
      const cardSelector = ".device-card";
      const doomedCard = `[...document.querySelectorAll('${cardSelector}')].find(c => c.textContent.includes('Doomed Kobo'))`;
      await waitFor(page, `!!(${doomedCard})`, "the Doomed Kobo card");

      const answerNextDialog = (accept) => new Promise((resolve) => {
        let answered = false;
        page.on((m) => {
          if (m.method === "Page.javascriptDialogOpening" && !answered) {
            answered = true;
            page.send("Page.handleJavaScriptDialog", { accept }).then(() => resolve(m.params.message), () => resolve(m.params.message));
          }
        });
      });
      const declined = answerNextDialog(false);
      evaluate(page, `${doomedCard}.querySelector('button[type=submit]').click()`).catch(() => {});
      const declinedMessage = await Promise.race([declined, new Promise((r) => setTimeout(() => r(null), 4000))]);
      if (!declinedMessage) throw new Error("no confirmation dialog was shown");
      await new Promise((r) => setTimeout(r, 500));
      if (!(await evaluate(page, `!!(${doomedCard})`))) throw new Error("device removed although the confirmation was declined");

      const accepted = answerNextDialog(true);
      evaluate(page, `${doomedCard}.querySelector('button[type=submit]').click()`).catch(() => {});
      await accepted;
      await waitFor(page, `!(${doomedCard})`, "the device to disappear after confirming", 10000);
    },
  },
  {
    name: "sort select navigates to the selected ordering",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      await evaluate(page, `(() => { const select = document.getElementById('sort-select'); select.value = [...select.options].find(o => o.value.includes('sort=title_asc')).value; select.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await waitFor(page, "location.search.includes('sort=title_asc')", "navigation to the title_asc ordering");
      const inDomOrder = "[...document.querySelectorAll('.book-card .book-title')].map(el => el.textContent.trim().toLowerCase())";
      await waitFor(
        page,
        `(() => { const titles = ${inDomOrder}; return titles.length >= ${seededBooks.length} && titles.every((t, i) => i === 0 || titles[i - 1] <= t); })()`,
        "cards in ascending title order",
      );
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
