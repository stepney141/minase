import { execFileSync } from "node:child_process";
import { parseArgs } from "node:util";
import puppeteer from "puppeteer-core";
import { preview } from "vite";

const { values } = parseArgs({
  options: { page: { type: "string" }, browser: { type: "string" }, query: { type: "string" } },
});
const { page: pageName, browser: browserName, query } = values;
if (!["script", "deep", "preview", "no-jspi"].includes(pageName) ||
    (browserName !== "chrome" && browserName !== "firefox")) {
  throw new Error("Usage: npm run check:browsers -- --page script|deep|preview|no-jspi --browser chrome|firefox [--query 'key=value']");
}

const command = browserName === "chrome" ? "google-chrome-stable" : "firefox";
const executablePath = execFileSync("sh", ["-c", 'command -v "$1"', "sh", command], { encoding: "utf8" }).trim();
const host = "127.0.0.1";
const server = await preview({ logLevel: "silent", preview: { host, port: 0 } });
try {
  const { port } = server.httpServer.address();
  const path = pageName === "no-jspi" ? server.config.base : `${server.config.base}${pageName}/`;
  const url = new URL(path, `http://${host}:${port}`);
  if (query !== undefined) url.search = query;
  // The no-jspi check reads the screen text in Japanese.
  if (pageName === "no-jspi") url.searchParams.set("lang", "ja");
  const browser = await puppeteer.launch({
    browser: browserName,
    protocol: browserName === "firefox" ? "webDriverBiDi" : "cdp",
    executablePath,
    headless: true,
    // Chromium's V8 has no JSPI-only switch; jitless disables WebAssembly, including JSPI.
    ...(pageName === "no-jspi" && (browserName === "chrome"
      ? { args: ["--js-flags=--jitless"] }
      : { extraPrefsFirefox: { "javascript.options.wasm_js_promise_integration": false } })),
  });
  try {
    const page = await browser.newPage();
    const { promise: failed, reject } = Promise.withResolvers();
    page.once("pageerror", reject);
    const result = async () => {
      await page.goto(url.href, { waitUntil: "domcontentloaded" });
      if (pageName === "no-jspi") {
        await page.waitForFunction(
          () => document.querySelector("#unsupported-browser") || document.querySelector("#settings-form"),
          { timeout: 8_000 },
        );
        return JSON.stringify(await page.evaluate((browserName) => {
          const reason = document.querySelector("#unsupported-browser")?.innerText ?? null;
          const wasm = globalThis.WebAssembly;
          const webAssembly = typeof wasm === "object";
          const jspi = {
            Suspending: typeof wasm?.Suspending === "function",
            promising: typeof wasm?.promising === "function",
          };
          const gameShown = document.querySelector("#settings-form") !== null;
          const pass = !jspi.Suspending && !jspi.promising && !gameShown &&
            (browserName !== "firefox" || webAssembly) &&
            reason !== null && reason.includes("WebAssembly の JSPI に対応していません") &&
            reason.includes("Chrome") && reason.includes("137") && reason.includes("Firefox 153");
          return { pass, userAgent: navigator.userAgent, webAssembly, jspi, gameShown, reason };
        }, browserName), null, 2);
      }
      await page.waitForFunction(() => document.querySelector("#report")?.getAttribute("data-done") === "true", {
        timeout: pageName === "deep" ? 900_000 : 240_000,
      });
      return page.$eval("#report", (field) => field.value);
    };
    const json = await Promise.race([result(), failed]);
    process.stdout.write(`${json}\n`);
    process.exitCode = JSON.parse(json).pass ? 0 : 1;
  } finally {
    await browser.close();
  }
} finally {
  await server.close();
}
