import { expect, test } from "@playwright/test";
import { evaluate, waitFor } from "./fixtures.mjs";

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { buildInsetProbe, describeInsetProblem } from "../scripts/inset_probe.mjs";
import { compareShell, expectedActiveLinks, shellPages, shellProbe, spacingProblems } from "../scripts/shell_probe.mjs";

const insetBaselinePath = process.env.UI_CHECK_INSET_BASELINE ?? new URL("../scripts/inset_baseline.json", import.meta.url);
const enforcedInsetKinds = new Set(["inset", "gap"]);
const insetFindings = new Map();

async function auditInsets(page, scope, path) {
  const problems = await evaluate(page, buildInsetProbe());
  for (const problem of problems.filter((candidate) => enforcedInsetKinds.has(candidate.kind))) {
    const key = [scope.viewport.mobile ? "mobile" : "desktop", path, problem.kind, problem.element, problem.side ?? ""].join(" | ");
    insetFindings.set(key, describeInsetProblem(problem));
  }
}

function settleInsetFindings(failures) {
  if (process.env.UI_CHECK_UPDATE_INSET_BASELINE === "1") {
    writeFileSync(insetBaselinePath, JSON.stringify([...insetFindings.keys()].sort(), null, 2) + "\n");
    return;
  }
  const tolerated = new Set(existsSync(insetBaselinePath) ? JSON.parse(readFileSync(insetBaselinePath, "utf8")) : []);
  for (const [key, text] of insetFindings) {
    if (!tolerated.has(key)) failures.push(`new inner-margin problem: ${key}: ${text}`);
  }
}

const baseUrl = process.env.UI_CHECK_BASE_URL;
const sessionCookie = process.env.UI_CHECK_SESSION;
const readerFileId = process.env.UI_CHECK_READER_FILE_ID;

const sleep = (page, ms) => page.waitForTimeout(ms);

async function navigate(page, url) {
  await page.goto(url, { timeout: 10000 });
  await sleep(page, 300);
}

const themes = ["dark", "light", "black"];
const languages = ["en", "fr"];
const errorPages = ["/?page=abc", "/reader/not-a-book", "/does-not-exist"];
const pagedCatalog = "/?per_page=1";
const longSeries = process.env.UI_CHECK_LONG_SERIES ?? "";
const longTag = process.env.UI_CHECK_LONG_TAG ?? "";
const seriesCatalog = `/?${new URLSearchParams({ sort: "series", series: longSeries, tag: longTag })}`;
const pages = ["/", "/?status=deleted", pagedCatalog, "/?q=Fixture", seriesCatalog, "/login", "/settings/devices", "/settings/smtp", "/settings/import", "/settings/plugins", "/kindle", "/opds/portal", ...errorPages];
const viewports = [
  { name: "mobile-320", width: 320, height: 640, mobile: true },
  { name: "mobile-375", width: 375, height: 812, mobile: true },
  { name: "desktop-1280", width: 1280, height: 800, mobile: false },
];
const minimumDesktopSearchWidth = 240;
const searchWidthProbe = `(() => {
  const center = document.querySelector(".catalog-search");
  const input = document.getElementById("search-input");
  if (!center || !input) return null;
  const natural = Math.round(input.getBoundingClientRect().width);
  const saved = center.getAttribute("style");
  center.style.flex = "0 0 auto";
  center.style.width = getComputedStyle(center).minWidth;
  const squeezed = Math.round(input.getBoundingClientRect().width);
  if (saved === null) center.removeAttribute("style"); else center.setAttribute("style", saved);
  return { natural, squeezed };
})()`;
const narrowViewports = [360, 390, 430].map((width) => ({ name: `mobile-${width}`, width, height: 800, mobile: true }));

const auditInPage = (layoutOnly, viewportWidth) => `(() => {
  const viewportWidth = ${viewportWidth};
  const isMobile = viewportWidth < 640;
  const report = { overflow: null, clippedControls: [], smallTargets: [], lowContrast: [], clippedText: [] };
  const docWidth = document.documentElement.scrollWidth;
  if (docWidth > viewportWidth + 1) {
    report.overflow = { documentWidth: docWidth, viewportWidth };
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
  const controls = "a[href], button, input:not([type=hidden]), select, textarea, [role=button]";
  const clippingBox = (el) => {
    for (let node = el.parentElement; node && node !== document.body; node = node.parentElement) {
      const overflowX = getComputedStyle(node).overflowX;
      if (overflowX === "auto" || overflowX === "scroll") return null;
      if (overflowX === "hidden" || overflowX === "clip") return { box: node.getBoundingClientRect(), by: describe(node) };
    }
    return { box: { left: 0, right: viewportWidth }, by: "viewport" };
  };
  for (const el of document.querySelectorAll(controls)) {
    if (!visible(el)) continue;
    const rect = el.getBoundingClientRect();
    const clip = clippingBox(el);
    if (clip && (rect.right > clip.box.right + 1 || rect.left < clip.box.left - 1)) {
      report.clippedControls.push({ element: describe(el), left: Math.round(rect.left), right: Math.round(rect.right), clippedBy: clip.by });
    }
  }
  if (${layoutOnly}) return report;
  if (isMobile) {
    for (const el of document.querySelectorAll(controls)) {
      if (!visible(el)) continue;
      if (getComputedStyle(el).display === "inline" && el.closest("p, li, span, label")) continue;
      const hitArea = (el.matches("input[type=radio], input[type=checkbox]") && el.closest("label")) || el;
      const rect = hitArea.getBoundingClientRect();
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

const errorPageProbe = (lang) => `(() => {
  const main = document.querySelector("main");
  const heading = main && main.querySelector("h1");
  const home = main && main.querySelector('a[href="/"]');
  const toggle = document.querySelector('header.site-header a[href^="/set-language?lang="]');
  const shown = (el) => !!el && el.getBoundingClientRect().width > 0 && el.getBoundingClientRect().height > 0;
  return {
    lang: document.documentElement.lang,
    expectedLang: ${JSON.stringify(lang)},
    stylesheet: !!document.querySelector('link[rel="stylesheet"][href^="/assets/app.css?v="]'),
    heading: shown(heading) ? heading.textContent.trim() : null,
    home: shown(home),
    languageSwitch: shown(toggle),
  };
})()`;

async function auditErrorPage(page, scope, path, results, failures) {
  const where = `${scope.lang} ${scope.viewport.name} ${path}`;
  const probe = await evaluate(page, errorPageProbe(scope.lang));
  results.push({ lang: scope.lang, viewport: scope.viewport.name, path, errorPage: probe });
  if (probe.lang !== probe.expectedLang) failures.push(`${where}: error page language is "${probe.lang}", expected "${probe.expectedLang}"`);
  if (!probe.stylesheet) failures.push(`${where}: error page is not rendered in the page shell`);
  if (!probe.heading) failures.push(`${where}: error page has no visible main heading`);
  if (!probe.home) failures.push(`${where}: error page has no visible link back to the library`);
  if (!probe.languageSwitch) failures.push(`${where}: error page has no visible language switch`);
}

const applyTheme = (theme) => `(() => {
  if (${JSON.stringify(theme)} === "dark") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", ${JSON.stringify(theme)});
  return document.documentElement.getAttribute("data-theme") || "dark";
})()`;

const modalAudit = (viewportWidth) => `(() => {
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
      viewportWidth: ${viewportWidth},
      labelledBy: dialog.getAttribute("aria-labelledby"),
      named: !!(dialog.getAttribute("aria-labelledby") && document.getElementById(dialog.getAttribute("aria-labelledby"))),
    });
    dialog.close();
  }
  return findings;
})()`;

const seriesProbe = `(() => Array.from(document.querySelectorAll(".modal-view-pane")).some((pane) => Array.from(pane.querySelectorAll("a.meta-link")).some((link) => link.textContent.includes(${JSON.stringify(process.env.UI_CHECK_LONG_SERIES ?? "")})) && pane.querySelectorAll(".tag-list a.chip:not([lang])").length === 3 && pane.querySelectorAll(".tag-list a.chip[lang]").length === 3 && Array.from(pane.querySelectorAll("a.meta-link")).some((link) => link.textContent.includes(${JSON.stringify(process.env.UI_CHECK_LONG_PUBLISHER ?? "")}))))()`;
const longTitleProbe = `(() => Array.from(document.querySelectorAll(".modal-title")).some((el) => el.textContent.includes(${JSON.stringify(process.env.UI_CHECK_LONG_TITLE ?? "")})))()`;

function recordReport(report, where, results, entry, failures) {
  results.push({ ...entry, ...report });
  if (report.overflow) failures.push(`${where}: horizontal overflow ${JSON.stringify(report.overflow)}`);
  report.clippedControls.forEach((c) => failures.push(`${where}: control outside its visible box (${c.left}..${c.right}, clipped by ${c.clippedBy}) ${c.element}`));
  report.smallTargets.forEach((t) => failures.push(`${where}: touch target ${t.width}x${t.height} ${t.element}`));
  report.lowContrast.forEach((c) => failures.push(`${where}: contrast ${c.ratio} < ${c.minimum} ${c.element}`));
  report.clippedText.forEach((c) => failures.push(`${where}: text clipped without wrap or ellipsis (scrollWidth ${c.scrollWidth} > clientWidth ${c.clientWidth}) ${c.element}`));
}

async function auditThemes(page, scope, path, results, failures) {
  for (const theme of themes) {
    await evaluate(page, applyTheme(theme));
    const report = await evaluate(page, auditInPage(false, scope.viewport.width));
    recordReport(report, `${scope.lang} ${scope.viewport.name} ${theme} ${path}`, results, { lang: scope.lang, viewport: scope.viewport.name, theme, path }, failures);
  }
  await evaluate(page, applyTheme("dark"));
}

async function auditLayout(page, scope, path, results, failures) {
  const report = await evaluate(page, auditInPage(true, scope.viewport.width));
  recordReport(report, `${scope.lang} ${scope.viewport.name} ${path}`, results, { lang: scope.lang, viewport: scope.viewport.name, path }, failures);
}

async function auditModals(page, scope, results, failures) {
  const where = `${scope.lang} ${scope.viewport.name}`;
  const modals = await evaluate(page, modalAudit(scope.viewport.width));
  results.push({ lang: scope.lang, viewport: scope.viewport.name, path: "/ (open book modals)", modals });
  if (modals.length === 0) failures.push(`${where}: no book modal found on the catalog`);
  modals.forEach((m) => {
    if (m.cardScrollWidth > m.cardClientWidth + 1) {
      failures.push(`${where}: book modal "${m.title}" overflows (scrollWidth ${m.cardScrollWidth} > clientWidth ${m.cardClientWidth})`);
    }
    if (m.dialogRight > m.viewportWidth + 1) {
      failures.push(`${where}: book modal "${m.title}" exceeds the viewport (right ${m.dialogRight} > ${m.viewportWidth})`);
    }
    if (!m.named) failures.push(`${where}: book modal "${m.title}" has no accessible name (aria-labelledby)`);
  });
  if (process.env.UI_CHECK_LONG_TITLE && !(await evaluate(page, longTitleProbe))) {
    failures.push(`${where}: long-title fixture is missing from the catalog`);
  }
  if (longSeries && !(await evaluate(page, seriesProbe))) {
    failures.push(`${where}: the book modal shows no series, publisher, language or tag links for the series fixture`);
  }
  const hasDeleteDisclosure = await evaluate(
    page,
    "(() => { const d = document.querySelector('.book-card dialog.book-modal-dialog'); if (!d) return false; d.showModal(); const det = d.querySelector('.modal-delete-disclosure'); if (!det) { d.close(); return false; } det.open = true; return true; })()",
  );
  if (!hasDeleteDisclosure) {
    failures.push(`${where}: book modal has no delete confirmation disclosure`);
    return;
  }
  await auditThemes(page, scope, "/ (book modal delete confirm)", results, failures);
  await evaluate(
    page,
    "(() => { const d = document.querySelector('.book-card dialog.book-modal-dialog[open]'); if (d) { const det = d.querySelector('.modal-delete-disclosure'); if (det) det.open = false; d.close(); } })()",
  );
}

const longDeviceName = process.env.UI_CHECK_LONG_DEVICE_NAME ?? "";
const pickerReady = `(() => {
  const dialog = document.getElementById("device-picker-dialog");
  return !!dialog?.open && !!dialog.querySelector(".picker-options");
})()`;
const pickerCardWidths = `(() => {
  const dialog = document.getElementById("device-picker-dialog");
  const card = dialog.querySelector(".modal-card");
  const box = dialog.getBoundingClientRect();
  const outside = Array.from(dialog.querySelectorAll("button, a, input, label"))
    .map((el) => ({ el, rect: el.getBoundingClientRect() }))
    .filter(({ rect }) => rect.width > 0 && (rect.left < Math.max(0, box.left) - 1 || rect.right > Math.min(window.visualViewport.width, box.right) + 1))
    .map(({ el, rect }) => el.tagName.toLowerCase() + "." + el.className + " " + Math.round(rect.left) + ".." + Math.round(rect.right));
  return { scrollWidth: card.scrollWidth, clientWidth: card.clientWidth, dialogLeft: Math.round(box.left), dialogRight: Math.round(box.right), outside };
})()`;
const longDeviceProbe =`document.body.textContent.includes(${JSON.stringify(longDeviceName)})`;

async function auditDevicePicker(page, scope, results, failures) {
  const where = `${scope.lang} ${scope.viewport.name} device picker`;
  await waitFor(page, "document.documentElement.dataset.islands === 'ready'", `${where}: islands hydration`);
  await evaluate(page, "document.querySelector('.btn-send-modal').click()");
  try {
    await waitFor(page, pickerReady, `${where}: device list`, 5000);
  } catch {
    failures.push(`${where}: the device list never appears`);
    return;
  }
  if (longDeviceName && !(await evaluate(page, longDeviceProbe))) {
    failures.push(`${where}: long device name fixture is missing`);
  }
  const card = await evaluate(page, pickerCardWidths);
  if (card.scrollWidth > card.clientWidth + 1) {
    failures.push(`${where}: picker overflows (scrollWidth ${card.scrollWidth} > clientWidth ${card.clientWidth})`);
  }
  if (card.dialogLeft < 0 || card.dialogRight > scope.viewport.width + 1) {
    failures.push(`${where}: picker exceeds the viewport (${card.dialogLeft}..${card.dialogRight} > ${scope.viewport.width})`);
  }
  card.outside.forEach((control) => failures.push(`${where}: control outside the picker (dialog ${card.dialogLeft}..${card.dialogRight}) ${control}`));
  for (const theme of themes) {
    await evaluate(page, applyTheme(theme));
    const report = await evaluate(page, auditInPage(false, scope.viewport.width));
    recordReport(report, `${where} ${theme}`, results, { lang: scope.lang, viewport: scope.viewport.name, theme, path: "/ (device picker)" }, failures);
  }
  await evaluate(page, applyTheme("dark"));
  await evaluate(page, "document.getElementById('device-picker-dialog').close()");
}

const lookupReady = `(() => {
  const dialog = document.querySelector(".book-card dialog.book-modal-dialog[open]");
  return !!dialog?.querySelector(".lookup-candidate") && !!dialog.querySelector(".lookup-problem");
})()`;

async function auditOnlineLookup(page, scope, results, failures) {
  const where = `${scope.lang} ${scope.viewport.name} online lookup`;
  await waitFor(page, "document.documentElement.dataset.islands === 'ready'", `${where}: islands hydration`);
  await evaluate(
    page,
    "(() => { const d = document.querySelector('.book-card dialog.book-modal-dialog'); d.showModal(); d.querySelector('.btn-edit-toggle').click(); d.querySelector('.btn-online-lookup').click(); })()",
  );
  try {
    await waitFor(page, lookupReady, `${where}: candidates and the failed service`, 5000);
  } catch {
    failures.push(`${where}: the candidates and the failed service never appear`);
    return;
  }
  await auditThemes(page, scope, "/ (online lookup)", results, failures);
  await evaluate(page, "document.querySelector('.book-card dialog.book-modal-dialog[open] .lookup-use').click()");
  await auditThemes(page, scope, "/ (online lookup picked)", results, failures);
  await evaluate(page, "document.querySelector('.book-card dialog.book-modal-dialog[open]').close()");
}

async function auditDevicesFixture(page, scope, failures) {
  if (longDeviceName && !(await evaluate(page, longDeviceProbe))) {
    failures.push(`${scope.lang} ${scope.viewport.name} /settings/devices: long device name fixture is missing`);
  }
}

const maximumTabsToCard = 80;
const cardOpeners = [{ name: "title", selector: ".book-card .book-title-button" }];

const pressKey = (page, name) => page.keyboard.press(name);

const focusedOpenerProbe = (selector) => `(() => {
  const el = document.activeElement;
  if (!el || !el.matches(${JSON.stringify(selector)})) return null;
  const style = getComputedStyle(el);
  const ring = parseFloat(style.outlineWidth) + Math.max(0, parseFloat(style.outlineOffset));
  const rect = el.getBoundingClientRect();
  const card = el.closest(".book-card").getBoundingClientRect();
  return {
    tag: el.tagName.toLowerCase(),
    focusVisible: el.matches(":focus-visible"),
    outline: style.outlineStyle !== "none" && parseFloat(style.outlineWidth) >= 2,
    ringInsideCard: rect.left - ring >= card.left - 0.5 && rect.right + ring <= card.right + 0.5 && rect.top - ring >= card.top - 0.5,
  };
})()`;

const openerDialogOpen = "!!document.activeElement.closest('.book-card')?.querySelector('dialog.book-modal-dialog')?.open";
const anyDialogOpen = "!!document.querySelector('dialog.book-modal-dialog[open]')";

async function auditCardKeyboard(page, where, failures) {
  await waitFor(page, "document.documentElement.dataset.islands === 'ready'", `${where}: islands hydration`);
  await evaluate(page, "(() => { document.activeElement?.blur(); window.scrollTo(0, 0); })()");
  for (const opener of cardOpeners) {
    let focused = null;
    for (let step = 0; step < maximumTabsToCard && !focused; step += 1) {
      await pressKey(page, "Tab");
      focused = await evaluate(page, focusedOpenerProbe(opener.selector));
    }
    if (!focused) {
      failures.push(`${where}: card ${opener.name} is not reachable with Tab`);
      continue;
    }
    if (focused.tag !== "button" && focused.tag !== "a") failures.push(`${where}: card ${opener.name} is a ${focused.tag}, not a button or link`);
    if (!focused.focusVisible || !focused.outline) failures.push(`${where}: card ${opener.name} shows no focus ring`);
    if (!focused.ringInsideCard) failures.push(`${where}: card ${opener.name} focus ring is clipped by the card`);
    await pressKey(page, "Enter");
    try {
      await waitFor(page, openerDialogOpen, `${opener.name} dialog`, 3000);
    } catch {
      failures.push(`${where}: Enter on the card ${opener.name} does not open the details`);
      continue;
    }
    await pressKey(page, "Escape");
    await waitFor(page, `!${anyDialogOpen}`, `${opener.name} dialog close`, 3000);
  }
}

async function auditCardKeyboardThemes(page, scope, failures) {
  for (const theme of themes) {
    await navigate(page, baseUrl + "/");
    await evaluate(page, applyTheme(theme));
    await auditCardKeyboard(page, `${scope.lang} ${scope.viewport.name} ${theme} /`, failures);
  }
}

const maximumTabsToPager = 25;

const pagerFocusProbe = `(() => {
  const el = document.activeElement;
  return {
    skip: !!el && el.matches(".skip-to-pager"),
    card: !!el && !!el.closest(".book-card"),
    inPager: !!el && !!el.closest("#catalog-pager"),
    pagerLink: !!el && el.matches("#catalog-pager .pager-link"),
  };
})()`;

const skipLinkProbe = (viewportWidth) => `(() => {
  const el = document.activeElement;
  const channel = (value) => { const c = value / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const luminance = (color) => { const [r, g, b] = color.match(/[\\d.]+/g).map(Number); return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b); };
  const ratio = (a, b) => { const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x); return (hi + 0.05) / (lo + 0.05); };
  const style = getComputedStyle(el);
  const rect = el.getBoundingClientRect();
  return {
    text: el.textContent.trim(),
    href: el.getAttribute("href"),
    opacity: Number(style.opacity),
    width: Math.round(rect.width),
    height: Math.round(rect.height),
    inViewport: rect.left >= 0 && rect.right <= ${viewportWidth} + 0.5 && rect.top >= 0 && rect.bottom <= window.innerHeight + 0.5,
    ring: el.matches(":focus-visible") && style.outlineStyle !== "none" && parseFloat(style.outlineWidth) >= 2,
    contrast: Math.round(ratio(style.color, style.backgroundColor) * 100) / 100,
  };
})()`;

const skipLinkLabels = { en: "Skip to pagination", fr: "Aller à la pagination" };

async function auditPagerKeyboard(page, scope, theme, failures) {
  const where = `${scope.lang} ${scope.viewport.name} ${theme} ${pagedCatalog}`;
  await navigate(page, baseUrl + pagedCatalog);
  await evaluate(page, applyTheme(theme));
  await waitFor(page, "document.documentElement.dataset.islands === 'ready'", `${where}: islands hydration`);
  await evaluate(page, "(() => { document.activeElement?.blur(); window.scrollTo(0, 0); })()");
  let presses = 0;
  let focus = null;
  while (presses < maximumTabsToPager) {
    await pressKey(page, "Tab");
    presses += 1;
    focus = await evaluate(page, pagerFocusProbe);
    if (focus.skip || focus.card || focus.inPager) break;
  }
  if (!focus?.skip) {
    const reached = focus?.card ? "a book card" : focus?.inPager ? "the pager" : "nothing";
    failures.push(`${where}: no skip link to the pager before the cards (Tab ${presses} reached ${reached})`);
    return;
  }
  const skip = await evaluate(page, skipLinkProbe(scope.viewport.width));
  if (skip.text !== skipLinkLabels[scope.lang]) failures.push(`${where}: skip link reads ${JSON.stringify(skip.text)}`);
  if (skip.href !== "#catalog-pager") failures.push(`${where}: skip link points to ${skip.href}`);
  if (skip.opacity < 1 || !skip.inViewport) failures.push(`${where}: focused skip link is not shown (${JSON.stringify(skip)})`);
  if (skip.width < 44 || skip.height < 44) failures.push(`${where}: skip link target is ${skip.width}x${skip.height}px`);
  if (!skip.ring) failures.push(`${where}: skip link shows no focus ring`);
  if (skip.contrast < 4.5) failures.push(`${where}: skip link contrast ${skip.contrast}`);
  await pressKey(page, "Enter");
  try {
    await waitFor(page, `(${pagerFocusProbe}).inPager`, `${where}: focus moved to the pager`, 3000);
  } catch {
    failures.push(`${where}: Enter on the skip link does not move focus to the pager`);
    return;
  }
  await pressKey(page, "Tab");
  presses += 1;
  if (!(await evaluate(page, pagerFocusProbe)).pagerLink) failures.push(`${where}: Tab after the skip link does not reach a pager link`);
  if (presses > maximumTabsToPager) failures.push(`${where}: ${presses} Tab presses to reach the pager`);
}

async function auditPagerKeyboardThemes(page, scope, failures) {
  for (const theme of themes) {
    await auditPagerKeyboard(page, scope, theme, failures);
  }
}

async function auditSearchWidth(page, scope, path, results, failures) {
  const where = `${scope.lang} ${scope.viewport.name} ${path}`;
  const widths = await evaluate(page, searchWidthProbe);
  results.push({ lang: scope.lang, viewport: scope.viewport.name, path, searchInputWidth: widths });
  if (widths === null) {
    failures.push(`${where}: search input not found`);
    return;
  }
  const narrowest = Math.min(widths.natural, widths.squeezed);
  if (narrowest < minimumDesktopSearchWidth) {
    failures.push(`${where}: search input can shrink to ${narrowest}px (minimum ${minimumDesktopSearchWidth}px)`);
  }
}

const refusedForms = (attempt) => [
  { path: "/settings/devices", field: "dev-email", fill: { "dev-name": "Refused Reader", "dev-email": "not-an-address" } },
  { path: "/settings/smtp", field: "smtp_sender_email", fill: { smtp_host: "smtp.example.com", smtp_username: "sender", smtp_sender_email: "not-an-address", smtp_password: "secret-value" } },
  { path: "/login", field: "login-username", fill: { "login-username": `refused-${attempt}`, "login-password": "wrong-password" } },
];

const submitRefusedForm = (fill, field) => `(() => {
  Object.entries(${JSON.stringify(fill)}).forEach(([id, value]) => { document.getElementById(id).value = value; });
  const form = document.getElementById(${JSON.stringify(field)}).form;
  form.noValidate = true;
  form.requestSubmit();
})()`;

const refusedFieldProbe = (field) => `(() => {
  const channel = (value) => { const c = value / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const luminance = (color) => { const [r, g, b] = color.match(/[\\d.]+/g).map(Number); return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b); };
  const ratio = (a, b) => { const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x); return (hi + 0.05) / (lo + 0.05); };
  const opaqueBackground = (el) => {
    for (let node = el; node; node = node.parentElement) {
      const color = getComputedStyle(node).backgroundColor;
      const alpha = color.startsWith("rgba") ? Number(color.match(/[\\d.]+/g)[3]) : 1;
      if (alpha === 1) return color;
    }
    return getComputedStyle(document.body).backgroundColor;
  };
  const el = document.getElementById(${JSON.stringify(field)});
  const describedBy = el?.getAttribute("aria-describedby");
  const message = describedBy ? document.getElementById(describedBy) : null;
  return {
    path: location.pathname,
    focused: document.activeElement?.id ?? null,
    invalid: el?.getAttribute("aria-invalid") ?? null,
    messageRole: message?.getAttribute("role") ?? null,
    messageText: (message?.textContent ?? "").trim(),
    otherInvalid: [...document.querySelectorAll("[aria-invalid='true']")].map((node) => node.id).filter((id) => id !== ${JSON.stringify(field)} && id !== "login-password"),
    borderContrast: el ? Math.round(ratio(getComputedStyle(el).borderTopColor, opaqueBackground(el.parentElement)) * 100) / 100 : 0,
  };
})()`;

const minimumBorderContrast = 3;

async function submitAndWait(page, expression) {
  const loaded = page.waitForEvent("load", { timeout: 10000 }).catch(() => {});
  await evaluate(page, expression);
  await loaded;
  await sleep(page, 300);
}

async function auditRefusedForms(page, scope, results, failures) {
  for (const form of refusedForms(`${scope.lang}-${scope.viewport.name}`)) {
    const label = `${form.path} (refused)`;
    await navigate(page, baseUrl + form.path);
    await submitAndWait(page, submitRefusedForm(form.fill, form.field));
    for (const theme of themes) {
      await evaluate(page, applyTheme(theme));
      const where = `${scope.lang} ${scope.viewport.name} ${theme} ${label}`;
      const probe = await evaluate(page, refusedFieldProbe(form.field));
      results.push({ lang: scope.lang, viewport: scope.viewport.name, theme, path: label, refused: probe });
      if (probe.path !== form.path) failures.push(`${where}: browser left ${form.path} for ${probe.path}`);
      if (probe.focused !== form.field) failures.push(`${where}: focus on ${probe.focused}, expected ${form.field}`);
      if (probe.invalid !== "true") failures.push(`${where}: ${form.field} has aria-invalid=${probe.invalid}`);
      if (probe.messageRole !== "alert" || !probe.messageText) failures.push(`${where}: ${form.field} is not described by the alert (${probe.messageRole}, "${probe.messageText}")`);
      if (probe.otherInvalid.length) failures.push(`${where}: fields wrongly marked invalid ${probe.otherInvalid.join(", ")}`);
      if (probe.borderContrast < minimumBorderContrast) failures.push(`${where}: invalid border contrast ${probe.borderContrast} < ${minimumBorderContrast}`);
      const report = await evaluate(page, auditInPage(false, scope.viewport.width));
      recordReport(report, where, results, { lang: scope.lang, viewport: scope.viewport.name, theme, path: label }, failures);
    }
    await evaluate(page, applyTheme("dark"));
    await navigate(page, `${baseUrl}${form.path}`);
    const reloaded = await evaluate(page, `({ path: location.pathname, text: document.body.innerText.trim().length })`);
    if (reloaded.path !== form.path || reloaded.text === 0) failures.push(`${scope.lang} ${scope.viewport.name} ${label}: reload gave ${JSON.stringify(reloaded)}`);
  }
  await navigate(page, `${baseUrl}/api/devices/form`);
  const formEndpoint = await evaluate(page, `({ path: location.pathname, text: document.body.innerText.trim().length })`);
  if (formEndpoint.path !== "/settings/devices" || formEndpoint.text === 0) failures.push(`${scope.lang} ${scope.viewport.name} GET /api/devices/form gave ${JSON.stringify(formEndpoint)}`);
}

const cspViolationRecorder = `window.__cspViolations = [];
document.addEventListener("securitypolicyviolation", (event) => {
  window.__cspViolations.push(\`\${event.effectiveDirective} blocked \${event.blockedURI || "inline"} at \${event.sourceFile}:\${event.lineNumber}\`);
});`;
const islandsReady = "document.documentElement.dataset.islands === 'ready'";
const storeTheme = (theme) => `localStorage.setItem("foxing-theme", ${JSON.stringify(theme)})`;

async function auditCspViolations(page, where, failures) {
  try {
    await waitFor(page, islandsReady, "islands to hydrate");
  } catch {
    failures.push(`${where}: islands never hydrated`);
  }
  const violations = await evaluate(page, "window.__cspViolations ?? []");
  violations.forEach((violation) => failures.push(`${where}: content security policy violation: ${violation}`));
}

async function auditShellStability(page, scope, results, failures) {
  for (const theme of themes) {
    let reference = null;
    for (const path of shellPages) {
      await evaluate(page, storeTheme(theme));
      await navigate(page, baseUrl + path);
      await evaluate(page, applyTheme(theme));
      const where = `${scope.lang} ${scope.viewport.name} ${theme} ${path}`;
      const beforeHydration = await evaluate(page, shellProbe);
      await sleep(page, 1200);
      await auditCspViolations(page, where, failures);
      const shell = await evaluate(page, shellProbe);
      results.push({ lang: scope.lang, viewport: scope.viewport.name, theme, path, shell: shell.header });
      const expectedActive = expectedActiveLinks(path);
      compareShell(beforeHydration, shell, 1, expectedActive).forEach((problem) => failures.push(`${where}: header shifts after hydration: ${problem}`));
      compareShell(reference, shell, 1, expectedActive).forEach((problem) => failures.push(`${where}: shell differs from ${shellPages[0]}: ${problem}`));
      spacingProblems(shell).forEach((problem) => failures.push(`${where}: ${problem}`));
      reference ??= shell;
    }
  }
  await evaluate(page, 'localStorage.removeItem("foxing-theme")');
}

async function withPage(browser, lang, viewport, readerResponses, run) {
  const context = await browser.newContext({
    viewport: { width: viewport.width, height: viewport.height },
    deviceScaleFactor: viewport.mobile ? 3 : 1,
    isMobile: viewport.mobile,
    reducedMotion: "reduce",
  });
  try {
    await context.addCookies([
      { name: "foxing_session", value: sessionCookie, url: baseUrl },
      { name: "foxing_lang", value: lang, url: baseUrl },
    ]);
    await context.addInitScript(cspViolationRecorder);
    const page = await context.newPage();
    page.on("response", (response) => {
      if (response.url().includes("/reader-content/")) readerResponses.push({ url: response.url(), status: response.status() });
    });
    await run(page);
  } finally {
    await context.close();
  }
}

async function auditLanguage(browser, lang, readerPath, results, failures, readerResponses) {
  for (const viewport of viewports) {
    const scope = { lang, viewport };
    await withPage(browser, lang, viewport, readerResponses, async (page) => {
      for (const path of pages) {
        await navigate(page, baseUrl + path);
        await auditThemes(page, scope, path, results, failures);
        await auditInsets(page, scope, path);
        if (errorPages.includes(path)) {
          await auditErrorPage(page, scope, path, results, failures);
        }
        if (path === "/") {
          await auditModals(page, scope, results, failures);
          await auditCardKeyboardThemes(page, scope, failures);
          await auditPagerKeyboardThemes(page, scope, failures);
          await navigate(page, baseUrl + "/");
          await auditDevicePicker(page, scope, results, failures);
          await navigate(page, baseUrl + "/");
          await auditOnlineLookup(page, scope, results, failures);
        }
        if (path === "/settings/devices") {
          await auditDevicesFixture(page, scope, failures);
        }
        if (!viewport.mobile && (path === "/" || path.startsWith("/?q="))) {
          await auditSearchWidth(page, scope, path, results, failures);
        }
      }
      await auditShellStability(page, scope, results, failures);
      await auditRefusedForms(page, scope, results, failures);
      if (readerPath) {
        await navigate(page, baseUrl + readerPath);
        await sleep(page, 1500);
        await auditCspViolations(page, `${scope.lang} ${scope.viewport.name} ${readerPath}`, failures);
        await auditThemes(page, scope, readerPath, results, failures);
      }
    });
  }
  for (const viewport of narrowViewports) {
    const scope = { lang, viewport };
    await withPage(browser, lang, viewport, readerResponses, async (page) => {
      for (const path of readerPath ? [...pages, readerPath] : pages) {
        await navigate(page, baseUrl + path);
        await auditLayout(page, scope, path, results, failures);
      }
    });
  }
}

test("pages hold together in every language, viewport and theme", async ({ browser }) => {
  test.skip(!baseUrl || !sessionCookie, "UI_CHECK_BASE_URL and UI_CHECK_SESSION are required");
  const failures = [];
  const results = [];
  const readerResponses = [];
  const readerPath = readerFileId ? `/reader/${readerFileId}` : null;

  await Promise.all(languages.map((lang) => auditLanguage(browser, lang, readerPath, results, failures, readerResponses)));

  if (readerPath) {
    const ok = readerResponses.filter((r) => r.status === 200);
    const denied = readerResponses.filter((r) => r.status >= 400);
    results.push({ viewport: "all", path: readerPath, readerResponses });
    if (ok.length === 0) failures.push("reader: sandboxed chapter never loaded (no 200 from /reader-content/)");
    denied.forEach((r) => failures.push(`reader: ${r.status} for ${r.url}`));
  }

  settleInsetFindings(failures);
  const modalReport = results.filter((r) => r.modals).map((r) => ({ lang: r.lang, viewport: r.viewport, modals: r.modals }));
  const searchWidths = results.filter((r) => r.searchInputWidth !== undefined).map((r) => `${r.lang} ${r.viewport} ${r.path}: ${JSON.stringify(r.searchInputWidth)}`);
  const refusedChecks = results.filter((r) => r.refused).length;
  console.log(JSON.stringify({ checked: results.length, refusedChecks, modals: modalReport, searchWidths }, null, 2));
  expect(failures).toEqual([]);
});
