import { createHash } from "node:crypto";
import { mkdir, writeFile } from "node:fs/promises";
import net, { netSourceUrl } from "../standard-net.ts";

const response = await fetch(netSourceUrl);
if (!response.ok) {
  throw new Error(`Network download failed: HTTP ${response.status} ${response.statusText} (${netSourceUrl})`);
}
const bytes = Buffer.from(await response.arrayBuffer());
if (bytes.length !== net.bytes) {
  throw new Error(`Network length mismatch: expected ${net.bytes} bytes, got ${bytes.length}`);
}
const sha256 = createHash("sha256").update(bytes).digest("hex");
if (sha256 !== net.sha256) {
  throw new Error(`Network SHA-256 mismatch: expected ${net.sha256}, got ${sha256}`);
}

const directory = new URL("../site/public/nets/", import.meta.url);
await mkdir(directory, { recursive: true });
await writeFile(new URL(`${sha256}.nnue`, directory), bytes);
console.log(`Verified ${bytes.length} bytes (SHA-256 ${sha256})`);
