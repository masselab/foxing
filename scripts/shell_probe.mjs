export const shellPages = ["/", "/?per_page=1", "/?q=Fixture", "/settings/devices", "/settings/smtp", "/settings/import", "/settings/plugins", "/opds/portal", "/does-not-exist"];

const pagesOutsideNavigation = new Set(["/does-not-exist"]);

export const expectedActiveLinks = (path) => (pagesOutsideNavigation.has(path) ? 0 : 1);

export const shellProbe = `(() => {
  const round = (n) => Math.round(n * 10) / 10;
  const box = (el) => {
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return { x: round(r.left), y: round(r.top + scrollY), w: round(r.width), h: round(r.height) };
  };
  const headers = [...document.querySelectorAll("header")];
  const header = document.querySelector("header.site-header");
  const rendered = (el) => el.getBoundingClientRect().width > 0;
  const links = header ? [...header.querySelectorAll(".site-nav-link")].filter(rendered) : [];
  const tools = header ? [...header.querySelectorAll(".site-tools > *")].filter(rendered) : [];
  const gaps = (items) => items.slice(1).map((el, i) => round(el.getBoundingClientRect().left - items[i].getBoundingClientRect().right));
  const container = document.querySelector(".container");
  const footer = document.querySelector("footer.site-footer");
  return {
    footerCount: document.querySelectorAll("footer").length,
    siteFooterCount: document.querySelectorAll("footer.site-footer").length,
    footer: box(footer),
    footerHome: footer ? box(footer.querySelector("a[href='/']")) : null,
    headerCount: headers.length,
    siteHeaderCount: document.querySelectorAll("header.site-header").length,
    header: box(header),
    brand: box(header?.querySelector(".site-brand")),
    nav: box(header?.querySelector(".site-nav")),
    links: links.map(box),
    tools: tools.map(box),
    navGaps: gaps(links),
    toolGaps: gaps(tools),
    active: links.filter((l) => l.getAttribute("aria-current") === "page").length,
    container: box(container),
  };
})()`;

const sameBox = (a, b, tolerance) => a && b && ["x", "y", "w", "h"].every((k) => Math.abs(a[k] - b[k]) <= tolerance);
const sameBoxes = (a, b, tolerance) => a.length === b.length && a.every((box, i) => sameBox(box, b[i], tolerance));

const sameColumn = (a, b, tolerance) => a && b && ["x", "w"].every((k) => Math.abs(a[k] - b[k]) <= tolerance);

export function compareShell(reference, current, tolerance = 1, expectedActive = 1) {
  const problems = [];
  if (current.siteFooterCount !== 1) problems.push(`expected exactly one footer.site-footer, found ${current.siteFooterCount}`);
  if (current.footerCount !== 1) problems.push(`expected exactly one <footer>, found ${current.footerCount}`);
  if (current.footer && !current.footerHome) problems.push("footer has no link back to the library");
  if (current.siteHeaderCount !== 1) problems.push(`expected exactly one header.site-header, found ${current.siteHeaderCount}`);
  if (current.headerCount !== 1) problems.push(`expected exactly one <header>, found ${current.headerCount}`);
  if (current.active !== expectedActive) problems.push(`expected ${expectedActive} active nav link, found ${current.active}`);
  if (!reference || !current.header) return problems;
  if (!sameBox(reference.header, current.header, tolerance)) problems.push(`header box moved ${JSON.stringify(reference.header)} -> ${JSON.stringify(current.header)}`);
  if (!sameBox(reference.brand, current.brand, tolerance)) problems.push(`brand moved ${JSON.stringify(reference.brand)} -> ${JSON.stringify(current.brand)}`);
  if (!sameBox(reference.nav, current.nav, tolerance)) problems.push(`nav moved ${JSON.stringify(reference.nav)} -> ${JSON.stringify(current.nav)}`);
  if (!sameBoxes(reference.links, current.links, tolerance)) problems.push(`nav links moved ${JSON.stringify(reference.links)} -> ${JSON.stringify(current.links)}`);
  if (!sameColumn(reference.footer, current.footer, tolerance)) problems.push(`footer column moved ${JSON.stringify(reference.footer)} -> ${JSON.stringify(current.footer)}`);
  if (!sameBoxes(reference.tools, current.tools, tolerance)) problems.push(`tool buttons moved ${JSON.stringify(reference.tools)} -> ${JSON.stringify(current.tools)}`);
  if (reference.container && current.container && Math.abs(reference.container.x - current.container.x) > tolerance) problems.push(`container left edge moved ${reference.container.x} -> ${current.container.x}`);
  return problems;
}

export function spacingProblems(shell, minimumGap = 4) {
  const problems = [];
  const tooTight = [...shell.navGaps, ...shell.toolGaps].filter((gap) => gap < minimumGap);
  if (tooTight.length) problems.push(`gaps between header buttons below ${minimumGap}px: ${tooTight.join(", ")}`);
  const uneven = (gaps) => gaps.length > 1 && Math.max(...gaps) - Math.min(...gaps) > 1;
  if (uneven(shell.navGaps)) problems.push(`uneven nav gaps ${shell.navGaps.join(", ")}`);
  if (uneven(shell.toolGaps)) problems.push(`uneven tool gaps ${shell.toolGaps.join(", ")}`);
  return problems;
}
