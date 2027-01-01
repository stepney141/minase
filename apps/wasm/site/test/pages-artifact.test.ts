import { execFile } from "node:child_process";
import { mkdir, mkdtemp, readdir, readFile, rm, unlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
// @ts-expect-error The standalone Node CLI is not part of the TypeScript project.
import { verifyPagesArtifact } from "../../scripts/pages-artifact.mjs";

const base = "/minase/wasm/";
const landing = `<a href="${base}">minase</a>`;
const script = `<script src="${base}assets/main.js"></script>`;
const net = {
  bytes: 3,
  sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
};
const netPath = `wasm/nets/${net.sha256}.nnue`;
const scriptPath = "wasm/assets/main.js";
const stylePath = "wasm/assets/main.css";
const networkUrl = 'const network = `/minase/wasm/nets/${hash}.nnue`;';
const pages = ["wasm/index.html", "wasm/script/index.html", "wasm/deep/index.html", "wasm/preview/index.html"];
const scripts = ["wasm/deep/deep-recursion.usi", "wasm/deep/deep-recursion-k473.usi"];

describe("Pages artifact validation", () => {
  let root: string;

  const put = (path: string, value: string) => writeFile(join(root, path), value);
  const check = () => verifyPagesArtifact(root, net);

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "minase-pages-"));
    const files = [
      ["index.html", landing],
      ...pages.map((page) => [page, script]),
      ...scripts.map((path) => [path, "isready\n"]),
      [netPath, "abc"],
      [scriptPath, networkUrl],
    ];
    for (const [path, value] of files) {
      await mkdir(dirname(join(root, path)), { recursive: true });
      await put(path, value);
    }
  });

  afterEach(async () => {
    await rm(root, { recursive: true });
  });

  it("accepts local HTML, CSS and JavaScript assets and an external web link", async () => {
    await put("index.html", `${landing}<a href="https://example.org/">Documentation</a>`);
    await put("wasm/index.html", `${script}<link rel="stylesheet" href="${base}assets/main.css">`);
    await put(stylePath, `
      /* url(${base}not-a-reference) */
      p { background: URL("${base}assets/icon.svg?theme=dark#tip") }
      i { background: url(data:image/gif;base64,AA==) }
    `);
    await put("wasm/assets/icon.svg", "<svg/>");
    await put(scriptPath, [
      networkUrl,
      `const path = '${base}assets/icon.svg';`,
      'const sheet = `/minase/wasm/assets/main.css`;',
      `const directory = "${base}assets/";`,
      `// '${base}not-a-reference'`,
    ].join("\n"));
    await expect(check()).resolves.toBeUndefined();
  });

  it.each(pages)("rejects a missing public page: %s", async (path) => {
    await unlink(join(root, path));
    await expect(check()).rejects.toMatchObject({ code: "MISSING_PAGE" });
  });

  it("rejects a landing page missing the app link", async () => {
    await put("index.html", "<p>minase</p>");
    await expect(check()).rejects.toMatchObject({ code: "MISSING_LANDING_LINK" });
  });

  it.each(pages)("rejects a public page without an entry script: %s", async (path) => {
    await put(path, `<a href="${base}">minase</a><script>/* inline */</script>`);
    await expect(check()).rejects.toMatchObject({ code: "MISSING_ENTRY_SCRIPT" });
  });

  it.each([
    ["wasm/deep/index.html", `<link href="${base}assets/missing.css">`],
    ["index.html", `<img src="${base}assets/missing.svg">`],
  ])("rejects a missing HTML asset in %s", async (path, element) => {
    await put(path, (path === "index.html" ? landing : script) + element);
    await expect(check()).rejects.toMatchObject({ code: "MISSING_ASSET" });
  });

  it.each([
    '<script src="https://example.org/entry.js"></script>',
    '<link href="//example.org/entry.css">',
    '<img src="data:image/gif;base64,AA==">',
    '<a href="javascript:void(0)">Invalid</a>',
    '<img src="/assets/icon.svg">',
  ])("rejects a nonlocal or non-HTTP(S) HTML asset: %s", async (element) => {
    await put("wasm/deep/index.html", script + element);
    await expect(check()).rejects.toMatchObject({ code: "INVALID_ASSET_URL" });
  });

  it.each([
    [`url('${base}assets/missing.svg')`, "MISSING_ASSET"],
    ["url(https://example.org/asset.svg)", "INVALID_ASSET_URL"],
    ["url(assets/asset.svg)", "INVALID_ASSET_URL"],
  ])("rejects an unpublishable CSS reference: %s", async (url, code) => {
    await put(stylePath, `p { background: ${url}; }`);
    await expect(check()).rejects.toMatchObject({ code });
  });

  it.each([
    `"${base}assets/missing.txt"`,
    `'${base}assets/missing.txt'`,
    `\`${base}assets/missing.txt\``,
  ])("rejects a missing JavaScript asset: %s", async (literal) => {
    await put(scriptPath, `${networkUrl}\nconst path = ${literal};`);
    await expect(check()).rejects.toMatchObject({ code: "MISSING_ASSET" });
  });

  it("rejects JavaScript without the network URL prefix", async () => {
    await put(scriptPath, 'const network = `/nets/${hash}.nnue`;');
    await expect(check()).rejects.toMatchObject({ code: "MISSING_NETWORK_URL" });
  });

  it("rejects a missing network", async () => {
    await unlink(join(root, netPath));
    await expect(check()).rejects.toMatchObject({ code: "MISSING_NETWORK" });
  });

  it.each([
    ["ab", "NETWORK_LENGTH_MISMATCH"],
    ["abd", "NETWORK_HASH_MISMATCH"],
  ])("rejects a corrupted network (%s)", async (value, code) => {
    await put(netPath, value);
    await expect(check()).rejects.toMatchObject({ code });
  });

  it("rejects even an empty replay directory", async () => {
    await mkdir(join(root, "wasm/replay"));
    await expect(check()).rejects.toMatchObject({ code: "REPLAY_PUBLISHED" });
  });

  it("rejects unexpected HTML outside the replay directory", async () => {
    await put("wasm/extra.html", script);
    await expect(check()).rejects.toMatchObject({ code: "UNEXPECTED_PAGE" });
  });

  it.each([
    ["wasm/deep/index.html", `${script}<!-- /minase-chushogi-wasm/ -->`],
    [scriptPath, `${networkUrl}/* /minase-chushogi-wasm */`],
    [stylePath, "/* github.com/stepney141/minase-chushogi-ui */"],
  ])("rejects a legacy reference in %s", async (path, contents) => {
    await put(path, contents);
    await expect(check()).rejects.toMatchObject({ code: "LEGACY_REFERENCE" });
  });

  it.each(scripts)("rejects a missing diagnostic script: %s", async (path) => {
    await unlink(join(root, path));
    await expect(check()).rejects.toMatchObject({ code: "MISSING_DIAGNOSTIC_SCRIPT" });
  });
});

it("refuses to assemble into an existing output directory without changing it", async () => {
  const output = await mkdtemp(join(tmpdir(), "minase-existing-pages-"));
  try {
    const existing = join(output, "index.html");
    await writeFile(existing, "keep this file");
    const cli = fileURLToPath(new URL("../../scripts/pages-artifact.mjs", import.meta.url));
    await expect(promisify(execFile)(process.execPath, [cli, output])).rejects.toMatchObject({
      code: 1,
      stderr: expect.stringContaining("EEXIST"),
    });
    expect(await readdir(output)).toEqual(["index.html"]);
    expect(await readFile(existing, "utf8")).toBe("keep this file");
  } finally {
    await rm(output, { recursive: true });
  }
});
