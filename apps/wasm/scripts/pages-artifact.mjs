import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { copyFile, cp, mkdir, readdir, readFile } from "node:fs/promises";
import { extname, join, resolve, sep } from "node:path";
import { JSDOM } from "jsdom";
import { parseSync, Visitor } from "vite";

const wasmUrl = new URL("https://stepney141.net/minase/wasm/");
const base = wasmUrl.pathname;
const networkUrlPrefix = `${base}nets/`;
const legacyReferences = ["minase-chushogi-wasm", "github.com/stepney141/minase-chushogi-ui"];
const publicPages = ["index.html", "script/index.html", "deep/index.html", "preview/index.html"];
const diagnosticScripts = ["deep/deep-recursion-k473.usi", "deep/deep-recursion.usi"];

class PagesArtifactError extends Error {
  constructor(code, message, options) {
    super(message, options);
    this.name = "PagesArtifactError";
    this.code = code;
  }
}

function checkAsset(file, reference, wasm, files, externalLink = false) {
  const url = URL.parse(reference, wasmUrl);
  if (url === null) {
    throw new PagesArtifactError("INVALID_ASSET_URL", `${file}: invalid URL: ${reference}`);
  }
  const webUrl = url.protocol === "https:" || url.protocol === "http:";
  if (webUrl && externalLink && url.hostname !== wasmUrl.hostname) {
    return;
  }
  if (!webUrl || !reference.startsWith(base) || !url.pathname.startsWith(base) ||
      /%2f|%5c/i.test(url.pathname)) {
    throw new PagesArtifactError("INVALID_ASSET_URL", `${file}: asset must start with ${base}: ${reference}`);
  }
  let assetPath;
  try {
    assetPath = decodeURIComponent(url.pathname.slice(base.length));
  } catch (cause) {
    throw new PagesArtifactError("INVALID_ASSET_URL", `${file}: invalid URL path: ${reference}`, { cause });
  }
  const target = resolve(wasm, url.pathname.endsWith("/") ? `${assetPath}index.html` : assetPath);
  if (!target.startsWith(wasm + sep) || !files.has(target)) {
    throw new PagesArtifactError("MISSING_ASSET", `${file}: asset does not resolve to a file: ${reference}`);
  }
}

function checkHtml(file, text, wasm, files, landing) {
  const document = JSDOM.fragment(text);
  if (landing && !document.querySelector(`a[href="${base}"]`)) {
    throw new PagesArtifactError("MISSING_LANDING_LINK", `${file}: missing link to ${base}`);
  }
  let hasEntryScript = false;
  for (const element of document.querySelectorAll("[src], [href]")) {
    for (const attribute of ["src", "href"]) {
      const reference = element.getAttribute(attribute);
      if (reference === null) {
        continue;
      }
      checkAsset(file, reference, wasm, files, element.localName === "a" && attribute === "href");
      if (element.localName === "script" && attribute === "src") {
        hasEntryScript = true;
      }
    }
  }
  if (!landing && !hasEntryScript) {
    throw new PagesArtifactError("MISSING_ENTRY_SCRIPT", `${file}: missing an entry script with a src attribute`);
  }
}

function checkCss(file, text, wasm, files) {
  // Consume comments and ordinary CSS strings rather than treating their text as a URL.
  const tokens = /\/\*[\s\S]*?\*\/|(?<![\w-])url\(\s*(?:"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'|((?:\\.|[^\s\\'")])*))\s*\)|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'/gi;
  for (const [, doubleQuoted, singleQuoted, unquoted] of text.matchAll(tokens)) {
    const reference = doubleQuoted ?? singleQuoted ?? unquoted;
    if (reference !== undefined && !/^data:/i.test(reference)) {
      checkAsset(file, reference, wasm, files);
    }
  }
}

function checkJavaScript(file, text, wasm, files) {
  const { program, errors } = parseSync(file, text);
  if (errors.length > 0) {
    throw new PagesArtifactError("INVALID_JAVASCRIPT", `${file}: ${errors[0].message}`);
  }
  let hasNetworkUrl = false;
  function checkLiteral(reference, isStatic) {
    if (!reference?.startsWith(base)) {
      return;
    }
    if (reference.startsWith(networkUrlPrefix)) {
      hasNetworkUrl = true;
    }
    if (isStatic && !reference.includes("${") && !reference.endsWith("/")) {
      checkAsset(file, reference, wasm, files);
    }
  }
  new Visitor({
    Literal(node) {
      if (typeof node.value === "string") {
        checkLiteral(node.value, true);
      }
    },
    TemplateLiteral(node) {
      checkLiteral(node.quasis[0].value.cooked, node.expressions.length === 0);
    },
  }).visit(program);
  return hasNetworkUrl;
}

async function checkNet(wasm, files, net) {
  if (!Number.isSafeInteger(net?.bytes) || net.bytes < 1 ||
      typeof net.sha256 !== "string" || !/^[a-f0-9]{64}$/.test(net.sha256)) {
    throw new PagesArtifactError("INVALID_NETWORK_DEFINITION", "Invalid network byte length or SHA-256");
  }
  const path = join(wasm, "nets", `${net.sha256}.nnue`);
  if (!files.has(path)) {
    throw new PagesArtifactError("MISSING_NETWORK", `Missing evaluation network: ${path}`);
  }
  const hash = createHash("sha256");
  let bytes = 0;
  for await (const chunk of createReadStream(path)) {
    bytes += chunk.length;
    hash.update(chunk);
  }
  if (bytes !== net.bytes) {
    throw new PagesArtifactError("NETWORK_LENGTH_MISMATCH", `Network length mismatch: expected ${net.bytes} bytes, got ${bytes}`);
  }
  const sha256 = hash.digest("hex");
  if (sha256 !== net.sha256) {
    throw new PagesArtifactError("NETWORK_HASH_MISMATCH", `Network SHA-256 mismatch: expected ${net.sha256}, got ${sha256}`);
  }
}

export async function verifyPagesArtifact(directory, net) {
  const root = resolve(directory);
  const landing = join(root, "index.html");
  const wasm = join(root, "wasm");
  const replay = join(wasm, "replay");
  const pages = new Set([landing, ...publicPages.map((page) => join(wasm, page))]);
  const files = new Set();
  for (const entry of await readdir(root, { recursive: true, withFileTypes: true })) {
    const path = join(entry.parentPath, entry.name);
    if (path === replay) {
      throw new PagesArtifactError("REPLAY_PUBLISHED", `Replay must not be published: ${path}`);
    }
    if (entry.isSymbolicLink()) {
      throw new PagesArtifactError("SYMLINK_PUBLISHED", `Pages artifact must not contain symbolic links: ${path}`);
    }
    if (entry.isFile()) {
      files.add(path);
    }
  }
  for (const page of pages) {
    if (!files.has(page)) {
      throw new PagesArtifactError("MISSING_PAGE", `Missing Pages HTML file: ${page}`);
    }
  }
  for (const script of diagnosticScripts) {
    if (!files.has(join(wasm, script))) {
      throw new PagesArtifactError("MISSING_DIAGNOSTIC_SCRIPT", `Missing diagnostic script: ${script}`);
    }
  }
  let hasNetworkUrl = false;
  for (const path of files) {
    const extension = extname(path).toLowerCase();
    const html = extension === ".html" || extension === ".htm";
    const css = extension === ".css";
    const js = extension === ".js" || extension === ".mjs" || extension === ".cjs";
    if (!html && !css && !js) {
      continue;
    }
    if (html && !pages.has(path)) {
      throw new PagesArtifactError("UNEXPECTED_PAGE", `Unexpected Pages HTML file: ${path}`);
    }
    const text = await readFile(path, "utf8");
    const legacy = legacyReferences.find((reference) => text.includes(reference));
    if (legacy !== undefined) {
      throw new PagesArtifactError("LEGACY_REFERENCE", `${path}: contains the old reference ${legacy}`);
    }
    if (html) {
      checkHtml(path, text, wasm, files, path === landing);
    } else if (css) {
      checkCss(path, text, wasm, files);
    } else if (checkJavaScript(path, text, wasm, files)) {
      hasNetworkUrl = true;
    }
  }
  if (!hasNetworkUrl) {
    throw new PagesArtifactError("MISSING_NETWORK_URL", `JavaScript does not reference ${networkUrlPrefix}`);
  }
  await checkNet(wasm, files, net);
}

if (process.argv[1] === import.meta.filename) {
  if (process.argv.length !== 3 || !process.argv[2].trim()) {
    throw new Error("Usage: npm run pages:artifact --workspace apps/wasm -- <output-directory>");
  }
  const output = resolve(process.argv[2]);
  await mkdir(output);
  await copyFile(new URL("../pages/index.html", import.meta.url), join(output, "index.html"));
  await cp(new URL("../site/dist/", import.meta.url), join(output, "wasm"), { recursive: true });
  const { default: net } = await import("../../standard-net.json", { with: { type: "json" } });
  await verifyPagesArtifact(output, net);
  console.log(`Verified Pages artifact: ${output}`);
}
