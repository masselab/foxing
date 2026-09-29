import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const baseUrl = process.env.UI_CHECK_BASE_URL;
const sessionCookie = process.env.UI_CHECK_SESSION;
const readerFileId = process.env.UI_CHECK_READER_FILE_ID;
const chromePath = process.env.UI_CHECK_CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const debugPort = Number(process.env.UI_CHECK_DEBUG_PORT ?? 9333);

if (!baseUrl || !sessionCookie) {
  console.error("UI_CHECK_BASE_URL and UI_CHECK_SESSION are required");
  process.exit(2);
}

const pages = ["/", "/login", "/settings/devices", "/settings/smtp", "/settings/import", "/settings/plugins", "/kindle"];
const viewports = [
  { name: "mobile-375", width: 375, height: 812, mobile: true },
  { name: "desktop-1280", width: 1280, height: 800, mobile: false },
];

const auditInPage = `(() => {
  const isMobile = window.innerWidth < 640;
  const report = { overflow: null, smallTargets: [], lowContrast: [] };
  const docWidth = document.documentElement.scrollWidth;
  if (docWidth > window.innerWidth + 1) {
    report.overflow = { documentWidth: docWidth, viewportWidth: window.innerWidth };
  }
  const visible = (el) => {
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return rect.width > 0 && rect.height > 0 && style.visibility !== "hidden" && style.display !== "none" && !el.closest("dialog:not([open])");
  };
  const describe = (el) => {
    const label = (el.getAttribute("aria-label") || el.textContent || el.getAttribute("name") || "").trim().replace(/\\s+/g, " ").slice(0, 40);
    return el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") + (el.className && typeof el.className === "string" ? "." + el.className.trim().split(/\\s+/).join(".") : "") + (label ? " [" + label + "]" : "");
  };
  if (isMobile) {
    for (const el of document.querySelectorAll("a[href], button, input:not([type=hidden]), select, textarea, [role=button]")) {
      if (!visible(el)) continue;
      if (getComputedStyle(el).display === "inline" && el.closest("p, li, span, label")) continue;
      const rect = el.getBoundingClientRect();
      if (rect.width < 44 || rect.height < 44) {
        report.smallTargets.push({ element: describe(el), width: Math.round(rect.width), height: Math.round(rect.height) });
      }
    }
  }
  const parse = (color) => {
    const match = color.match(/rgba?\\(([^)]+)\\)/);
    if (!match) return null;
    const [r, g, b, a = 1] = match[1].split(",").map((v) => parseFloat(v));
    return { r, g, b, a };
  };
  const luminance = ({ r, g, b }) => {
    const channel = (v) => { const s = v / 255; return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4); };
    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
  };
  const backgroundOf = (el) => {
    for (let node = el; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (style.backgroundImage && style.backgroundImage !== "none") return null;
      const bg = parse(style.backgroundColor);
      if (bg && bg.a > 0.95) return bg;
    }
    return parse(getComputedStyle(document.body).backgroundColor);
  };
  for (const el of document.querySelectorAll("body *")) {
    if (!visible(el) || el.closest("svg, iframe, script, style")) continue;
    const ownText = Array.from(el.childNodes).filter((n) => n.nodeType === 3).map((n) => n.textContent.trim()).join("");
    if (!ownText) continue;
    const style = getComputedStyle(el);
    const fg = parse(style.color);
    const bg = backgroundOf(el);
    if (!fg || !bg || fg.a < 0.95) continue;
    const [light, dark] = [luminance(fg), luminance(bg)].sort((x, y) => y - x);
    const ratio = (light + 0.05) / (dark + 0.05);
    const size = parseFloat(style.fontSize);
    const bold = parseInt(style.fontWeight, 10) >= 700;
    const large = size >= 24 || (bold && size >= 18.66);
    const minimum = large ? 3 : 4.5;
    if (ratio < minimum) {
      report.lowContrast.push({ element: describe(el), ratio: Math.round(ratio * 100) / 100, minimum, fontSize: size });
    }
  }
  return report;
})()`;

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitForDebugger() {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${debugPort}/json/version`);
      if (response.ok) return;
    } catch {
      await sleep(100);
    }
  }
  throw new Error("Chrome remote debugging endpoint did not come up");
}

async function openTarget() {
  const response = await fetch(`http://127.0.0.1:${debugPort}/json/new?about:blank`, { method: "PUT" });
  const target = await response.json();
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    let nextId = 1;
    const pending = new Map();
    const listeners = [];
    socket.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id && pending.has(message.id)) {
        const { resolve: done, reject: fail } = pending.get(message.id);
        pending.delete(message.id);
        if (message.error) fail(new Error(message.error.message));
        else done(message.result);
      } else if (message.method) {
        listeners.forEach((listener) => listener(message));
      }
    });
    socket.addEventListener("open", () =>
      resolve({
        send(method, params = {}) {
          const id = nextId++;
          socket.send(JSON.stringify({ id, method, params }));
          return new Promise((done, fail) => pending.set(id, { resolve: done, reject: fail }));
        },
        on(listener) {
          listeners.push(listener);
        },
        close() {
          socket.close();
        },
      }),
    );
    socket.addEventListener("error", reject);
  });
}

async function navigate(page, url) {
  const loaded = new Promise((resolve) => page.on((m) => m.method === "Page.loadEventFired" && resolve()));
  await page.send("Page.navigate", { url });
  await Promise.race([loaded, sleep(10000)]);
  await sleep(300);
}

async function main() {
  const profileDir = mkdtempSync(join(tmpdir(), "calibre-ui-check-"));
  const chrome = spawn(chromePath, [
    "--headless=new",
    `--remote-debugging-port=${debugPort}`,
    `--user-data-dir=${profileDir}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-gpu",
  ], { stdio: "ignore" });

  const failures = [];
  const results = [];
  try {
    await waitForDebugger();
    const page = await openTarget();
    await page.send("Page.enable");
    await page.send("Network.enable");
    const origin = new URL(baseUrl);
    await page.send("Network.setCookie", { name: "calibre_session", value: sessionCookie, domain: origin.hostname, path: "/" });

    for (const viewport of viewports) {
      await page.send("Emulation.setDeviceMetricsOverride", {
        width: viewport.width,
        height: viewport.height,
        deviceScaleFactor: viewport.mobile ? 3 : 1,
        mobile: viewport.mobile,
      });
      for (const path of pages) {
        await navigate(page, baseUrl + path);
        const { result } = await page.send("Runtime.evaluate", { expression: auditInPage, returnByValue: true });
        const report = result.value;
        results.push({ viewport: viewport.name, path, ...report });
        if (report.overflow) failures.push(`${viewport.name} ${path}: horizontal overflow ${JSON.stringify(report.overflow)}`);
        report.smallTargets.forEach((t) => failures.push(`${viewport.name} ${path}: touch target ${t.width}x${t.height} ${t.element}`));
        report.lowContrast.forEach((c) => failures.push(`${viewport.name} ${path}: contrast ${c.ratio} < ${c.minimum} ${c.element}`));
      }
    }

    if (readerFileId) {
      const readerResponses = [];
      page.on((m) => {
        if (m.method === "Network.responseReceived" && m.params.response.url.includes("/reader-content/")) {
          readerResponses.push({ url: m.params.response.url, status: m.params.response.status });
        }
      });
      await page.send("Emulation.setDeviceMetricsOverride", { width: 375, height: 812, deviceScaleFactor: 3, mobile: true });
      await navigate(page, `${baseUrl}/reader/${readerFileId}`);
      await sleep(1500);
      const ok = readerResponses.filter((r) => r.status === 200);
      const denied = readerResponses.filter((r) => r.status >= 400);
      results.push({ viewport: "mobile-375", path: `/reader/${readerFileId}`, readerResponses });
      if (ok.length === 0) failures.push("reader: sandboxed chapter never loaded (no 200 from /reader-content/)");
      denied.forEach((r) => failures.push(`reader: ${r.status} for ${r.url}`));
    }
    page.close();
  } finally {
    chrome.kill("SIGTERM");
    await sleep(300);
    rmSync(profileDir, { recursive: true, force: true });
  }

  console.log(JSON.stringify({ checked: results.length, failures }, null, 2));
  process.exit(failures.length === 0 ? 0 : 1);
}

main().catch((error) => {
  console.error(error);
  process.exit(2);
});
