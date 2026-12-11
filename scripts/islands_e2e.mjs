import { defaultChromePath, evaluate, navigate, waitFor, withChrome } from "./lib/chrome.mjs";
import { buildEpub, uploadEpub } from "./lib/epub.mjs";

const baseUrl = process.env.ISLANDS_E2E_BASE_URL;
const username = process.env.ISLANDS_E2E_USERNAME;
const password = process.env.ISLANDS_E2E_PASSWORD;
const chromePath = process.env.ISLANDS_E2E_CHROME ?? defaultChromePath;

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
  const cookie = response.headers.getSetCookie().find((c) => c.startsWith("foxing_session="));
  if (!cookie) throw new Error("login did not set foxing_session");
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
  { title: "Serial Saga", author: "Di Ashe", chapters: 3 },
  { title: "Broken Opening", author: "Ev Rook", chapters: 3, firstChapter: Buffer.from([0x3c, 0x70, 0x3e, 0xff, 0xfe, 0x3c, 0x2f, 0x70, 0x3e]) },
  { title: "Linked Saga", author: "Fa Lynn", chapters: 3, firstChapter: '<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Linked Saga chapter 1</h1><p><a id="to-second" href="ch2.xhtml">Read on</a></p></body></html>' },
  { title: "Painted Pages", author: "Gil Hue", chapters: 2, firstChapter: '<html xmlns="http://www.w3.org/1999/xhtml"><head><style>h1, p { color: #ffffff; background-color: #000000; } @media (prefers-color-scheme: dark) { body, h1, p, span { color: #fefefe; } }</style></head><body><h1 id="styled-title">Painted Pages chapter 1</h1><p id="styled-text">Body <span id="styled-span" style="color: #ffff00">text</span> and <a id="styled-link" href="ch2.xhtml"><em>a link</em></a></p></body></html>' },
];
const seededFiles = new Map();

const bookTitles = "[...document.querySelectorAll('.book-card .book-title')].map(el => el.textContent.trim()).sort()";
const typeInto = (id, value) => `(() => { const el = document.getElementById(${JSON.stringify(id)}); el.focus(); el.value = ${JSON.stringify(value)}; el.dispatchEvent(new Event('input', { bubbles: true })); })()`;

const textOf = (selector) => `(document.querySelector(${JSON.stringify(selector)})?.textContent ?? '').trim()`;
const isDisplayed = (selector) => `(() => { const el = document.querySelector(${JSON.stringify(selector)}); return !!el && getComputedStyle(el).display !== 'none'; })()`;

async function inReaderFrame(page, expression) {
  const { targetInfos } = await page.send("Target.getTargets");
  const frame = targetInfos.find((info) => info.type === "iframe" && info.url.includes("/reader-content/"));
  if (!frame) return evaluate(page, `(() => { const doc = document.getElementById('epub-frame')?.contentDocument; return doc ? (() => { const document = doc; return ${expression}; })() : null; })()`);
  const { sessionId } = await page.send("Target.attachToTarget", { targetId: frame.targetId, flatten: true });
  try {
    const { result } = await page.send("Runtime.evaluate", { expression, returnByValue: true }, sessionId);
    return result.value ?? null;
  } finally {
    await page.send("Target.detachFromTarget", { sessionId }).catch(() => {});
  }
}

async function waitForFrameText(page, text, what) {
  const deadline = Date.now() + 8000;
  let seen = "";
  while (Date.now() < deadline) {
    seen = (await inReaderFrame(page, "document.body ? document.body.innerText : ''").catch(() => "")) ?? "";
    if (seen.includes(text)) return;
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`${what}: the frame showed ${JSON.stringify(seen.slice(0, 200))}`);
}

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
    name: "clearing right after typing cancels the pending debounced search",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      await waitFor(page, `${bookTitles}.length === ${seededBooks.length}`, "the full grid");
      await evaluate(page, typeInto("search-input", "quokka"));
      await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await new Promise((resolve) => setTimeout(resolve, 900));
      const state = await evaluate(page, `JSON.stringify({ search: location.search, input: document.getElementById('search-input').value, cards: ${bookTitles}.length })`);
      const parsed = JSON.parse(state);
      if (parsed.search !== "" || parsed.input !== "" || parsed.cards !== seededBooks.length) {
        throw new Error(`stale debounced search survived the clear: ${state}`);
      }
    },
  },
  {
    name: "repeated live searches release the cards they replace",
    async run(page) {
      const swaps = 40;
      const nodeSlack = 150;
      const listenerSlack = 20;
      const swapTo = async (query, expectedCount) => {
        await evaluate(page, "document.getElementById('catalog-section').dataset.stale = 'true'");
        await evaluate(page, typeInto("search-input", query));
        await waitFor(
          page,
          `(() => { const s = document.getElementById('catalog-section'); return !s.dataset.stale && !s.classList.contains('is-searching') && ${bookTitles}.length === ${expectedCount}; })()`,
          `search swap to "${query}"`,
        );
      };
      const measure = async () => {
        await page.send("HeapProfiler.enable");
        for (let pass = 0; pass < 3; pass += 1) await page.send("HeapProfiler.collectGarbage");
        const { nodes, jsEventListeners } = await page.send("Memory.getDOMCounters");
        return { nodes, listeners: jsEventListeners };
      };

      await openHydrated(page, `${baseUrl}/`);
      await waitFor(page, `${bookTitles}.length === ${seededBooks.length}`, "the full grid");
      const baseline = await measure();
      for (let swap = 0; swap < swaps / 2; swap += 1) {
        await swapTo("quokka", 1);
        await swapTo("", seededBooks.length);
      }
      const after = await measure();
      await page.send("HeapProfiler.disable");
      console.log(`  dom counters after ${swaps} swaps: nodes ${baseline.nodes} -> ${after.nodes}, listeners ${baseline.listeners} -> ${after.listeners}`);

      await evaluate(page, "document.querySelector('.book-card .cover-wrapper').click()");
      await waitFor(page, "document.querySelector('.book-card dialog').open", "a card from the last swap to open its modal");
      await evaluate(page, "document.querySelector('.book-card .btn-modal-close').click()");

      if (after.nodes > baseline.nodes + nodeSlack) {
        throw new Error(`DOM nodes grew from ${baseline.nodes} to ${after.nodes} over ${swaps} swaps`);
      }
      if (after.listeners > baseline.listeners + listenerSlack) {
        throw new Error(`event listeners grew from ${baseline.listeners} to ${after.listeners} over ${swaps} swaps`);
      }
    },
  },
  {
    name: "live search reports a lost connection and sends an expired session to the login page",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      await waitFor(page, `${bookTitles}.length === ${seededBooks.length}`, "the full grid");

      await page.send("Network.emulateNetworkConditions", { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
      try {
        await evaluate(page, typeInto("search-input", "quokka"));
        await waitFor(page, isDisplayed(".search-island [role=alert]"), "the search failure message");
      } finally {
        await page.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
      }
      const message = await evaluate(page, textOf(".search-island [role=alert]"));
      if (!/Search failed|La recherche a échoué/.test(message)) throw new Error(`unexpected failure message: ${message}`);
      if (await evaluate(page, "document.getElementById('catalog-section').classList.contains('is-searching')")) {
        throw new Error("catalog stayed in the searching state after a failure");
      }
      await evaluate(page, typeInto("search-input", "zanzibar"));
      await waitFor(page, `${bookTitles}.length === 1 && !document.querySelector('.search-island [role=alert]')`, "a successful search to clear the failure message");

      const origin = new URL(baseUrl);
      const cookies = await page.send("Network.getCookies", { urls: [baseUrl] });
      const session = cookies.cookies.find((c) => c.name === "foxing_session");
      if (!session) throw new Error("no session cookie to expire");
      await page.send("Network.deleteCookies", { name: "foxing_session", domain: origin.hostname, path: "/" });
      try {
        await evaluate(page, typeInto("search-input", "quokka"));
        await waitFor(page, "location.pathname === '/login'", "the expired session to land on the login page");
        const next = await evaluate(page, "new URLSearchParams(location.search).get('next')");
        if (next !== "/?q=zanzibar") throw new Error(`login page lost the catalog address: ${next}`);
      } finally {
        await page.send("Network.setCookie", { name: "foxing_session", value: session.value, domain: origin.hostname, path: "/" });
      }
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
      await waitFor(page, `${card}.querySelector('.synopsis-text')?.textContent.trim() === 'A freshly written synopsis.'`, "book sheet description");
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
      await waitFor(page, `${card}.querySelector('.btn-compress-modal').classList.contains('is-success')`, "compression result", 15000);
      if (!(await evaluate(page, `${card}.querySelector('.btn-compress-modal').disabled`))) throw new Error("compress button not disabled after completion");
    },
  },
  {
    name: "send to e-reader opens the shared picker, lists devices and reports a missing SMTP server",
    async run(page) {
      const create = await fetch(`${baseUrl}/api/devices`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Cookie: `foxing_session=${await sessionCookieFor(username, password)}` },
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
      await waitFor(page, `${isDisplayed("#device-picker-smtp-missing")} && /SMTP/.test(${textOf("#device-picker-smtp-missing")})`, "the no-SMTP outcome", 15000);
      if (/Sent successfully|Envoyé avec succès/.test(await evaluate(page, textOf("#device-picker-status")))) throw new Error("the picker claims a delivery without SMTP");
      if (!(await evaluate(page, "!!document.querySelector('#device-picker-smtp-missing a[href=\"/settings/smtp\"]')"))) throw new Error("no link to the SMTP settings");
      await evaluate(page, "document.querySelector('#device-picker-dialog .btn-modal-close').click()");
      await waitFor(page, "!document.getElementById('device-picker-dialog').open", "the picker to close");
    },
  },
  {
    name: "drop zone appears while dragging and uploads a dropped ebook",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      const before = await evaluate(page, `${bookTitles}.length`);
      await evaluate(page, `(() => {
        const text = new DataTransfer();
        text.setData('text/plain', 'not a file');
        window.dispatchEvent(new DragEvent('dragenter', { bubbles: true, cancelable: true, dataTransfer: text }));
      })()`);
      await new Promise((r) => setTimeout(r, 200));
      if (await evaluate(page, isDisplayed("#upload-dropzone"))) throw new Error("dragging text showed the drop overlay");
      await evaluate(page, "window.dispatchEvent(new DragEvent('dragleave', { bubbles: true, cancelable: true }))");
      const fileDrag = (type) => `(() => {
        const transfer = new DataTransfer();
        transfer.items.add(new File(['x'], 'probe.epub', { type: 'application/epub+zip' }));
        window.dispatchEvent(new DragEvent('${type}', { bubbles: true, cancelable: true, dataTransfer: transfer }));
      })()`;
      await evaluate(page, fileDrag("dragenter"));
      await waitFor(page, isDisplayed("#upload-dropzone"), "the drop overlay");
      await evaluate(page, fileDrag("dragleave"));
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
        headers: { "Content-Type": "application/json", Cookie: `foxing_session=${cookie}` },
        body: JSON.stringify({ name: "Doomed Kobo", email: "doomed@kobo.com", kind: "kobo" }),
      });
      if (!create.ok) throw new Error(`device creation failed: ${create.status}`);

      await openHydrated(page, `${baseUrl}/settings/devices`);
      const cardSelector = ".device-card";
      const doomedCard = `[...document.querySelectorAll('${cardSelector}')].find(c => c.textContent.includes('Doomed Kobo'))`;
      await waitFor(page, `!!(${doomedCard})`, "the Doomed Kobo card");
      await waitFor(page, `${doomedCard}.querySelector('button[type=submit]').disabled === false`, "the delete button to become active after hydration");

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
    name: "reader navigates chapters, cycles themes, zooms and remembers preferences",
    async run(page) {
      const fileId = seededFiles.get("Serial Saga");
      if (!fileId) throw new Error("no file id recorded for the Serial Saga fixture");
      await openHydrated(page, `${baseUrl}/reader/${fileId}`);
      const frameSrc = "document.getElementById('epub-frame').getAttribute('src')";
      const label = textOf("#chapter-label");
      await waitFor(page, `${label} === '1 / 3'`, "initial chapter label");

      await evaluate(page, "document.getElementById('next-btn').click()");
      await waitFor(page, `${label} === '2 / 3' && ${frameSrc}.includes('/chapter-html/1')`, "second chapter");
      await evaluate(page, "document.getElementById('next-bottom-btn').click()");
      await waitFor(page, `${label} === '3 / 3' && ${textOf("#chapter-label-bottom")} === '3 / 3'`, "third chapter, both labels");
      await evaluate(page, "document.getElementById('next-btn').click()");
      await new Promise((r) => setTimeout(r, 300));
      if ((await evaluate(page, label)) !== "3 / 3") throw new Error("navigated past the last chapter");

      await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowLeft", code: "ArrowLeft", windowsVirtualKeyCode: 37 });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowLeft", code: "ArrowLeft", windowsVirtualKeyCode: 37 });
      await waitFor(page, `${label} === '2 / 3'`, "ArrowLeft to go back one chapter");

      await evaluate(page, "document.getElementById('theme-btn').click()");
      await waitFor(page, `${frameSrc}.includes('theme=sepia') && document.getElementById('epub-viewport').classList.contains('theme-sepia')`, "sepia theme");
      await evaluate(page, "document.getElementById('zoom-in-btn').click()");
      await waitFor(page, `${frameSrc}.includes('font=20')`, "font size 20");
      await evaluate(page, "document.getElementById('zoom-out-btn').click(); document.getElementById('zoom-out-btn').click();");
      await waitFor(page, `${frameSrc}.includes('font=16')`, "font size 16");
      const stored = await evaluate(page, "localStorage.getItem('foxing-reader-prefs')");
      if (!stored || !stored.includes('"sepia"') || !stored.includes('16')) throw new Error(`preferences not persisted: ${stored}`);

      await openHydrated(page, `${baseUrl}/reader/${fileId}`);
      await waitFor(page, `${frameSrc}.includes('theme=sepia') && ${frameSrc}.includes('font=16')`, "saved preferences restored after reload");
      await waitFor(page, "document.getElementById('epub-viewport').classList.contains('theme-sepia')", "saved theme applied to the viewport");
    },
  },
  {
    name: "every reader theme overrides the book's own colours, even in dark mode",
    async run(page) {
      const fileId = seededFiles.get("Painted Pages");
      if (!fileId) throw new Error("no file id recorded for the Painted Pages fixture");
      await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
      try {
        await evaluate(page, "localStorage.removeItem('foxing-reader-prefs')");
        await openHydrated(page, `${baseUrl}/reader/${fileId}`);
        const frameSrc = "document.getElementById('epub-frame').getAttribute('src')";
        const palettes = [
          { theme: "dark", background: "rgb(17, 19, 24)", text: "rgb(226, 226, 233)", link: "rgb(168, 199, 250)" },
          { theme: "sepia", background: "rgb(244, 236, 216)", text: "rgb(91, 70, 54)", link: "rgb(139, 94, 60)" },
          { theme: "light", background: "rgb(252, 252, 252)", text: "rgb(26, 26, 26)", link: "rgb(26, 86, 219)" },
        ];
        const probe = `JSON.stringify((() => { const c = (id, prop) => getComputedStyle(document.getElementById(id))[prop]; return { body: getComputedStyle(document.body).backgroundColor, title: c('styled-title', 'color'), titleFill: c('styled-title', 'webkitTextFillColor'), titleBg: c('styled-title', 'backgroundColor'), text: c('styled-text', 'color'), span: c('styled-span', 'color'), link: c('styled-link', 'color'), linkChild: getComputedStyle(document.querySelector('#styled-link em')).color }; })())`;
        for (const [index, palette] of palettes.entries()) {
          if (index > 0) await evaluate(page, "document.getElementById('theme-btn').click()");
          await waitFor(page, `${frameSrc}.includes('theme=${palette.theme}') && document.getElementById('epub-viewport').classList.contains('theme-${palette.theme}')`, `${palette.theme} theme`);
          await waitForFrameText(page, "Painted Pages chapter 1", `the styled chapter in the ${palette.theme} theme`);
          const deadline = Date.now() + 8000;
          let seen = null;
          const expected = { body: palette.background, title: palette.text, titleFill: palette.text, titleBg: "rgba(0, 0, 0, 0)", text: palette.text, span: palette.text, link: palette.link, linkChild: palette.link };
          while (Date.now() < deadline) {
            seen = JSON.parse((await inReaderFrame(page, probe).catch(() => null)) ?? "null");
            if (seen && Object.entries(expected).every(([key, value]) => seen[key] === value)) break;
            await new Promise((r) => setTimeout(r, 150));
          }
          if (!seen || !Object.entries(expected).every(([key, value]) => seen[key] === value)) {
            throw new Error(`${palette.theme} theme colours: expected ${JSON.stringify(expected)}, saw ${JSON.stringify(seen)}`);
          }
        }
      } finally {
        await page.send("Emulation.setEmulatedMedia", { features: [] });
        await evaluate(page, "localStorage.removeItem('foxing-reader-prefs')");
      }
    },
  },
  {
    name: "reader counter and Next follow a link opened inside the chapter",
    async run(page) {
      const fileId = seededFiles.get("Linked Saga");
      if (!fileId) throw new Error("no file id recorded for the Linked Saga fixture");
      await openHydrated(page, `${baseUrl}/reader/${fileId}`);
      const frameSrc = "document.getElementById('epub-frame').getAttribute('src')";
      const label = textOf("#chapter-label");
      const bottomLabel = textOf("#chapter-label-bottom");
      await waitFor(page, `${label} === '1 / 3'`, "initial chapter label");
      await waitForFrameText(page, "Linked Saga chapter 1", "first chapter in the frame");

      await inReaderFrame(page, "document.getElementById('to-second').click()");
      await waitForFrameText(page, "Linked Saga chapter 2", "the linked chapter in the frame");
      await waitFor(page, `${label} === '2 / 3' && ${bottomLabel} === '2 / 3'`, "both counters to follow the in-chapter link");

      const srcBeforeTheme = await evaluate(page, frameSrc);
      await evaluate(page, "document.getElementById('theme-btn').click()");
      await waitFor(page, `${frameSrc} !== ${JSON.stringify(srcBeforeTheme)} && ${frameSrc}.includes('/chapter-html/1')`, "a theme change to keep the linked chapter");
      await waitForFrameText(page, "Linked Saga chapter 2", "the linked chapter after the theme change");
      await new Promise((r) => setTimeout(r, 300));
      if ((await evaluate(page, label)) !== "2 / 3") throw new Error("the counter left the linked chapter after a theme change");

      await evaluate(page, "document.getElementById('next-btn').click()");
      await waitFor(page, `${label} === '3 / 3' && ${frameSrc}.includes('/chapter-html/2')`, "Next after the link to open chapter 3");
      await waitForFrameText(page, "Linked Saga chapter 3", "chapter 3 in the frame");

      await evaluate(page, "document.getElementById('prev-bottom-btn').click()");
      await evaluate(page, "document.getElementById('prev-bottom-btn').click()");
      await waitFor(page, `${label} === '1 / 3' && ${frameSrc}.includes('/chapter-html/0')`, "Previous twice to return to chapter 1");
      await waitForFrameText(page, "Linked Saga chapter 1", "chapter 1 again in the frame");
      await new Promise((r) => setTimeout(r, 300));
      if ((await evaluate(page, label)) !== "1 / 3") throw new Error("a stale frame load moved the counter after Previous");
    },
  },
  {
    name: "reader counts chapters from the spine and moves past an unreadable first chapter",
    async run(page) {
      const fileId = seededFiles.get("Broken Opening");
      if (!fileId) throw new Error("no file id recorded for the Broken Opening fixture");
      await openHydrated(page, `${baseUrl}/reader/${fileId}`);
      const frameSrc = "document.getElementById('epub-frame').getAttribute('src')";
      const label = textOf("#chapter-label");
      await waitFor(page, `${label} === '1 / 3'`, "a three-chapter label although chapter 1 cannot be read");
      await evaluate(page, "document.getElementById('next-btn').click()");
      await waitFor(page, `${label} === '2 / 3' && ${frameSrc}.includes('/chapter-html/1')`, "Next to reach chapter 2");
    },
  },
  {
    name: "edit dialog explains an overlong title in the page language",
    async run(page) {
      const origin = new URL(baseUrl);
      const expected = {
        en: "Could not update the metadata: the title is longer than 512 characters.",
        fr: "Erreur lors de la mise à jour des métadonnées : le titre dépasse 512 caractères.",
      };
      try {
        for (const [language, message] of Object.entries(expected)) {
          await navigate(page, `${baseUrl}/set-language?lang=${language}&return_to=/`);
          await waitFor(page, `document.documentElement.lang === '${language}' && document.documentElement.dataset.islands === 'ready'`, `the ${language} catalog`);
          const card = `[...document.querySelectorAll('.book-card')].find(c => c.querySelector('.book-title').textContent.trim() === 'Zanzibar Chronicles')`;
          await waitFor(page, `!!(${card})`, "the Zanzibar Chronicles card");
          const bookId = await evaluate(page, `${card}.dataset.bookId`);
          await evaluate(page, `${card}.querySelector('.cover-wrapper').click()`);
          await evaluate(page, `${card}.querySelector('.btn-edit-toggle').click()`);
          await waitFor(page, isDisplayed(`#modal-edit-${bookId}`), "edit pane");
          await evaluate(page, typeInto(`edit-title-${bookId}`, "Z".repeat(513)));
          const dialogSeen = new Promise((resolve) => page.on((m) => m.method === "Page.javascriptDialogOpening" && resolve(m.params.message)));
          const clickPromise = evaluate(page, `${card}.querySelector('.btn-save-metadata').click()`);
          const seen = await Promise.race([dialogSeen, new Promise((r) => setTimeout(() => r(null), 5000))]);
          await page.send("Page.handleJavaScriptDialog", { accept: true }).catch(() => {});
          await clickPromise.catch(() => {});
          if (seen !== message) throw new Error(`${language} alert was ${JSON.stringify(seen)}, expected ${JSON.stringify(message)}`);
          if ((await evaluate(page, `${card}.querySelector('.book-title').textContent.trim()`)) !== "Zanzibar Chronicles") throw new Error("title changed despite the refusal");
        }
      } finally {
        await page.send("Network.deleteCookies", { name: "foxing_lang", domain: origin.hostname, path: "/" });
      }
    },
  },
  {
    name: "reader frame shows a translated page for an unreadable chapter",
    async run(page) {
      const fileId = seededFiles.get("Broken Opening");
      if (!fileId) throw new Error("no file id recorded for the Broken Opening fixture");
      const origin = new URL(baseUrl);
      const expected = {
        en: "This chapter cannot be read from the book.",
        fr: "Ce chapitre ne peut pas être lu dans ce livre.",
      };
      const frameText = async () => (await inReaderFrame(page, "document.body ? document.body.innerText : ''")) ?? "";
      try {
        for (const [language, message] of Object.entries(expected)) {
          await navigate(page, `${baseUrl}/set-language?lang=${language}&return_to=/reader/${fileId}`);
          await waitFor(page, `document.documentElement.lang === '${language}' && document.documentElement.dataset.islands === 'ready'`, `the ${language} reader`);
          const deadline = Date.now() + 8000;
          let text = "";
          while (Date.now() < deadline && !text.includes(message)) {
            text = await frameText().catch(() => "");
            await new Promise((r) => setTimeout(r, 200));
          }
          if (!text.includes(message)) throw new Error(`${language} frame showed ${JSON.stringify(text.slice(0, 300))}`);
          if (text.includes('{"error"')) throw new Error(`${language} frame still shows JSON: ${text.slice(0, 300)}`);
        }
      } finally {
        await page.send("Network.deleteCookies", { name: "foxing_lang", domain: origin.hostname, path: "/" });
      }
    },
  },
  {
    name: "smtp test panel validates input and reports a failed connection",
    async run(page) {
      await openHydrated(page, `${baseUrl}/settings/smtp`);
      await page.send("Page.enable");
      const dialogSeen = new Promise((resolve) => page.on((m) => m.method === "Page.javascriptDialogOpening" && resolve(m.params.message)));
      evaluate(page, "document.getElementById('btn-run-smtp-test').click()").catch(() => {});
      const message = await Promise.race([dialogSeen, new Promise((r) => setTimeout(() => r(null), 3000))]);
      await page.send("Page.handleJavaScriptDialog", { accept: true }).catch(() => {});
      if (!message) throw new Error("no validation alert when neither recipient nor sender email is set");

      await evaluate(page, `(() => {
        const set = (id, value) => { const el = document.getElementById(id); el.value = value; el.dispatchEvent(new Event('input', { bubbles: true })); };
        set('smtp_host', '127.0.0.1');
        set('smtp_port', '9');
        set('smtp_username', 'nobody');
        set('smtp_password', 'secret');
        set('smtp_sender_email', 'sender@example.com');
        set('test_recipient_input', 'someone@example.com');
        document.getElementById('btn-run-smtp-test').click();
      })()`);
      await waitFor(page, `${isDisplayed("#smtp-test-result")}`, "the test status area");
      await waitFor(page, `/Échec|Failed/.test(document.getElementById('smtp-test-result').textContent)`, "a failure report from the unreachable server", 20000);
      await waitFor(page, "!document.getElementById('btn-run-smtp-test').disabled", "the test button to unlock");
    },
  },
  {
    name: "opds portal shows absolute addresses and copies the feed url",
    async run(page) {
      await page.send("Browser.grantPermissions", { permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"], origin: baseUrl });
      await openHydrated(page, `${baseUrl}/kindle`);
      await waitFor(page, `document.getElementById('opds-feed-url-input').value === ${JSON.stringify(baseUrl + "/opds?format=xml")}`, "absolute feed url");
      await waitFor(page, `${textOf("#kindle-addr-display")} === ${JSON.stringify(baseUrl + "/kindle")}`, "absolute catalog address");
      if (await evaluate(page, isDisplayed("#copy-toast"))) throw new Error("copy toast visible before copying");
      await evaluate(page, "document.querySelector('.url-copy-row button').click()");
      await waitFor(page, isDisplayed("#copy-toast"), "the copy confirmation toast");
      const copied = await evaluate(page, "navigator.clipboard.readText()");
      if (copied !== `${baseUrl}/opds?format=xml`) throw new Error(`clipboard holds ${copied}`);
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
      await waitFor(page, `[${JSON.stringify("Account: " + username)}, ${JSON.stringify("Compte : " + username)}].includes(document.getElementById('global-auth-btn').getAttribute('aria-label'))`, "the signed-in user as the auth button name");
      await evaluate(page, "document.getElementById('global-auth-btn').click()");
      await waitFor(page, "document.getElementById('auth-modal-dialog').open", "auth dialog to open");
      await waitFor(page, isDisplayed("#auth-logged-in-view"), "logged-in view");
      const role = await evaluate(page, textOf("#auth-display-role"));
      if (!/^(Administrator|Administrateur)$/.test(role)) throw new Error(`unexpected role label: ${role}`);

      await evaluate(page, "document.querySelector('#auth-logged-in-view button').click()");
      await waitFor(page, "!document.getElementById('auth-modal-dialog').open", "dialog to close after sign out");
      await waitFor(page, `/^(Sign in|Connexion)$/.test(${textOf("#auth-btn-label")})`, "signed-out button label");
      await waitFor(page, `/^(Sign in|Connexion)$/.test(document.getElementById('global-auth-btn').getAttribute('aria-label'))`, "signed-out auth button name");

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
      await waitFor(page, `[${JSON.stringify("Account: " + username)}, ${JSON.stringify("Compte : " + username)}].includes(document.getElementById('global-auth-btn').getAttribute('aria-label'))`, "the user as the auth button name after login");
    },
  },
  {
    name: "auth menu marks refused credentials and moves focus to the username",
    async run(page) {
      const { hostname } = new URL(baseUrl);
      const fieldState = (id) => `(() => { const el = document.getElementById(${JSON.stringify(id)}); return { invalid: el.getAttribute('aria-invalid'), describedBy: el.getAttribute('aria-describedby') }; })()`;
      const submitCredentials = (secret) => `(() => {
        const set = (id, value) => { const el = document.getElementById(id); el.value = value; el.dispatchEvent(new Event('input', { bubbles: true })); };
        set('auth-username-input', ${JSON.stringify(username)});
        set('auth-password-input', ${JSON.stringify(secret)});
        document.getElementById('auth-submit-btn').focus();
        document.getElementById('auth-login-form').requestSubmit();
      })()`;
      try {
        for (const lang of ["en", "fr"]) {
          await page.send("Network.setCookie", { name: "foxing_lang", value: lang, domain: hostname, path: "/" });
          await openHydrated(page, `${baseUrl}/`);
          await evaluate(page, "document.getElementById('global-auth-btn').click()");
          await waitFor(page, "document.getElementById('auth-modal-dialog').open", `${lang}: auth dialog to open`);
          if (await evaluate(page, isDisplayed("#auth-logged-in-view"))) {
            await evaluate(page, "document.querySelector('#auth-logged-in-view button').click()");
            await waitFor(page, "!document.getElementById('auth-modal-dialog').open", `${lang}: dialog to close after sign out`);
            await evaluate(page, "document.getElementById('global-auth-btn').click()");
          }
          await waitFor(page, isDisplayed("#auth-logged-out-view"), `${lang}: login form`);
          for (const id of ["auth-username-input", "auth-password-input"]) {
            const before = await evaluate(page, fieldState(id));
            if (before.invalid !== null || before.describedBy !== null) throw new Error(`${lang}: ${id} marked before any refusal: ${JSON.stringify(before)}`);
          }

          await evaluate(page, submitCredentials("wrong-password-value"));
          await waitFor(page, isDisplayed("#auth-error-banner"), `${lang}: error banner after bad credentials`);
          await waitFor(page, "document.activeElement?.id === 'auth-username-input'", `${lang}: focus on the username after the refusal`);
          for (const id of ["auth-username-input", "auth-password-input"]) {
            const refused = await evaluate(page, fieldState(id));
            if (refused.invalid !== "true" || refused.describedBy !== "auth-error-banner") throw new Error(`${lang}: ${id} not marked after the refusal: ${JSON.stringify(refused)}`);
          }
          const banner = await evaluate(page, "({ role: document.getElementById('auth-error-banner').getAttribute('role'), text: document.getElementById('auth-error-banner').textContent.trim() })");
          if (banner.role !== "alert" || !banner.text) throw new Error(`${lang}: refusal message not announced: ${JSON.stringify(banner)}`);

          await evaluate(page, submitCredentials(password));
          await waitFor(page, "!document.getElementById('auth-modal-dialog').open", `${lang}: dialog to close after login`);
          for (const id of ["auth-username-input", "auth-password-input"]) {
            const cleared = await evaluate(page, fieldState(id));
            if (cleared.invalid !== null || cleared.describedBy !== null) throw new Error(`${lang}: ${id} still marked after a successful login: ${JSON.stringify(cleared)}`);
          }
        }
      } finally {
        await page.send("Network.deleteCookies", { name: "foxing_lang", domain: hostname, path: "/" });
      }
    },
  },
  {
    name: "theme toggle cycles dark -> light -> black -> dark and persists",
    async run(page) {
      await openHydrated(page, `${baseUrl}/`);
      const readState = `({
        attr: document.documentElement.getAttribute('data-theme'),
        stored: localStorage.getItem('foxing-theme'),
        label: document.getElementById('theme-toggle-label').textContent.trim(),
      })`;
      const click = `document.getElementById('global-theme-toggle').click()`;
      await evaluate(page, `(() => { window.__clicks = 0; window.__mutations = []; document.getElementById('global-theme-toggle').addEventListener('click', () => window.__clicks++); new MutationObserver(() => window.__mutations.push(document.documentElement.getAttribute('data-theme'))).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] }); })()`);
      const lang = await evaluate(page, "document.documentElement.lang");
      const labels = lang === "fr" ? { light: "Clair", dark: "Sombre" } : { light: "Light", dark: "Dark" };
      const expectations = [
        { attr: "light", stored: "light", label: labels.light },
        { attr: "black", stored: "black", label: "OLED" },
        { attr: null, stored: "dark", label: labels.dark },
      ];
      for (const expected of expectations) {
        await evaluate(page, click);
        try {
          await waitFor(page, `${readState}.label === ${JSON.stringify(expected.label)}`, `label ${expected.label}`);
        } catch (error) {
          const snapshot = await evaluate(page, `JSON.stringify({ state: ${readState}, clicks: window.__clicks, mutations: window.__mutations, islands: document.documentElement.dataset.islands, lang: document.documentElement.lang })`);
          throw new Error(`${error.message}; page state ${snapshot}`);
        }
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
  {
    name: "book details dialog confirms before deleting a book and returns to the catalog with a notice",
    async run(page) {
      const cookie = await sessionCookieFor(username, password);
      await uploadEpub(baseUrl, cookie, "Disposable Volume", "Sam Reed");
      await openHydrated(page, `${baseUrl}/`);
      const byTitle = `[...document.querySelectorAll('.book-card')].find(c => c.querySelector('.book-title').textContent.trim() === 'Disposable Volume')`;
      await waitFor(page, `!!(${byTitle})`, "the Disposable Volume card");
      const bookId = await evaluate(page, `${byTitle}.dataset.bookId`);
      const card = `document.querySelector('.book-card[data-book-id="${bookId}"]')`;

      await evaluate(page, `${card}.querySelector('.cover-wrapper').click()`);
      await waitFor(page, `${card}.querySelector('dialog').open`, "the details modal to open");
      if (await evaluate(page, `${card}.querySelector('.modal-delete-disclosure').open`)) {
        throw new Error("delete confirmation was open before pressing delete");
      }

      await evaluate(page, `${card}.querySelector('.btn-delete-book').click()`);
      await waitFor(page, `${card}.querySelector('.modal-delete-disclosure').open`, "delete confirmation to open");
      const message = await evaluate(page, `${card}.querySelector('.modal-delete-message').textContent.trim()`);
      if (!message.includes("Disposable Volume")) {
        throw new Error(`delete confirmation did not name the book: ${message}`);
      }

      await evaluate(page, `${card}.querySelector('.btn-cancel-delete').click()`);
      await waitFor(page, `!${card}.querySelector('.modal-delete-disclosure').open`, "cancel to close delete confirmation");
      if (!(await evaluate(page, `!!(${card})`))) throw new Error("book disappeared after cancelling deletion");

      await evaluate(page, `${card}.querySelector('.btn-delete-book').click()`);
      await waitFor(page, `${card}.querySelector('.modal-delete-disclosure').open`, "delete confirmation to reopen");
      await evaluate(page, `${card}.querySelector('.btn-modal-close').click()`);
      await waitFor(page, `!${card}.querySelector('dialog').open`, "modal to close");
      await evaluate(page, `${card}.querySelector('.cover-wrapper').click()`);
      await waitFor(page, `${card}.querySelector('dialog').open`, "modal to reopen");
      if (await evaluate(page, `${card}.querySelector('.modal-delete-disclosure').open`)) {
        throw new Error("delete confirmation stayed open after closing and reopening the modal");
      }

      await evaluate(page, `${card}.querySelector('.btn-delete-book').click()`);
      await waitFor(page, `${card}.querySelector('.modal-delete-disclosure').open`, "delete confirmation before submitting");
      await evaluate(page, `${card}.querySelector('.btn-confirm-delete').click()`);
      await waitFor(page, "location.search === '?status=deleted' && document.documentElement.dataset.islands === 'ready'", "redirect to catalog with deleted status", 10000);

      const notice = await evaluate(page, textOf(".alert-success"));
      if (!/Book removed from the library|Le livre a été supprimé/.test(notice)) {
        throw new Error(`unexpected deletion confirmation notice: ${notice}`);
      }
      if (await evaluate(page, `${bookTitles}.includes('Disposable Volume')`)) {
        throw new Error("deleted book still shown in catalog");
      }
    },
  },
];

process.on("unhandledRejection", (error) => {
  console.error("unhandled rejection:", error);
  process.exit(2);
});

async function main() {
  const sessionCookie = await sessionCookieFor(username, password);
  for (const book of seededBooks) {
    const created = await uploadEpub(baseUrl, sessionCookie, book.title, book.author, book.chapters ?? 1, book.firstChapter);
    seededFiles.set(book.title, created.file_ids[0]);
  }
  const failures = [];
  await withChrome({ chromePath, sessionCookie, baseUrl }, async (page) => {
    const consoleErrors = [];
    page.on((m) => {
      if (m.method === "Runtime.exceptionThrown") consoleErrors.push(m.params.exceptionDetails.text + " " + (m.params.exceptionDetails.exception?.description ?? ""));
    });
    const only = process.env.ISLANDS_E2E_ONLY;
    for (const scenario of scenarios.filter((s) => !only || s.name.includes(only))) {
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
