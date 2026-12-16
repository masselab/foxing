import AxeBuilder from "@axe-core/playwright";
import { expect } from "@playwright/test";
import { baseUrl, openHydrated, readSeededFiles, signedInTest as test, waitFor } from "./fixtures.mjs";

const seededFiles = readSeededFiles();
const readerPath = () => `/reader/${seededFiles.get("Serial Saga")}`;
const wcagTags = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const pages = ["/", "/settings/devices", "/settings/smtp", "/settings/import", "/settings/plugins", "/settings/users", "/account", "/opds/portal", "/kindle"];
const MAX_TAB_STOPS = 80;

async function expectNoAxeViolations(page, scope) {
  let builder = new AxeBuilder({ page }).withTags(wcagTags);
  if (scope) builder = builder.include(scope);
  const { violations } = await builder.analyze();
  const summary = violations.map((violation) => `${violation.id}: ${violation.nodes.map((node) => node.target.join(" ")).join(", ")}`);
  expect(summary, "axe-core violations").toEqual([]);
}

const focusedElement = `(() => {
  const el = document.activeElement;
  if (!el || el === document.body) return null;
  const describe = (node) => node.id ? "#" + node.id : node.tagName.toLowerCase() + (node.className && typeof node.className === "string" ? "." + node.className.trim().split(/\\s+/).join(".") : "");
  const ring = (node) => {
    const style = getComputedStyle(node);
    const outline = style.outlineStyle !== "none" && parseFloat(style.outlineWidth) >= 2;
    const shadow = style.boxShadow !== "none";
    return outline || shadow;
  };
  let marked = ring(el);
  for (let parent = el.parentElement; !marked && parent; parent = parent.parentElement) {
    if (parent.matches(":focus-within") && getComputedStyle(parent).boxShadow !== "none") marked = true;
  }
  const rect = el.getBoundingClientRect();
  return { name: describe(el), marked, visible: rect.width > 0 && rect.height > 0, inDialog: !!el.closest("dialog[open]") };
})()`;

async function tabStops(page, limit = MAX_TAB_STOPS) {
  const stops = [];
  for (let index = 0; index < limit; index += 1) {
    await page.keyboard.press("Tab");
    const stop = await page.evaluate(focusedElement);
    if (!stop) break;
    if (stops.length && stops[0].name === stop.name && stops.length > 1) break;
    stops.push(stop);
  }
  return stops;
}

async function expectFocusInside(page, dialogSelector) {
  for (let index = 0; index < 25; index += 1) {
    await page.keyboard.press("Tab");
    const where = await page.evaluate((selector) => {
      const el = document.activeElement;
      if (!el || el === document.body) return "browser";
      return el.closest(selector) ? "dialog" : el.outerHTML.slice(0, 80);
    }, dialogSelector);
    expect(["dialog", "browser"], `Tab ${index + 1} kept focus in ${dialogSelector} or the browser's own controls`).toContain(where);
  }
}

async function expectDialogRoundTrip(page, openerSelector, dialogSelector) {
  await page.focus(openerSelector);
  await page.keyboard.press("Enter");
  await waitFor(page, `document.querySelector(${JSON.stringify(dialogSelector)})?.open`, `${dialogSelector} to open`);
  const focusInside = await page.evaluate((selector) => !!document.activeElement?.closest(selector), dialogSelector);
  expect(focusInside, `opening ${dialogSelector} moved focus into it`).toBe(true);
  const ringed = await page.evaluate(focusedElement);
  expect(ringed?.marked, `first focus in ${dialogSelector} (${ringed?.name}) shows a focus ring`).toBe(true);
  await expectNoAxeViolations(page, dialogSelector);
  await expectFocusInside(page, dialogSelector);
  await page.keyboard.press("Escape");
  await waitFor(page, `!document.querySelector(${JSON.stringify(dialogSelector)})?.open`, `${dialogSelector} to close on Escape`);
  const back = await page.evaluate((selector) => document.activeElement === document.querySelector(selector), openerSelector);
  expect(back, `closing ${dialogSelector} returned focus to ${openerSelector}`).toBe(true);
}

for (const path of pages) {
  test(`${path} passes axe-core and every tab stop shows a focus ring`, async ({ page }) => {
    await openHydrated(page, `${baseUrl}${path}`);
    await expectNoAxeViolations(page);
    const stops = await tabStops(page);
    expect(stops.length, "the page has tab stops").toBeGreaterThan(0);
    expect(stops.filter((stop) => !stop.visible).map((stop) => stop.name), "tab stops that are not visible").toEqual([]);
    expect(stops.filter((stop) => !stop.marked).map((stop) => stop.name), "tab stops without a focus ring").toEqual([]);
  });
}

test("the first tab stop skips to the main content", async ({ page }) => {
  for (const path of ["/", "/settings/devices", readerPath()]) {
    await openHydrated(page, `${baseUrl}${path}`);
    await page.keyboard.press("Tab");
    const first = await page.evaluate(focusedElement);
    expect(first?.name, `first tab stop on ${path}`).toContain("skip-link");
    expect(first?.marked, "the skip link shows a focus ring").toBe(true);
    await page.keyboard.press("Enter");
    const landed = await page.evaluate(() => document.activeElement?.closest("main") !== null || document.activeElement?.id === "main");
    expect(landed, `Enter on the skip link moved focus to the main content of ${path}`).toBe(true);
  }
});

test("each book is a single tab stop in the catalog", async ({ page }) => {
  await openHydrated(page, `${baseUrl}/`);
  const stops = await tabStops(page);
  const covers = stops.filter((stop) => stop.name.startsWith("button.cover-wrapper"));
  expect(covers, "cover buttons duplicate the title button in the tab order").toEqual([]);
});

test("book details dialog traps focus, closes on Escape and returns focus", async ({ page }) => {
  await openHydrated(page, `${baseUrl}/`);
  const card = ".book-card:first-of-type";
  const dialogId = await page.evaluate((selector) => document.querySelector(`${selector} dialog`).id, card);
  await expectDialogRoundTrip(page, `${card} .book-title-button`, `#${dialogId}`);
});

test("account dialog traps focus, closes on Escape and returns focus", async ({ page }) => {
  await openHydrated(page, `${baseUrl}/`);
  await expectDialogRoundTrip(page, "#global-auth-btn", "#auth-modal-dialog");
});

test("send to e-reader dialog traps focus, closes on Escape and returns focus", async ({ page }) => {
  await openHydrated(page, `${baseUrl}/`);
  const dialogId = await page.evaluate(() => document.querySelector(".book-card:first-of-type dialog").id);
  await page.focus(".book-card:first-of-type .book-title-button");
  await page.keyboard.press("Enter");
  await waitFor(page, `document.getElementById(${JSON.stringify(dialogId)}).open`, "the book dialog to open");
  await expectDialogRoundTrip(page, `#${dialogId} .btn-send-modal`, "#device-picker-dialog");
});

test("reader dialogs trap focus, close on Escape and return focus", async ({ page }) => {
  await openHydrated(page, `${baseUrl}${readerPath()}`);
  await expectNoAxeViolations(page);
  await expectDialogRoundTrip(page, "#display-btn", ".reader-display-dialog");
  await expectDialogRoundTrip(page, "#contents-btn", ".reader-toc-dialog");
});

test("reader turns pages with the arrow keys but not while a dialog is open", async ({ page }) => {
  await openHydrated(page, `${baseUrl}${readerPath()}`);
  const label = () => page.evaluate(() => document.getElementById("chapter-label").textContent.trim());
  const start = await label();
  await page.focus("#next-btn");
  await page.keyboard.press("ArrowRight");
  await expect.poll(label).not.toBe(start);
  await page.keyboard.press("ArrowLeft");
  await expect.poll(label).toBe(start);
  await page.focus("#display-btn");
  await page.keyboard.press("Enter");
  await waitFor(page, "document.querySelector('.reader-display-dialog').open", "the display dialog to open");
  await page.keyboard.press("ArrowRight");
  expect(await label()).toBe(start);
});

test.describe("on a touch screen", () => {
  test.use({ viewport: { width: 375, height: 812 }, hasTouch: true, isMobile: true });

  test("swipes, edge taps and arrow keys turn pages the same way", async ({ page }) => {
    await openHydrated(page, `${baseUrl}${readerPath()}`);
    const label = () => page.evaluate(() => document.getElementById("chapter-label").textContent.trim());
    const frame = async () => {
      await waitFor(page, "document.querySelector('#epub-viewport iframe')?.contentDocument?.body", "the chapter frame");
      return page.frameLocator("#epub-viewport iframe");
    };
    const swipe = async (fromX, toX) => {
      await (await frame()).locator("body").evaluate((body, [from, to]) => {
        const touch = (x) => new Touch({ identifier: 1, target: body, clientX: x, clientY: 300 });
        body.ownerDocument.dispatchEvent(new TouchEvent("touchstart", { bubbles: true, touches: [touch(from)], changedTouches: [touch(from)] }));
        body.ownerDocument.dispatchEvent(new TouchEvent("touchend", { bubbles: true, touches: [], changedTouches: [touch(to)] }));
      }, [fromX, toX]);
    };
    const tap = async (share) => {
      const box = await page.locator("#epub-viewport iframe").boundingBox();
      await page.touchscreen.tap(box.x + box.width * share, box.y + box.height / 2);
    };
    const inputs = {
      next: [
        ["Right arrow", () => page.keyboard.press("ArrowRight")],
        ["swipe toward the left", () => swipe(300, 100)],
        ["tap on the right edge", () => tap(0.9)],
      ],
      previous: [
        ["Left arrow", () => page.keyboard.press("ArrowLeft")],
        ["swipe toward the right", () => swipe(100, 300)],
        ["tap on the left edge", () => tap(0.1)],
      ],
    };
    await frame();
    const start = await label();
    await inputs.next[0][1]();
    await expect.poll(label).not.toBe(start);
    const after = await label();
    await inputs.previous[0][1]();
    await expect.poll(label).toBe(start);
    for (let index = 0; index < inputs.next.length; index += 1) {
      const [nextName, next] = inputs.next[index];
      const [previousName, previous] = inputs.previous[index];
      await frame();
      await next();
      await expect.poll(label, { message: `${nextName} turns forward like the Right arrow` }).toBe(after);
      await frame();
      await previous();
      await expect.poll(label, { message: `${previousName} turns back like the Left arrow` }).toBe(start);
    }
  });
});
