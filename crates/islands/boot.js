import init, * as islands from "./islands.js";

const pendingChildrenCallbacks = [];

async function hydrateIsland(element) {
  const name = element.dataset.component;
  const hydrateFn = islands[name];
  if (!hydrateFn) {
    console.error(`No WASM function for island ${name}`);
    return;
  }
  const childrenCallback = pendingChildrenCallbacks[pendingChildrenCallbacks.length - 1];
  if (childrenCallback) childrenCallback();
  await hydrateFn(element);
}

async function traverse(node) {
  if (node.nodeType !== Node.ELEMENT_NODE) return;
  if (node.id === "catalog-section") return;
  const tag = node.tagName.toLowerCase();
  if (tag === "leptos-island") {
    await hydrateIsland(node);
    for (const child of node.children) await traverse(child);
    return;
  }
  if (tag === "leptos-children") {
    pendingChildrenCallbacks.push(node.$$on_hydrate);
    for (const child of node.children) await traverse(child);
    pendingChildrenCallbacks.pop();
    return;
  }
  for (const child of node.children) await traverse(child);
}

await init();
islands.hydrate();
await traverse(document.body);
islands.hydrate_catalog_section();
document.documentElement.dataset.islands = "ready";
