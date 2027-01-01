import { readFileSync } from "node:fs";

const manifest = new URL("../../../crates/minase/Cargo.toml", import.meta.url);
const cargo = readFileSync(manifest, "utf8");
const section = cargo.split(/^\[/m).find((section) => section.startsWith("package]"));
export const minaseVersion = /^version\s*=\s*"(\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?)"/m.exec(section ?? "")?.[1];
if (minaseVersion === undefined) throw new Error(`Cannot read [package].version from ${manifest.pathname}`);
