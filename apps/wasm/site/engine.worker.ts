import { installEngineHost } from "../crates/engine/web/host.js";
import config from "../engine-config.json";
import net from "../standard-net";

installEngineHost(async ({ evaluation: kind, test }) => {
  const settings = {
    ...config,
    pollIntervalMs: test?.pollIntervalMs ?? config.pollIntervalMs,
    byoyomiMarginMs: test?.byoyomiMarginMs ?? config.byoyomiMarginMs,
  };
  if (kind === "pst") return { evaluation: { kind }, settings };
  if (kind !== "nnue") throw new Error(`Unknown evaluation: ${kind}`);

  const path = `${import.meta.env.BASE_URL}nets/${net.sha256}.nnue`;
  const response = await fetch(path, { mode: "same-origin" });
  if (!response.ok) throw new Error(`Network download failed: HTTP ${response.status} (${path})`);
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (bytes.byteLength !== net.bytes) {
    throw new Error(`Network length mismatch: expected ${net.bytes} bytes, got ${bytes.byteLength}`);
  }
  return { evaluation: { kind, bytes, expectedSha256: net.sha256 }, settings };
});
