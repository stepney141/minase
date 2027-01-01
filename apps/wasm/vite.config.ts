/// <reference types="vitest/config" />
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import { minaseVersion } from "./scripts/minase-version.mjs";

const site = new URL("./site/", import.meta.url);
const appRevision = process.env.GITHUB_SHA ?? execFileSync("git", ["rev-parse", "HEAD"], {
  cwd: new URL(".", import.meta.url),
  encoding: "utf8",
}).trim();
const chartEntry = createRequire(import.meta.url).resolve("chart.js");
const colorEntry = createRequire(chartEntry).resolve("@kurkle/color");

function readLicense(entry: string, name: string): string {
  let directory = dirname(entry);
  for (;;) {
    const manifest = join(directory, "package.json");
    if (existsSync(manifest) && JSON.parse(readFileSync(manifest, "utf8")).name === name) {
      return readFileSync(join(directory, "LICENSE.md"), "utf8");
    }
    const parent = dirname(directory);
    if (parent === directory) throw new Error(`Cannot locate the package root for ${name} from ${entry}`);
    directory = parent;
  }
}

export default defineConfig({
  root: fileURLToPath(site),
  base: "/minase/wasm/",
  resolve: {
    dedupe: ["shogiground", "chart.js"],
  },
  define: {
    __APP_REVISION__: JSON.stringify(appRevision),
    __MINASE_VERSION__: JSON.stringify(minaseVersion),
    __CHART_LICENSE__: JSON.stringify(readLicense(chartEntry, "chart.js")),
    __COLOR_LICENSE__: JSON.stringify(readLicense(colorEntry, "@kurkle/color")),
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
