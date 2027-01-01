import "./language";
import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import { INITIAL_START_POSITION } from "@stepney141/minase-chushogi-ui/start-position";
import { initializeRules } from "../shared/rules-wasm";
import { position_preview } from "../wasm/rules.js";
import gameUrl from "./long-game-9998.txt?url";

const RULE_SET = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const PLIES = 9_998;
const RUNS = 10;
const LIMIT_MS = 200;
const status = queryElement("#status");
const report = queryElement<HTMLTextAreaElement>("#report");
const copy = queryElement<HTMLButtonElement>("#copy");
const copyStatus = queryElement("#copy-status");

copy.addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(report.value);
    copyStatus.textContent = "JSON をコピーしました。";
  } catch (error: unknown) {
    copyStatus.textContent = `コピーに失敗しました: ${String(error)}`;
  }
});

function showResult(result: Record<string, unknown>, text: string): void {
  report.value = JSON.stringify({ userAgent: navigator.userAgent, ...result }, null, 2);
  status.textContent = text;
  copy.disabled = false;
  report.dataset.done = "true";
}

async function measure(): Promise<void> {
  const [response] = await Promise.all([fetch(gameUrl), initializeRules()]);
  if (!response.ok) throw new Error(`測定用棋譜を読み込めません (HTTP ${response.status})`);
  // The app passes the move list to the binding as one space-separated string.
  const moves = [(await response.text()).trim()];
  const samplesMs: number[] = [];
  for (let run = 0; run < RUNS; run++) {
    const start = performance.now();
    const preview = position_preview(INITIAL_START_POSITION.baseSfen, moves, RULE_SET);
    samplesMs.push(performance.now() - start);
    if (preview.boards.length !== PLIES) {
      throw new Error(`${PLIES} 局面を期待しましたが、${preview.boards.length} 局面が返りました。`);
    }
  }
  const maxMs = Math.max(...samplesMs);
  const withinLimit = maxMs <= LIMIT_MS;
  showResult({ pass: true, plies: PLIES, rules: RULE_SET, samplesMs, maxMs, limitMs: LIMIT_MS, withinLimit },
    `${RUNS} 回測定しました。最大 ${maxMs.toFixed(1)} ms（目安 ${LIMIT_MS} ms ${withinLimit ? "以内" : "を超過"}）。`);
}

void measure().catch((error: unknown) => {
  const message = error instanceof Error ? error.message : String(error);
  const failed = { pass: false, error: message };
  showResult(failed, `測定できません: ${message}`);
});
