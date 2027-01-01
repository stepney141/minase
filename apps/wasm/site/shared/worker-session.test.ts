import { expect, it, vi } from "vitest";
import type { Evaluation } from "../../crates/engine/web/protocol";
import { FixedUsiWorker } from "../test/fixed-usi-engine";
import { INITIAL_START_POSITION } from "@stepney141/minase-chushogi-ui/start-position";
import type { GameSettings } from "./types";
import { createWorkerSession } from "./worker-session";
import type { WorkerSessionHandlers } from "./worker-session";

const RULES = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const INITIAL_BOARD = INITIAL_START_POSITION.baseSfen.split(" ", 2).join(" ");

function connect(evaluation: Evaluation, ponder = false) {
  const worker = new FixedUsiWorker(ponder);
  const handlers = {
    changed: vi.fn<WorkerSessionHandlers["changed"]>(),
    searchInfo: vi.fn<WorkerSessionHandlers["searchInfo"]>(),
    analysisChanged: vi.fn<NonNullable<WorkerSessionHandlers["analysisChanged"]>>(),
    connectionLogsChanged: vi.fn<WorkerSessionHandlers["connectionLogsChanged"]>(),
    connectionStateChanged: vi.fn<WorkerSessionHandlers["connectionStateChanged"]>(),
  };
  const { controller, close } = createWorkerSession("white", evaluation, RULES, handlers, Date.now, () => worker);
  const settings: GameSettings = {
    ruleSet: RULES, startPosition: INITIAL_START_POSITION,
    seats: { black: { kind: "human" }, white: { kind: "engine", usiHash: 16, ponder, multiPv: 2 } },
    timeControl: { kind: "movetime", movetimeMs: { black: 100, white: 200 } },
  };
  return { controller, worker, handlers, settings, close };
}

it.each(["nnue", "pst"] as const)("uses the selected evaluation %s and relays USI lines without rewriting them", (evaluation) => {
  const { controller, worker, handlers, settings, close } = connect(evaluation);
  expect(worker.requests).toEqual([{ type: "initialize", evaluation }]);
  expect(controller.snapshot.phase).toBe("idle");
  worker.flush();
  expect(worker.requests[1]).toEqual({ type: "line", line: "usi" });
  expect(controller.snapshot.engines.white).toMatchObject({ maxHashMiB: 32, maxThreads: 1, initialRules: RULES });
  expect(handlers.connectionStateChanged).toHaveBeenLastCalledWith("エンジン接続済み", false);

  controller.startGame(settings, INITIAL_BOARD);
  worker.flush();
  controller.submitHumanMove("6i6h");
  worker.flush();
  expect(controller.snapshot).toMatchObject({ moves: ["6i6h", "6d6e"], turnActivity: "awaiting-human-move" });
  const logs = handlers.connectionLogsChanged.mock.lastCall?.[0];
  expect(logs?.black).toEqual([]);
  expect(logs?.white).toEqual(expect.arrayContaining([
    { direction: "sent", line: "go movetime 200" },
    { direction: "received", line: "info depth 1 multipv 1 score cp 42 nodes 1 pv 6d6e" },
    { direction: "received", line: "bestmove 6d6e" },
  ]));
  close();
  expect(worker.terminated).toBe(true);
});

it.each([
  { outcome: "hit", humanMove: "7i7h", expected: "7d7e", resume: "ponderhit" },
  { outcome: "miss", humanMove: "8i8h", expected: "8d8e", resume: "stop" },
])("handles a ponder $outcome with the scripted Worker", ({ humanMove, expected, resume }) => {
  const { controller, worker, settings, close } = connect("pst", true);
  worker.flush();
  controller.startGame(settings, INITIAL_BOARD);
  worker.flush();
  controller.submitHumanMove("6i6h");
  worker.flush();
  expect(controller.snapshot.ponderingSeats).toEqual(["white"]);
  const requests = worker.requests.length;
  controller.submitHumanMove(humanMove);
  expect(worker.requests.slice(requests)).toEqual([{ type: "line", line: resume }]);
  worker.flush();
  expect(controller.snapshot).toMatchObject({
    phase: "playing", turnActivity: "awaiting-human-move", moves: ["6i6h", "6d6e", humanMove, expected], ponderingSeats: [],
  });
  close();
});

it.each([false, true])("drains a resigned game before the next game with ponder=%s", (ponder) => {
  const { controller, worker, settings, close } = connect("nnue", ponder);
  worker.flush();
  controller.startGame(settings, INITIAL_BOARD);
  worker.flush();
  controller.resign();
  expect(worker.requests.slice(-2)).toEqual([{ type: "line", line: "gameover win" }, { type: "line", line: "isready" }]);
  controller.startGame(settings, INITIAL_BOARD);
  worker.deliver({ type: "line", line: "bestmove 6i6h" });
  worker.flush();
  expect(worker.requests.filter((request) => request.type === "line" && request.line === "usinewgame")).toHaveLength(2);
  expect(controller.snapshot).toMatchObject({ phase: "playing", turnActivity: "awaiting-human-move", moves: [] });
  expect(worker.terminated).toBe(false);
  close();
});

it("surfaces initialization errors without sending any USI and terminates the Worker", () => {
  const { controller, worker, handlers } = connect("nnue");
  worker.deliver({ type: "error", message: "Error: network SHA-256 mismatch\n    at initialize" });
  expect(worker.requests).toEqual([{ type: "initialize", evaluation: "nnue" }]);
  expect(worker.terminated).toBe(true);
  expect(controller.snapshot.phase).toBe("stopped");
  expect(handlers.connectionStateChanged).toHaveBeenLastCalledWith("Error: network SHA-256 mismatch", true);
  expect(handlers.connectionLogsChanged.mock.lastCall?.[0].white).toEqual([
    { direction: "system", line: "Error: network SHA-256 mismatch\n    at initialize" },
  ]);
});

it("closes and abandons even an already queued response when the session is replaced", () => {
  const { controller, worker, handlers, close } = connect("nnue");
  const terminate = vi.spyOn(worker, "terminate");
  const handleQueuedResponse = worker.onmessage!;
  close();
  close();
  handleQueuedResponse(new MessageEvent("message", { data: { type: "initialized", hashMaxMib: 32, linearMemoryBytes: 0 } }));
  expect(terminate).toHaveBeenCalledOnce();
  expect(controller.snapshot).toMatchObject({ phase: "stopped", engineUsable: false });
  expect(handlers.changed).toHaveBeenCalledOnce();
  expect(worker.requests).toEqual([{ type: "initialize", evaluation: "nnue" }]);
});

it("forwards live analysis updates and reports a Worker failure separately from the finished game", () => {
  const { controller, worker, settings, handlers } = connect("pst");
  worker.flush();
  controller.startGame(settings, INITIAL_BOARD);
  worker.flush();
  controller.resign();
  worker.flush();
  const { outcome, terminationReason } = controller.snapshot;
  controller.startAnalysis({
    ruleSet: RULES,
    multiPv: 3,
    target: {
      ply: 0, baseSfen: INITIAL_START_POSITION.baseSfen, moves: [], expectedBoard: INITIAL_BOARD, sideToMove: "black",
    },
  });
  worker.deliver({ type: "line", line: "readyok" });
  worker.deliver({ type: "line", line: `state rules ${RULES} board ${INITIAL_BOARD} status ongoing` });
  expect(worker.requests.at(-1)).toEqual({ type: "line", line: "go infinite" });
  worker.deliver({ type: "line", line: "info depth 3 score cp 17 pv 6i6h" });
  expect(handlers.analysisChanged).toHaveBeenLastCalledWith(expect.objectContaining({
    run: { kind: "running", search: { inProgress: expect.objectContaining({ depth: 3, score: "cp 17" }) } },
  }));

  worker.deliver({ type: "error", message: "Worker failed\n    at poll" });
  expect(worker.terminated).toBe(true);
  expect(controller.snapshot).toMatchObject({ phase: "finished", engineUsable: false, outcome, terminationReason });
  expect(handlers.connectionStateChanged).toHaveBeenLastCalledWith("Worker failed", true);
  expect(handlers.analysisChanged).toHaveBeenLastCalledWith(expect.objectContaining({
    run: { kind: "error", message: "Worker failed\n    at poll" },
  }));
});
