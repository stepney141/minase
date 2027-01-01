import config from "../../engine-config.json";
import { describeError, environment, requireJspi, showResult, showStatus } from "../diagnostic-page.js";
import { delay, expectLine, isBestmove, isUsiError, TestEngine, type TimedLine } from "../test-engine.js";

const TARGET_DEPTH = 19;
const DEEP_PLY = 200;

type DepthInfo = { depth: number; nodes: string; line: string };

function depthInfo(lines: TimedLine[]): DepthInfo[] {
  return lines.flatMap(({ line }) => {
    const depth = /^info depth (\d+)\b/.exec(line);
    const nodes = /\bnodes (\d+)\b/.exec(line);
    return depth && nodes ? [{ depth: Number(depth[1]), nodes: nodes[1], line }] : [];
  });
}

async function run() {
  const report = {
    ...environment,
    evaluation: "nnue",
    script: new URLSearchParams(location.search).get("script") ?? "deep/deep-recursion-k473.usi",
    hashMaxMib: config.hashMaxMib,
    pollIntervalMs: 0,
    pollCount: 0,
    pollCountAtLeast200Ply: 0,
    maxPly: null as number | null,
    pollsComplete: false,
    depths: [] as DepthInfo[],
    bestmove: null as string | null,
    elapsedMs: null as number | null,
    abnormalTermination: false,
    error: null as string | null,
    pass: false,
  };
  let engine: TestEngine | undefined;
  let started: TimedLine | undefined;
  try {
    requireJspi();
    const siteRoot = new URL(import.meta.env.BASE_URL, location.href);
    const url = new URL(report.script, siteRoot);
    const response = await fetch(url, { mode: "same-origin" });
    if (!response.ok) throw new Error(`台本を取得できませんでした：HTTP ${response.status} (${url.pathname})`);
    const lines = (await response.text()).trimEnd().split(/\r?\n/);
    const readyIndex = lines.indexOf("isready");
    if (readyIndex === -1) throw new Error("深い再帰の台本に isready がありません。");
    const go = lines.at(-1);
    if (go !== `go depth ${TARGET_DEPTH}`) throw new Error(`台本の最終行は go depth ${TARGET_DEPTH} にしてください。`);

    engine = new TestEngine();
    await engine.initialize("nnue", { tuning: true, pollIntervalMs: report.pollIntervalMs });
    for (const line of lines.slice(0, readyIndex)) engine.send(line);
    engine.send(`setoption name USI_Hash value ${config.hashMaxMib}`);
    engine.send("isready");
    await expectLine(engine, 0, (line) => line === "readyok");
    for (const line of lines.slice(readyIndex + 1, -1)) engine.send(line);
    started = engine.send(go);
    const search = engine.lineAfter(0, (line) => isBestmove(line) || isUsiError(line), 840_000);
    let result: TimedLine | undefined;
    do {
      result = await Promise.race([search, delay(1000).then(() => undefined)]);
      const polls = await engine.polls(report.pollCount);
      report.pollCount += polls.length;
      for (const { ply } of polls) {
        if (ply >= DEEP_PLY) report.pollCountAtLeast200Ply++;
        report.maxPly = report.maxPly === null ? ply : Math.max(report.maxPly, ply);
      }
      report.depths = depthInfo(engine.received);
      const depth = report.depths.at(-1)?.depth ?? 0;
      const seconds = Math.floor((performance.now() - started.timeMs) / 1000);
      showStatus(`深さ ${depth}/${TARGET_DEPTH}、照会 ${report.pollCount} 回、経過 ${seconds} 秒`);
    } while (!result);
    report.pollsComplete = true;
    if (isUsiError(result.line)) throw new Error(result.line);
    report.bestmove = result.line;
    report.elapsedMs = result.timeMs - started.timeMs;
    await engine.quit();
    report.pass = report.depths.some(({ depth }) => depth === TARGET_DEPTH) && report.pollCountAtLeast200Ply > 0;
  } catch (error) {
    if (engine) report.depths = depthInfo(engine.received);
    if (started && report.elapsedMs === null) report.elapsedMs = performance.now() - started.timeMs;
    report.abnormalTermination = true;
    report.error = describeError(error);
  } finally {
    engine?.close();
  }
  showResult(report, report.error
    ? `異常終了：${report.error.split("\n", 1)[0]}`
    : report.pass ? "深さ 19 の探索が完了し、200 ply 以上で照会しました。" : "深さまたは照会した手数が合格条件を満たしませんでした。");
}

void run();
