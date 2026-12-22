import { join } from "node:path";
import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";

const local = (port) => `http://127.0.0.1:${port}`;
export const islandsServer = { name: "islands", url: local(3111), username: "admin", password: "islands-pass-123" };
export const uiCheckServer = { name: "ui-check", url: local(3911), username: "ui_check", password: "ui-check-pass-123" };
export const metadataStandInUrl = local(3912);
export const { url: baseUrl, username, password } = islandsServer;
export const seededFilesPath = join(import.meta.dirname, "test-results", "seeded-files.json");

export async function sessionCookieFor(user, pass, serverUrl = baseUrl) {
  const response = await fetch(`${serverUrl}/api/auth/login`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ username: user, password: pass }),
  });
  if (!response.ok) throw new Error(`login failed with ${response.status}`);
  const cookie = response.headers.getSetCookie().find((c) => c.startsWith("foxing_session="));
  if (!cookie) throw new Error("login did not set foxing_session");
  return cookie.split(";")[0].split("=")[1];
}

export const seededBooks = [
  { title: "Zanzibar Chronicles", author: "Ada Quill" },
  { title: "Quokka Tales", author: "Bo Marsh" },
  { title: "Editable Tome", author: "Cy Vale" },
  { title: "Serial Saga", author: "Di Ashe", chapters: 3 },
  { title: "Broken Opening", author: "Ev Rook", chapters: 3, firstChapter: Buffer.from([0x3c, 0x70, 0x3e, 0xff, 0xfe, 0x3c, 0x2f, 0x70, 0x3e]) },
  { title: "Linked Saga", author: "Fa Lynn", chapters: 3, firstChapter: '<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Linked Saga chapter 1</h1><p><a id="to-second" href="ch2.xhtml">Read on</a></p></body></html>' },
  { title: "Painted Pages", author: "Gil Hue", chapters: 2, firstChapter: '<html xmlns="http://www.w3.org/1999/xhtml"><head><style>h1, p { color: #ffffff; background-color: #000000; } @media (prefers-color-scheme: dark) { body, h1, p, span { color: #fefefe; } }</style></head><body><h1 id="styled-title">Painted Pages chapter 1</h1><p id="styled-text">Body <span id="styled-span" style="color: #ffff00">text</span> and <a id="styled-link" href="ch2.xhtml"><em>a link</em></a></p></body></html>' },
];

export const evaluate = (page, expression) => page.evaluate(expression);

export const waitFor = (page, expression, description, timeout = 8000) =>
  expect
    .poll(() => page.evaluate(`(() => { try { return !!(${expression}); } catch { return false; } })()`).catch(() => false), {
      message: `waiting for ${description}`,
      timeout,
      intervals: [100],
    })
    .toBe(true);

export function browserOptions(chromePath = process.env.E2E_CHROME) {
  return {
    channel: chromePath ? undefined : "chrome",
    launchOptions: {
      executablePath: chromePath || undefined,
      args: (process.env.CHROME_EXTRA_ARGS ?? "").split(" ").filter(Boolean),
    },
  };
}

export const signedInTest = test.extend({
  page: async ({ page }, use) => {
    const sessionCookie = await sessionCookieFor(username, password);
    await page.context().addCookies([{ name: "foxing_session", value: sessionCookie, url: baseUrl }]);
    const uncaught = [];
    page.on("pageerror", (error) => uncaught.push(error.message));
    await use(page);
    expect(uncaught, "uncaught page exceptions").toEqual([]);
  },
});

export async function openHydrated(page, url) {
  await page.goto(url);
  await waitFor(page, "document.documentElement.dataset.islands === 'ready'", "islands to hydrate");
}

export const readSeededFiles = () => new Map(Object.entries(JSON.parse(readFileSync(seededFilesPath, "utf8"))));
