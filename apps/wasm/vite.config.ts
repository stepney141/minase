/// <reference types="vitest/config" />
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const site = new URL("./site/", import.meta.url);
const appRevision = process.env.GITHUB_SHA ?? execFileSync("git", ["rev-parse", "HEAD"], {
  cwd: new URL(".", import.meta.url),
  encoding: "utf8",
}).trim();
const cargo = readFileSync(new URL("./Cargo.toml", import.meta.url), "utf8");
const minaseVersion = /^minase = \{[^}\n]*\bversion = "=(\d+\.\d+\.\d+)"/m.exec(cargo)?.[1];
if (minaseVersion === undefined) throw new Error("Cargo.toml does not pin an exact minase release version");
const lock = JSON.parse(readFileSync(new URL("./package-lock.json", import.meta.url), "utf8"));
const sharedUiResolved = lock.packages?.["node_modules/@stepney141/minase-chushogi-ui"]?.resolved;
const sharedUiRevision = typeof sharedUiResolved === "string" ? /#([a-f0-9]{40})$/i.exec(sharedUiResolved)?.[1] : undefined;
if (sharedUiRevision === undefined) throw new Error("package-lock.json does not pin an exact minase-chushogi-ui commit");

export default defineConfig({
  root: fileURLToPath(site),
  base: "/minase-chushogi-wasm/",
  resolve: {
    dedupe: ["shogiground", "chart.js"],
  },
  define: {
    __APP_REVISION__: JSON.stringify(appRevision),
    __MINASE_VERSION__: JSON.stringify(minaseVersion),
    __SHARED_UI_REVISION__: JSON.stringify(sharedUiRevision),
  },
  build: {
    rolldownOptions: {
      input: {
        index: fileURLToPath(new URL("index.html", site)),
        script: fileURLToPath(new URL("script/index.html", site)),
        deep: fileURLToPath(new URL("deep/index.html", site)),
        preview: fileURLToPath(new URL("preview/index.html", site)),
      },
    },
  },
  test: {
    setupFiles: [
      fileURLToPath(new URL("test/language-setup.ts", site)),
      fileURLToPath(new URL("test/dialog-setup.ts", site)),
    ],
  },
});
