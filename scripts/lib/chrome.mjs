import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const defaultChromePath = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

export function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitForDebugPort(profileDir, chrome) {
  const portFile = join(profileDir, "DevToolsActivePort");
  for (let attempt = 0; attempt < 200; attempt += 1) {
    if (chrome.exitCode !== null) throw new Error(`Chrome exited early with code ${chrome.exitCode}`);
    if (existsSync(portFile)) {
      const port = Number(readFileSync(portFile, "utf8").split("\n")[0]);
      if (port > 0) return port;
    }
    await sleep(100);
  }
  throw new Error("Chrome did not publish its remote debugging port");
}

async function openTarget(debugPort) {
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
        send(method, params = {}, sessionId = undefined) {
          const id = nextId++;
          socket.send(JSON.stringify({ id, method, params, sessionId }));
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

export async function navigate(page, url) {
  const loaded = new Promise((resolve) => page.on((m) => m.method === "Page.loadEventFired" && resolve()));
  await page.send("Page.navigate", { url });
  await Promise.race([loaded, sleep(10000)]);
  await sleep(300);
}

export async function evaluate(page, expression) {
  const { result, exceptionDetails } = await page.send("Runtime.evaluate", {
    expression,
    returnByValue: true,
    awaitPromise: true,
  });
  if (exceptionDetails) throw new Error(`page evaluation failed: ${exceptionDetails.text} ${JSON.stringify(exceptionDetails.exception?.description ?? "")}`);
  return result.value;
}

export async function waitFor(page, expression, description, timeoutMs = 8000) {
  const deadline = Date.now() + timeoutMs;
  let lastEvaluationError = null;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(page, expression)) return;
      lastEvaluationError = null;
    } catch (error) {
      lastEvaluationError = error;
    }
    await sleep(100);
  }
  const cause = lastEvaluationError ? ` (${lastEvaluationError.message})` : "";
  throw new Error(`timed out waiting for ${description}${cause}`);
}

export async function withChrome({ chromePath = defaultChromePath, sessionCookie, baseUrl }, run) {
  const profileDir = mkdtempSync(join(tmpdir(), "foxing-chrome-"));
  const chrome = spawn(
    chromePath,
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${profileDir}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-gpu",
      ...(process.env.CHROME_EXTRA_ARGS ?? "").split(" ").filter(Boolean),
    ],
    { stdio: "ignore" },
  );
  const stopChrome = () => chrome.kill("SIGKILL");
  process.once("exit", stopChrome);
  try {
    const debugPort = await waitForDebugPort(profileDir, chrome);
    const page = await openTarget(debugPort);
    await page.send("Page.enable");
    await page.send("Network.enable");
    await page.send("Runtime.enable");
    if (sessionCookie) {
      const origin = new URL(baseUrl);
      await page.send("Network.setCookie", { name: "foxing_session", value: sessionCookie, domain: origin.hostname, path: "/" });
    }
    try {
      return await run(page);
    } finally {
      page.close();
    }
  } finally {
    stopChrome();
    process.removeListener("exit", stopChrome);
    await sleep(300);
    rmSync(profileDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
}
