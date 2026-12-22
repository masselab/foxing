export const defaultOptions = {
  minInset: 8,
  minGap: 4,
  maxAsymmetry: 2,
  pillMaxHeight: 48,
  tinyMax: 32,
  exemptSelector: "[data-inset=bleed], img, svg, canvas, video, iframe, dialog, body, html",
};

export function buildInsetProbe(options = {}) {
  const o = { ...defaultOptions, ...options };
  return `(() => {
  const o = ${JSON.stringify(o)};
  const round = (n) => Math.round(n * 10) / 10;
  const clear = (c) => c === "rgba(0, 0, 0, 0)" || c === "transparent";
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none" && !el.closest("dialog:not([open])");
  };
  const describe = (el) => el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") + (typeof el.className === "string" && el.className.trim() ? "." + el.className.trim().split(/\\s+/).join(".") : "");
  const isObject = (el) => {
    const s = getComputedStyle(el);
    const sides = ["Top", "Right", "Bottom", "Left"].filter((side) => parseFloat(s["border" + side + "Width"]) > 0 && s["border" + side + "Style"] !== "none").length;
    const parent = el.parentElement ? getComputedStyle(el.parentElement).backgroundColor : "rgba(0, 0, 0, 0)";
    const filled = !clear(s.backgroundColor) && s.backgroundColor !== parent;
    return sides >= 3 || filled;
  };
  const contentBox = (el) => {
    const outer = el.getBoundingClientRect();
    let left = Infinity, right = -Infinity, top = Infinity, bottom = -Infinity, bleed = false, spanX = false, spanY = false;
    const add = (r) => { if (r.width === 0 && r.height === 0) return; left = Math.min(left, r.left); right = Math.max(right, r.right); top = Math.min(top, r.top); bottom = Math.max(bottom, r.bottom); };
    for (const node of el.childNodes) {
      if (node.nodeType === 3 && node.textContent.trim()) {
        const range = document.createRange();
        range.selectNodeContents(node);
        [...range.getClientRects()].forEach(add);
      } else if (node.nodeType === 1 && visible(node)) {
        if (node.matches(o.exemptSelector) || node.querySelector("img, svg, canvas, video")) bleed = true;
        const r = node.getBoundingClientRect();
        if (r.left <= outer.left + 2 && r.right >= outer.right - 2) spanX = true;
        if (r.top <= outer.top + 2 && r.bottom >= outer.bottom - 2) spanY = true;
        add(r);
      }
    }
    return left === Infinity ? null : { left, right, top, bottom, bleed, spanX, spanY };
  };
  const problems = [];
  for (const el of document.querySelectorAll("body *")) {
    if (!visible(el) || el.matches(o.exemptSelector) || !isObject(el)) continue;
    const box = contentBox(el);
    if (!box || box.bleed) continue;
    const r = el.getBoundingClientRect();
    const inset = { left: box.left - r.left, right: r.right - box.right, top: box.top - r.top, bottom: r.bottom - box.bottom };
    const pill = r.height <= o.pillMaxHeight;
    const radius = Math.min(...["borderTopLeftRadius", "borderTopRightRadius", "borderBottomLeftRadius", "borderBottomRightRadius"].map((name) => parseFloat(getComputedStyle(el)[name])));
    const insets = Object.values(inset);
    const track = radius >= Math.min(r.width, r.height) / 2 - 1 && Math.max(...insets) - Math.min(...insets) <= 1 && Math.min(...insets) >= 3;
    const tiny = r.width <= o.tinyMax && r.height <= o.tinyMax;
    if (track || tiny || box.spanX || box.spanY) continue;
    for (const side of pill ? ["left", "right"] : ["left", "right", "top", "bottom"]) {
      if (inset[side] < o.minInset - 0.5) problems.push({ kind: "inset", element: describe(el), side, inset: round(inset[side]), minimum: o.minInset });
    }
    const spans = (box.right - box.left) / r.width;
    if (spans >= 0.9 && Math.abs(inset.left - inset.right) > o.maxAsymmetry) {
      problems.push({ kind: "asymmetry", element: describe(el), left: round(inset.left), right: round(inset.right) });
    }
  }
  for (const el of document.querySelectorAll("body *")) {
    const s = getComputedStyle(el);
    if ((s.display !== "flex" && s.display !== "grid" && s.display !== "inline-flex") || !visible(el)) continue;
    const items = [...el.children].filter((child) => visible(child) && isObject(child));
    if (items.length < 2) continue;
    const rows = new Map();
    for (const item of items) {
      const r = item.getBoundingClientRect();
      const key = Math.round(r.top / 4);
      if (!rows.has(key)) rows.set(key, []);
      rows.get(key).push(r);
    }
    for (const row of rows.values()) {
      const sorted = row.sort((a, b) => a.left - b.left);
      const gaps = sorted.slice(1).map((r, i) => r.left - sorted[i].right);
      if (gaps.length === 0) continue;
      const tight = gaps.filter((g) => g > 0.5 && g < o.minGap);
      if (tight.length) problems.push({ kind: "gap", element: describe(el), gaps: gaps.map(round), minimum: o.minGap });
      else if (gaps.length > 1 && Math.max(...gaps) - Math.min(...gaps) > 1) problems.push({ kind: "uneven-gap", element: describe(el), gaps: gaps.map(round) });
    }
  }
  return problems;
})()`;
}

export function describeInsetProblem(problem) {
  if (problem.kind === "inset") return `${problem.element}: ${problem.side} inset ${problem.inset}px < ${problem.minimum}px`;
  if (problem.kind === "asymmetry") return `${problem.element}: uneven insets left ${problem.left}px, right ${problem.right}px`;
  if (problem.kind === "gap") return `${problem.element}: gap ${problem.gaps.join(", ")}px between siblings, below ${problem.minimum}px`;
  return `${problem.element}: uneven gaps ${problem.gaps.join(", ")}px`;
}
