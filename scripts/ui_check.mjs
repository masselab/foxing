import { defaultChromePath, navigate, sleep, withChrome } from "./lib/chrome.mjs";

const baseUrl = process.env.UI_CHECK_BASE_URL;
const sessionCookie = process.env.UI_CHECK_SESSION;
const readerFileId = process.env.UI_CHECK_READER_FILE_ID;
const chromePath = process.env.UI_CHECK_CHROME ?? defaultChromePath;

if (!baseUrl || !sessionCookie) {
  console.error("UI_CHECK_BASE_URL and UI_CHECK_SESSION are required");
  process.exit(2);
}

const themes = ["dark", "light", "black"];
const pages = ["/", "/login", "/settings/devices", "/settings/smtp", "/settings/import", "/settings/plugins", "/kindle"];
const viewports = [
  { name: "mobile-375", width: 375, height: 812, mobile: true },
  { name: "desktop-1280", width: 1280, height: 800, mobile: false },
];

const auditInPage = `(() => {
  const isMobile = window.innerWidth < 640;
  const report = { overflow: null, smallTargets: [], lowContrast: [], clippedText: [] };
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
  for (const el of document.querySelectorAll(".book-title, .book-author, .modal-title, .meta-value, .reader-book-title, .kindle-book-title, .kindle-book-author")) {
    if (!visible(el)) continue;
    const style = getComputedStyle(el);
    if (style.textOverflow === "ellipsis") continue;
    if (el.scrollWidth > el.clientWidth + 1) {
      report.clippedText.push({ element: describe(el), scrollWidth: el.scrollWidth, clientWidth: el.clientWidth });
    }
  }
  return report;
})()`;

const applyTheme = (theme) => `(() => {
  if (${JSON.stringify(theme)} === "dark") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", ${JSON.stringify(theme)});
  return document.documentElement.getAttribute("data-theme") || "dark";
})()`;

const modalAudit = `(() => {
  const findings = [];
  for (const dialog of document.querySelectorAll("dialog.book-modal-dialog")) {
    const card = dialog.querySelector(".modal-card");
    const title = dialog.querySelector(".modal-title");
    if (!card || !title) continue;
    dialog.showModal();
    card.scrollLeft = 0;
    const rect = dialog.getBoundingClientRect();
    findings.push({
      title: title.textContent.trim().slice(0, 40),
      cardScrollWidth: card.scrollWidth,
      cardClientWidth: card.clientWidth,
      dialogRight: Math.round(rect.right),
      viewportWidth: window.innerWidth,
      labelledBy: dialog.getAttribute("aria-labelledby"),
      named: !!(dialog.getAttribute("aria-labelledby") && document.getElementById(dialog.getAttribute("aria-labelledby"))),
    });
    dialog.close();
  }
  return findings;
})()`;

const longTitleProbe = `(() => Array.from(document.querySelectorAll(".modal-title")).some((el) => el.textContent.includes(${JSON.stringify(process.env.UI_CHECK_LONG_TITLE ?? "")})))()`;

async function auditThemes(page, viewport, path, results, failures) {
  for (const theme of themes) {
    await page.send("Runtime.evaluate", { expression: applyTheme(theme), returnByValue: true });
    const { result } = await page.send("Runtime.evaluate", { expression: auditInPage, returnByValue: true });
    const report = result.value;
    const where = `${viewport.name} ${theme} ${path}`;
    results.push({ viewport: viewport.name, theme, path, ...report });
    if (report.overflow) failures.push(`${where}: horizontal overflow ${JSON.stringify(report.overflow)}`);
    report.smallTargets.forEach((t) => failures.push(`${where}: touch target ${t.width}x${t.height} ${t.element}`));
    report.lowContrast.forEach((c) => failures.push(`${where}: contrast ${c.ratio} < ${c.minimum} ${c.element}`));
    report.clippedText.forEach((c) => failures.push(`${where}: text clipped without wrap or ellipsis (scrollWidth ${c.scrollWidth} > clientWidth ${c.clientWidth}) ${c.element}`));
  }
  await page.send("Runtime.evaluate", { expression: applyTheme("dark"), returnByValue: true });
}

async function auditModals(page, viewport, results, failures) {
  const { result } = await page.send("Runtime.evaluate", { expression: modalAudit, returnByValue: true });
  const modals = result.value;
  results.push({ viewport: viewport.name, path: "/ (open book modals)", modals });
  if (modals.length === 0) failures.push(`${viewport.name}: no book modal found on the catalog`);
  modals.forEach((m) => {
    if (m.cardScrollWidth > m.cardClientWidth + 1) {
      failures.push(`${viewport.name}: book modal "${m.title}" overflows (scrollWidth ${m.cardScrollWidth} > clientWidth ${m.cardClientWidth})`);
    }
    if (m.dialogRight > m.viewportWidth + 1) {
      failures.push(`${viewport.name}: book modal "${m.title}" exceeds the viewport (right ${m.dialogRight} > ${m.viewportWidth})`);
    }
    if (!m.named) failures.push(`${viewport.name}: book modal "${m.title}" has no accessible name (aria-labelledby)`);
  });
  if (process.env.UI_CHECK_LONG_TITLE) {
    const probe = await page.send("Runtime.evaluate", { expression: longTitleProbe, returnByValue: true });
    if (!probe.result.value) failures.push(`${viewport.name}: long-title fixture is missing from the catalog`);
  }
}

async function main() {
  const failures = [];
  const results = [];
  await withChrome({ chromePath, sessionCookie, baseUrl }, async (page) => {
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });

    for (const viewport of viewports) {
      await page.send("Emulation.setDeviceMetricsOverride", {
        width: viewport.width,
        height: viewport.height,
        deviceScaleFactor: viewport.mobile ? 3 : 1,
        mobile: viewport.mobile,
      });
      for (const path of pages) {
        await navigate(page, baseUrl + path);
        await auditThemes(page, viewport, path, results, failures);
        if (path === "/") await auditModals(page, viewport, results, failures);
      }
    }

    if (readerFileId) {
      const readerResponses = [];
      page.on((m) => {
        if (m.method === "Network.responseReceived" && m.params.response.url.includes("/reader-content/")) {
          readerResponses.push({ url: m.params.response.url, status: m.params.response.status });
        }
      });
      const readerPath = `/reader/${readerFileId}`;
      for (const viewport of viewports) {
        await page.send("Emulation.setDeviceMetricsOverride", {
          width: viewport.width,
          height: viewport.height,
          deviceScaleFactor: viewport.mobile ? 3 : 1,
          mobile: viewport.mobile,
        });
        await navigate(page, baseUrl + readerPath);
        await sleep(1500);
        await auditThemes(page, viewport, readerPath, results, failures);
      }
      const ok = readerResponses.filter((r) => r.status === 200);
      const denied = readerResponses.filter((r) => r.status >= 400);
      results.push({ viewport: "all", path: readerPath, readerResponses });
      if (ok.length === 0) failures.push("reader: sandboxed chapter never loaded (no 200 from /reader-content/)");
      denied.forEach((r) => failures.push(`reader: ${r.status} for ${r.url}`));
    }
  });

  const modalReport = results.filter((r) => r.modals).map((r) => ({ viewport: r.viewport, modals: r.modals }));
  console.log(JSON.stringify({ checked: results.length, modals: modalReport, failures }, null, 2));
  process.exit(failures.length === 0 ? 0 : 1);
}

main().catch((error) => {
  console.error(error);
  process.exit(2);
});
