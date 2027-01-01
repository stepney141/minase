import defaults from "../../engine-config.json";
import net from "../../standard-net";
import type { Evaluation } from "../../crates/engine/web/protocol.js";
import { describeError, environment, requireJspi, showResult, showStatus } from "../diagnostic-page.js";
import { delay, expectLine, isBestmove, isUsiError, TestEngine, type TimedLine } from "../test-engine.js";

const PONDER = "go ponder btime 0 wtime 0 byoyomi 1000";
const HELD = "go ponder depth 1";
const DUPLICATE_GO = "info string error: go is already running";
const INACTIVE_GAME = "info string error: go requires an active game";
const REPEATS = 20;
const HASH_REPEATS = 10;

const STOP = [150, "stop"] as const;
const HIT = [300, "ponderhit"] as const;
const END_GAME = [[150, "gameover win"], [150, "isready"]] as const;

type ScheduledLine = readonly [atMs: number, line: string];
type Scenario = {
  name: string;
  state: "Running" | "AwaitingStop";
  go: string;
  controls: readonly ScheduledLine[];
  expected: readonly string[];
  gameover?: true;
};

const scenarios: Scenario[] = [
  { name: "stop-running-ponder", state: "Running", go: PONDER, controls: [STOP], expected: ["bestmove"] },
  { name: "stop-held-ponder", state: "AwaitingStop", go: HELD, controls: [STOP], expected: ["bestmove"] },
  { name: "hit-running-ponder", state: "Running", go: PONDER, controls: [HIT], expected: ["bestmove"] },
  { name: "hit-held-ponder", state: "AwaitingStop", go: HELD, controls: [HIT], expected: ["bestmove"] },
  {
    name: "stop-gameover-ready",
    state: "Running",
    go: PONDER,
    controls: [STOP, ...END_GAME],
    expected: ["bestmove", "readyok"],
    gameover: true,
  },
  {
    name: "gameover-running-ponder",
    state: "Running",
    go: PONDER,
    controls: END_GAME,
    expected: ["readyok"],
    gameover: true,
  },
  {
    name: "gameover-held-ponder",
    state: "AwaitingStop",
    go: HELD,
    controls: END_GAME,
    expected: ["readyok"],
    gameover: true,
  },
  {
    name: "gameover-clocked-go",
    state: "Running",
    go: "go btime 0 wtime 0 byoyomi 5000",
    controls: END_GAME,
    expected: ["readyok"],
    gameover: true,
  },
  {
    name: "infinite-ready-then-stop",
    state: "Running",
    go: "go infinite",
    controls: [[150, "isready"], [300, "stop"]],
    expected: ["bestmove", "readyok"],
  },
  {
    name: "second-go-rejected",
    state: "Running",
    go: PONDER,
    controls: [[150, "go depth 1"], [300, "stop"]],
    expected: [DUPLICATE_GO, "bestmove"],
  },
];

function evaluationFromUrl(params: URLSearchParams): Evaluation {
  const value = params.get("evaluation");
  if (value === null) return "nnue";
  if (value === "nnue" || value === "pst") return value;
  throw new Error(`評価関数 ${value} は無効です。nnue または pst を指定してください。`);
}

function configFromUrl(params: URLSearchParams): typeof defaults {
  function milliseconds(name: "pollIntervalMs" | "byoyomiMarginMs", max: number) {
    const value = params.get(name);
    if (value === null) return defaults[name];
    if (!/^\d+$/.test(value) || Number(value) > max) throw new Error(`${name} は 0〜${max} の整数で指定してください。`);
    return Number(value);
  }
  return {
    ...defaults,
    pollIntervalMs: milliseconds("pollIntervalMs", 0xFFFF_FFFF),
    byoyomiMarginMs: milliseconds("byoyomiMarginMs", 999),
  };
}

async function beginUsi(engine: TestEngine) {
  engine.send("usi");
  await expectLine(engine, 0, (line) => line === "usiok");
  engine.send("setoption name RuleSet value lishogi");
}

async function ready(engine: TestEngine, evaluation: Evaluation) {
  const from = engine.received.length;
  engine.send("isready");
  await expectLine(engine, from, (line) => line === "readyok");
  const prefix = "info string network_sha256 ";
  const reported = engine.received.slice(from).map(({ line }) => line).filter((line) => line.startsWith(prefix));
  const expected = evaluation === "nnue" ? [`${prefix}${net.sha256}`] : [];
  if (!checkOrder(reported, expected)) {
    throw new Error(`Unexpected network digest from ${evaluation}: ${JSON.stringify(reported)}`);
  }
}

async function prepare(engine: TestEngine, evaluation: Evaluation, config: typeof defaults) {
  await engine.initialize(evaluation, config);
  await beginUsi(engine);
  await ready(engine, evaluation);
}

function startGame(engine: TestEngine) {
  engine.send("usinewgame");
  engine.send("position startpos");
}

async function sendSchedule(engine: TestEngine, startMs: number, schedule: readonly ScheduledLine[]) {
  const sent: TimedLine[] = [];
  for (const [atMs, line] of schedule) {
    const waitMs = startMs + atMs - performance.now();
    if (waitMs > 0) await delay(waitMs);
    sent.push(engine.send(line));
  }
  return sent;
}

function replies(lines: TimedLine[]) {
  return lines.flatMap(({ line, timeMs }) => {
    if (isBestmove(line)) return [{ reply: "bestmove", timeMs }];
    if (line === "readyok" || isUsiError(line)) return [{ reply: line, timeMs }];
    return [];
  });
}

function checkOrder(actual: string[], expected: readonly string[]) {
  return actual.length === expected.length && actual.every((reply, index) => reply === expected[index]);
}

type CaseResult = Pick<Scenario, "name" | "state" | "go" | "expected"> & {
  schedule: { atMs: number; line: string }[];
  observed: { reply: string; timeMs: number }[];
  idleBeforeControlMs: number | null;
  sent: TimedLine[];
  received: TimedLine[];
  pass: boolean;
  failures: string[];
};

type Distribution = { min: number; p50: number; p90: number; p95: number; max: number };

async function runCase(scenario: Scenario, evaluation: Evaluation, config: typeof defaults): Promise<CaseResult> {
  const engine = new TestEngine();
  const failures: string[] = [];
  const expected = scenario.gameover ? [...scenario.expected, INACTIVE_GAME, "bestmove"] : scenario.expected;
  let replyStart = 0;
  let idleBeforeControlMs: number | null = null;
  try {
    await prepare(engine, evaluation, config);
    replyStart = engine.received.length;
    startGame(engine);
    const go = engine.send(scenario.go);
    // This diagnostic can only reply after drive() has returned; it witnesses AwaitingStop.
    const idle = scenario.state === "AwaitingStop" ? engine.memory() : undefined;
    const [sent, idleReply] = await Promise.all([sendSchedule(engine, go.timeMs, scenario.controls), idle]);
    idleBeforeControlMs = idleReply?.timeMs ?? null;
    if (idleReply && (idleReply.timeMs >= sent[0].timeMs || !engine.received.slice(replyStart).some(
      ({ line, timeMs }) => line.startsWith("info depth 1 ") && timeMs < sent[0].timeMs,
    ))) {
      failures.push("Depth 1 did not finish and park before the control command");
    }

    const terminal = scenario.expected.at(-1)!;
    const result = await engine.lineAfter(replyStart, (line) =>
      (terminal === "readyok" ? line === "readyok" : isBestmove(line)) ||
      (isUsiError(line) && line !== DUPLICATE_GO),
    );
    if (isUsiError(result.line)) throw new Error(result.line);

    if (scenario.gameover) {
      const from = engine.received.length;
      engine.send("go depth 1");
      const rejected = await engine.lineAfter(from, (line) => isUsiError(line) || isBestmove(line));
      if (rejected.line !== INACTIVE_GAME) failures.push(`Post-game go: expected rejection, got ${rejected.line}`);
      await engine.memory();
      const beforeRestart = replies(engine.received.slice(replyStart)).map(({ reply }) => reply);
      if (!checkOrder(beforeRestart, [...scenario.expected, INACTIVE_GAME])) {
        failures.push(`Unexpected replies before the new position: ${beforeRestart.join(", ")}`);
      }
      const restart = engine.received.length;
      engine.send("position startpos");
      engine.send("go depth 1");
      await expectLine(engine, restart, isBestmove);
    }
    await engine.quit();

    const observed = replies(engine.received.slice(replyStart));
    const stopOrHit = sent.find(({ line }) => line === "stop" || line === "ponderhit");
    const firstBestmove = observed.find(({ reply }) => reply === "bestmove");
    if (stopOrHit && firstBestmove && firstBestmove.timeMs < stopOrHit.timeMs) {
      failures.push("Received bestmove before sending stop or ponderhit");
    }
  } catch (error) {
    failures.push(describeError(error));
  } finally {
    engine.close();
  }
  const observed = replies(engine.received.slice(replyStart));
  if (!checkOrder(observed.map(({ reply }) => reply), expected)) {
    failures.push("The number or order of bestmove, readyok, or USI errors did not match");
  }
  return {
    name: scenario.name,
    state: scenario.state,
    go: scenario.go,
    schedule: scenario.controls.map(([atMs, line]) => ({ atMs, line })),
    expected,
    observed,
    idleBeforeControlMs,
    sent: engine.sent,
    received: engine.received,
    pass: failures.length === 0,
    failures,
  };
}

type TimingSample = { go: TimedLine; control: TimedLine; bestmove: TimedLine; latencyMs: number };
type PonderSample = TimingSample & { deadlineOverrunMs: number };

async function measureTiming(
  evaluation: Evaluation,
  config: typeof defaults,
  control: ScheduledLine,
  record: (sample: TimingSample) => void,
) {
  const engine = new TestEngine();
  try {
    await prepare(engine, evaluation, config);
    for (let count = 1; count <= REPEATS; count++) {
      showStatus(`${control[1]} の測定 ${count}/${REPEATS}`);
      const from = engine.received.length;
      startGame(engine);
      const go = engine.send(PONDER);
      const [sent] = await sendSchedule(engine, go.timeMs, [control]);
      const bestmove = await expectLine(engine, from, isBestmove);
      const latencyMs = bestmove.timeMs - sent.timeMs;
      if (latencyMs < 0) throw new Error(`Received bestmove before sending ${sent.line}`);
      await engine.memory();
      if (!checkOrder(replies(engine.received.slice(from)).map(({ reply }) => reply), ["bestmove"])) {
        throw new Error(`Unexpected replies in ${sent.line} measurement ${count}`);
      }
      record({ go, control: sent, bestmove, latencyMs });
    }
    await engine.quit();
  } finally {
    engine.close();
  }
}

function distribution(values: number[]) {
  if (values.length === 0) return null;
  const sorted = values.toSorted((a, b) => a - b);
  const percentile = (fraction: number) => sorted[Math.ceil(fraction * sorted.length) - 1];
  return { min: sorted[0], p50: percentile(0.5), p90: percentile(0.9), p95: percentile(0.95), max: sorted.at(-1)! };
}

type MemoryPoint = {
  evaluation: Evaluation;
  stage: "initialized" | "recreated-worker" | "default-hash-ready" | "max-hash-ready";
  bytes: number;
  timeMs: number;
  iteration?: number;
};

async function measureMemory(config: typeof defaults, points: MemoryPoint[]) {
  const sequence = ["nnue", "pst", "nnue"] as const;
  for (const [index, evaluation] of sequence.entries()) {
    showStatus(`wasm の線形メモリを測定中：${evaluation} (${index + 1}/${sequence.length})`);
    const engine = new TestEngine();
    try {
      const initialized = await engine.initialize(evaluation, config);
      points.push({
        evaluation,
        stage: index === 0 ? "initialized" : "recreated-worker",
        bytes: initialized.message.linearMemoryBytes,
        timeMs: initialized.timeMs,
      });
      if (index < sequence.length - 1) {
        await beginUsi(engine);
        await ready(engine, evaluation);
        const firstReady = await engine.memory();
        points.push({ evaluation, stage: "default-hash-ready", bytes: firstReady.message.bytes, timeMs: firstReady.timeMs });
        for (let iteration = 1; iteration <= HASH_REPEATS; iteration++) {
          engine.send(`setoption name USI_Hash value ${config.hashMaxMib}`);
          await ready(engine, evaluation);
          const afterReady = await engine.memory();
          points.push({ evaluation, stage: "max-hash-ready", bytes: afterReady.message.bytes, timeMs: afterReady.timeMs, iteration });
        }
      }
      await engine.quit();
    } finally {
      engine.close();
    }
  }
}

async function run() {
  const report = {
    ...environment,
    evaluation: null as Evaluation | null,
    config: null as typeof defaults | null,
    cases: [] as CaseResult[],
    stop: { samples: [] as TimingSample[], latencyMs: null as Distribution | null },
    ponderhit: { samples: [] as PonderSample[], deadlineOverrunMs: null as Distribution | null },
    linearMemory: [] as MemoryPoint[],
    error: null as string | null,
    pass: false,
  };
  try {
    const params = new URLSearchParams(location.search);
    const evaluation = report.evaluation = evaluationFromUrl(params);
    const config = report.config = configFromUrl(params);
    requireJspi();
    await measureMemory(config, report.linearMemory);
    for (const scenario of scenarios) {
      showStatus(`USI 台本 ${report.cases.length + 1}/${scenarios.length}：${scenario.name}`);
      report.cases.push(await runCase(scenario, evaluation, config));
    }
    await measureTiming(evaluation, config, STOP, (sample) => report.stop.samples.push(sample));
    await measureTiming(evaluation, config, HIT, (sample) => {
      const deadlineOverrunMs = Math.max(0, sample.latencyMs - (1000 - config.byoyomiMarginMs));
      report.ponderhit.samples.push({ ...sample, deadlineOverrunMs });
    });
    report.pass = report.cases.every(({ pass }) => pass);
  } catch (error) {
    report.error = describeError(error);
  }
  report.stop.latencyMs = distribution(report.stop.samples.map(({ latencyMs }) => latencyMs));
  report.ponderhit.deadlineOverrunMs = distribution(report.ponderhit.samples.map(({ deadlineOverrunMs }) => deadlineOverrunMs));
  const passed = report.cases.filter(({ pass }) => pass).length;
  showResult(report, report.error
    ? `確認を中断しました：${report.error.split("\n", 1)[0]}`
    : `台本 ${passed}/${scenarios.length} 件が合格しました。`);
}

void run();
