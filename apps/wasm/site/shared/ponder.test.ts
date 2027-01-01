import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { GameController } from "./game";
import type { GameControllerObserver, GameSnapshot } from "./game";
import type { SearchInfo } from "@stepney141/minase-chushogi-ui/search-display";
import type { Seat } from "@stepney141/minase-chushogi-ui/seat";
import { INITIAL_START_POSITION } from "@stepney141/minase-chushogi-ui/start-position";
import type { GameSettings } from "./types";

// The fixture supplies legal moves for both the real and forecast positions.
const BOARD =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL";
const PREDICTED_BOARD = BOARD.replace("PPPPPPPPPPPP", "PPPPP1PPPPPP");
const RULES = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const SINGLE_SETTINGS: GameSettings = {
  ruleSet: RULES,
  startPosition: INITIAL_START_POSITION,
  seats: {
    black: { kind: "human" },
    white: { kind: "engine", usiHash: 32, ponder: true },
  },
  timeControl: { kind: "movetime", movetimeMs: { black: 100, white: 200 } },
};
const CLOCK_SETTINGS: GameSettings = {
  ...SINGLE_SETTINGS,
  timeControl: { kind: "clock", mainTimeMs: 1_000, byoyomiMs: 500 },
};

class Harness implements GameControllerObserver {
  readonly sent: { seat: Seat; line: string }[] = [];
  readonly snapshots: GameSnapshot[] = [];
  readonly updates: { seat: Seat; update: SearchInfo }[] = [];
  readonly diagnostics: string[] = [];

  send(seat: Seat, line: string): void { this.sent.push({ seat, line }); }
  changed(snapshot: GameSnapshot): void { this.snapshots.push(snapshot); }
  searchInfo(seat: Seat, update: SearchInfo): void { this.updates.push({ seat, update }); }
  diagnostic(message: string): void { this.diagnostics.push(message); }
  lines(seat: Seat): string[] {
    return this.sent.filter((entry) => entry.seat === seat).map((entry) => entry.line);
  }
  clear(): void { this.sent.length = 0; }
}

function state(
  side: "b" | "w",
  board = BOARD,
  status = "ongoing",
  rules = RULES,
): string {
  return `state rules ${rules} board ${board} ${side} status ${status}`;
}

function connect(): { controller: GameController; harness: Harness } {
  const harness = new Harness();
  const controller = new GameController(harness, "white", Date.now);
  controller.engineStarted("white", 32, 1, RULES);
  controller.receive("white", "id name Minase");
  controller.receive("white", "option name RuleSet type string default <empty>");
  controller.receive("white", "option name USI_Hash type spin default 16 min 1 max 32");
  controller.receive("white", "option name MultiPV type spin default 1 min 1 max 35856");
  controller.receive("white", "usiok");
  expect(controller.snapshot.phase).toBe("ready");
  return { controller, harness };
}

function startSingle(controller: GameController, settings = SINGLE_SETTINGS): void {
  controller.startGame(settings, `${BOARD} b`);
  controller.receive("white", "readyok");
  controller.receive("white", state("b"));
  controller.receive("white", state("b"));
  controller.receive("white", "moves 6i6h");
}

function humanFirstMove(controller: GameController): void {
  controller.submitHumanMove("6i6h");
  controller.receive("white", state("w"));
  controller.receive("white", "moves 6d6e");
}

function whitePrediction(controller: GameController, prediction = "7i7h"): void {
  controller.receive("white", `bestmove 6d6e ponder ${prediction}`);
  controller.receive("white", state("b"));
  controller.receive("white", "moves 7i7h 8i8h");
}

function completeWhitePreparation(controller: GameController): void {
  controller.receive("white", state("w", PREDICTED_BOARD));
  controller.receive("white", "moves 5d5e");
}

function ponderingSingle(settings = SINGLE_SETTINGS) {
  const result = connect();
  startSingle(result.controller, settings);
  humanFirstMove(result.controller);
  whitePrediction(result.controller);
  completeWhitePreparation(result.controller);
  expect(result.controller.snapshot.ponderingSeats).toEqual(["white"]);
  return result;
}

describe("USI ponder contracts", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.clearAllTimers(); vi.useRealTimers(); });

  it("accepts an optional prediction while pondering is disabled", () => {
    const { controller, harness } = connect();
    startSingle(controller, {
      ...SINGLE_SETTINGS,
      seats: { black: { kind: "human" }, white: { kind: "engine", usiHash: 32, ponder: false } },
    });
    humanFirstMove(controller);
    whitePrediction(controller);
    expect(controller.snapshot.moves).toEqual(["6i6h", "6d6e"]);
    expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
    expect(harness.lines("white").some((line) => line.startsWith("go ponder"))).toBe(false);
  });

  it("continues normally when an enabled engine does not supply a prediction", () => {
    const { controller, harness } = connect();
    startSingle(controller);
    humanFirstMove(controller);
    controller.receive("white", "bestmove 6d6e");
    controller.receive("white", state("b"));
    controller.receive("white", "moves 7i7h");
    expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
    expect(harness.lines("white").some((line) => line.startsWith("go ponder"))).toBe(false);
  });

  it("prepares the predicted position without exposing it as the real game", () => {
    const { controller, harness } = connect();
    startSingle(controller);
    humanFirstMove(controller);
    harness.clear();
    whitePrediction(controller);
    expect(harness.lines("white").slice(-2)).toEqual([
      "position startpos moves 6i6h 6d6e 7i7h", "state",
    ]);
    expect(harness.lines("white")).not.toContain("go ponder movetime 200");
    controller.receive("white", state("w", PREDICTED_BOARD));
    expect(harness.lines("white").at(-1)).toBe("moves");
    expect(controller.snapshot.currentBoard).toBe(`${BOARD} b`);
    expect(controller.snapshot.moves).toEqual(["6i6h", "6d6e"]);
    expect(controller.snapshot.boardSnapshots).toEqual([`${BOARD} w`, `${BOARD} b`]);
    controller.receive("white", "moves 5d5e");
    expect(harness.lines("white").at(-1)).toBe("go ponder movetime 200");
    expect(controller.snapshot.ponderingSeats).toEqual(["white"]);
    expect(controller.snapshot.legalMoves).toEqual(["7i7h", "8i8h"]);
    expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
    expect(controller.snapshot.engines.white.options.map(({ name }) => name)).not.toContain("USI_Ponder");
  });

  it("hits using cached state and legal moves, retaining that search's evaluation", () => {
    const { controller, harness } = ponderingSingle();
    controller.receive("white", "info depth 4 score cp 31 nodes 120 pv 5d5e");
    expect(controller.snapshot.evals).toEqual([undefined, undefined]);
    harness.clear();
    controller.submitHumanMove("7i7h");
    expect(harness.lines("white")).toEqual(["ponderhit"]);
    expect(controller.snapshot.currentBoard).toBe(`${PREDICTED_BOARD} w`);
    expect(controller.snapshot.moves).toEqual(["6i6h", "6d6e", "7i7h"]);
    expect(controller.snapshot.ponderingSeats ?? []).toEqual([]);
    expect(controller.snapshot.turnActivity).toBe("searching");
    controller.receive("white", "info nodes 240");
    controller.receive("white", "bestmove 5d5e");
    expect(controller.snapshot.moves).toEqual(["6i6h", "6d6e", "7i7h", "5d5e"]);
    expect(controller.snapshot.evals).toEqual([undefined, undefined, undefined, "cp 31"]);
    expect(controller.snapshot.searches.at(-1)).toEqual({
      depth: 4, score: "cp 31", nodes: 240,
      variations: [{ rank: 1, score: "cp 31", pv: "5d5e" }],
    });
  });

  it("waits for and discards a missed search before sending the actual position", () => {
    const { controller, harness } = ponderingSingle();
    controller.receive("white", "info depth 8 score cp 500 pv 5d5e");
    harness.clear();
    controller.submitHumanMove("8i8h");
    expect(harness.lines("white")).toEqual(["stop"]);
    controller.receive("white", "info string stop external");
    controller.receive("white", "info depth 9 score cp 900 nodes 999 nps 1000 pv 6d6e");
    expect(harness.updates).toHaveLength(1);
    expect(harness.lines("white")).toEqual(["stop"]);
    controller.receive("white", "bestmove 5d5e ponder 9i9h");
    expect(harness.lines("white")).toEqual([
      "stop", "position startpos moves 6i6h 6d6e 8i8h", "state",
    ]);
    expect(controller.snapshot.moves).toEqual(["6i6h", "6d6e", "8i8h"]);
    controller.receive("white", state("w"));
    controller.receive("white", "moves 4d4e");
    expect(harness.lines("white").at(-1)).toBe("go movetime 200");
    controller.receive("white", "bestmove 4d4e");
    expect(controller.snapshot.evals.at(-1)).toBeUndefined();
    expect(controller.snapshot.searches.at(-1)).toEqual({ variations: [] });
    expect(controller.snapshot.moves.at(-1)).toBe("4d4e");
    expect(controller.snapshot.phase).toBe("playing");
  });

  it.each(["hit", "miss"] as const)("preserves the custom SFEN and history on a ponder %s", (result) => {
    const baseSfen = "11k/12/12/12/12/12/12/12/12/12/12/K10G w - 41";
    const board = (whiteRank: string, blackRank: string) =>
      `${whiteRank}/12/12/12/12/12/12/12/12/12/12/${blackRank}`;
    const afterPrefix = board("10k1", "K10G");
    const afterHuman = board("10k1", "1K9G");
    const afterEngine = board("9k2", "1K9G");
    const afterPrediction = board("9k2", "2K8G");
    const { controller, harness } = connect();
    controller.startGame({ ...SINGLE_SETTINGS, startPosition: { baseSfen, moves: ["1a2a"] } }, `${afterPrefix} b`);
    controller.receive("white", "readyok");
    controller.receive("white", state("b", afterPrefix));
    controller.receive("white", state("b", afterPrefix));
    controller.receive("white", "moves 12l11l");
    controller.submitHumanMove("12l11l");
    controller.receive("white", state("w", afterHuman));
    controller.receive("white", "moves 2a3a");
    controller.receive("white", "bestmove 2a3a ponder 11l10l");
    controller.receive("white", state("b", afterEngine));
    harness.clear();
    controller.receive("white", "moves 11l10l 11l12l");
    expect(harness.lines("white")).toEqual([
      `position sfen ${baseSfen} moves 1a2a 12l11l 2a3a 11l10l`, "state",
    ]);
    controller.receive("white", state("w", afterPrediction));
    controller.receive("white", "moves 3a4a");
    expect(harness.lines("white").at(-1)).toBe("go ponder movetime 200");

    harness.clear();
    if (result === "hit") {
      controller.submitHumanMove("11l10l");
      expect(harness.lines("white")).toEqual(["ponderhit"]);
      expect(controller.snapshot.currentBoard).toBe(`${afterPrediction} w`);
      expect(controller.snapshot.moves).toEqual(["12l11l", "2a3a", "11l10l"]);
    } else {
      controller.submitHumanMove("11l12l");
      expect(harness.lines("white")).toEqual(["stop"]);
      controller.receive("white", "bestmove 3a4a");
      expect(harness.lines("white")).toEqual([
        "stop", `position sfen ${baseSfen} moves 1a2a 12l11l 2a3a 11l12l`, "state",
      ]);
      expect(controller.snapshot.moves).toEqual(["12l11l", "2a3a", "11l12l"]);
    }
  });

  it.each(["hit", "miss"])("records the actual position's first MultiPV score on a ponder %s", (prediction) => {
    const { controller } = ponderingSingle({
      ...SINGLE_SETTINGS,
      seats: { black: { kind: "human" }, white: { kind: "engine", multiPv: 2, ponder: true } },
    });
    controller.receive("white", "info multipv 1 score cp 31 pv 5d5e");
    controller.receive("white", "info multipv 2 score cp 14 pv 4d4e");
    if (prediction === "hit") {
      controller.submitHumanMove("7i7h");
      controller.receive("white", "bestmove 5d5e");
      expect(controller.snapshot.evals).toEqual([undefined, undefined, undefined, "cp 31"]);
    } else {
      controller.submitHumanMove("8i8h");
      controller.receive("white", "bestmove 5d5e");
      controller.receive("white", state("w"));
      controller.receive("white", "moves 4d4e 5d5e");
      controller.receive("white", "info multipv 1 score cp -3 pv 4d4e");
      controller.receive("white", "info multipv 2 score cp -27 pv 5d5e");
      controller.receive("white", "bestmove 4d4e");
      expect(controller.snapshot.evals).toEqual([undefined, undefined, undefined, "cp -3"]);
    }
  });

  it("ignores an illegal prediction without rejecting the engine's legal move", () => {
    const { controller, harness } = connect();
    startSingle(controller);
    humanFirstMove(controller);
    whitePrediction(controller, "9i9h");
    expect(controller.snapshot.moves).toEqual(["6i6h", "6d6e"]);
    expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
    expect(harness.lines("white").some((line) => line.includes("9i9h"))).toBe(false);
    expect(harness.lines("white").some((line) => line.startsWith("go ponder"))).toBe(false);
  });

  it("sends gameover without isready for a terminal forecast and continues the same game", () => {
    const { controller, harness } = connect();
    startSingle(controller);
    humanFirstMove(controller);
    whitePrediction(controller);
    harness.clear();
    controller.receive("white", state("w", PREDICTED_BOARD, "win black royal-capture"));
    // minase rejects position in Finished, so gameover must release that state.
    expect(harness.lines("white")).toEqual(["gameover"]);
    expect(controller.snapshot.outcome).toBeUndefined();
    expect(controller.snapshot.currentBoard).toBe(`${BOARD} b`);
    expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
    expect(controller.snapshot.ponderingSeats ?? []).toEqual([]);
    controller.submitHumanMove("8i8h");
    expect(harness.lines("white").slice(-2)).toEqual([
      "position startpos moves 6i6h 6d6e 8i8h", "state",
    ]);
    controller.receive("white", state("w"));
    controller.receive("white", "moves 4d4e");
    expect(harness.lines("white").at(-1)).toBe("go movetime 200");
  });

  it("finishes from the actual terminal position after stopping a missed forecast", () => {
    const { controller, harness } = ponderingSingle();
    controller.submitHumanMove("8i8h");
    controller.receive("white", "bestmove 5d5e");
    harness.clear();
    controller.receive("white", state("w", BOARD, "win black royal-capture"));
    expect(controller.snapshot.outcome).toEqual({ kind: "win", winner: "black", reason: "royal-capture" });
    expect(controller.snapshot.phase).toBe("finished");
    expect(controller.snapshot.moves).toEqual(["6i6h", "6d6e", "8i8h"]);
    expect(harness.lines("white")).toContain("gameover lose");
    expect(harness.lines("white").some((line) => line.startsWith("go "))).toBe(false);
  });

  it("starts the engine's clock only on a hit and excludes its opponent's time", () => {
    const { controller, harness } = connect();
    startSingle(controller, CLOCK_SETTINGS);
    vi.advanceTimersByTime(100);
    humanFirstMove(controller);
    vi.advanceTimersByTime(150);
    whitePrediction(controller);
    vi.advanceTimersByTime(200);
    completeWhitePreparation(controller);
    expect(harness.lines("white")).toContain("go ponder btime 900 wtime 850 byoyomi 500");
    expect(controller.snapshot.clock?.running?.seat).toBe("black");
    vi.advanceTimersByTime(400);
    controller.submitHumanMove("7i7h");
    expect(controller.snapshot.clock?.mainMs).toEqual({ black: 500, white: 850 });
    expect(controller.snapshot.clock?.running).toEqual({ seat: "white", startedAt: Date.now() });
    vi.advanceTimersByTime(100);
    controller.receive("white", "bestmove 5d5e");
    expect(controller.snapshot.clock?.mainMs).toEqual({ black: 500, white: 750 });
  });

  it("excludes a miss's stop wait from the clock as specified by the GUI", () => {
    const { controller, harness } = ponderingSingle(CLOCK_SETTINGS);
    controller.submitHumanMove("8i8h");
    vi.advanceTimersByTime(2_000);
    expect(controller.snapshot.phase).toBe("playing");
    expect(controller.snapshot.clock?.mainMs.white).toBe(1_000);
    controller.receive("white", "bestmove 5d5e");
    controller.receive("white", state("w"));
    controller.receive("white", "moves 4d4e");
    expect(harness.lines("white").at(-1)).toBe("go btime 1000 wtime 1000 byoyomi 500");
    expect(controller.snapshot.clock?.running?.seat).toBe("white");
  });

  it.each(["resign", "timeout"] as const)(
    "discards ponder on %s without waiting for an unsolicited bestmove",
    (ending) => {
      const { controller, harness } = ponderingSingle(CLOCK_SETTINGS);
      harness.clear();
      if (ending === "resign") controller.resign();
      else vi.advanceTimersByTime(1_501);
      expect(harness.lines("white").some((line) => line.startsWith("gameover"))).toBe(true);
      expect(controller.snapshot.phase).toBe("finished");
      expect(controller.snapshot.ponderingSeats ?? []).toEqual([]);
      expect(controller.snapshot.clock?.running).toBeUndefined();
      controller.receive("white", "readyok");
      startSingle(controller);
      expect(controller.snapshot.moves).toEqual([]);
      expect(controller.snapshot.ponderingSeats ?? []).toEqual([]);
      expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
    },
  );

  it("keeps an already requested stop response out of an immediately started game", () => {
    const { controller, harness } = ponderingSingle();
    controller.submitHumanMove("8i8h");
    controller.resign();
    expect(harness.lines("white")).toContain("stop");
    controller.startGame(SINGLE_SETTINGS, `${BOARD} b`);
    controller.receive("white", "info string stop external");
    controller.receive("white", "bestmove 5d5e");
    expect(controller.snapshot.moves).toEqual([]);
    expect(controller.snapshot.phase).toBe("starting");
    controller.receive("white", "readyok");
    expect(controller.snapshot.phase).toBe("starting");
    controller.receive("white", "readyok");
    controller.receive("white", state("b"));
    controller.receive("white", state("b"));
    controller.receive("white", "moves 6i6h");
    expect(controller.snapshot.phase).toBe("playing");
    expect(controller.snapshot.moves).toEqual([]);
  });

  it("drains a pending forecast query when resignation is followed by an immediate restart", () => {
    const { controller } = connect();
    startSingle(controller);
    humanFirstMove(controller);
    whitePrediction(controller);
    controller.resign();
    controller.startGame(SINGLE_SETTINGS, `${BOARD} b`);
    controller.receive("white", state("w", PREDICTED_BOARD));
    controller.receive("white", "readyok");
    expect(controller.snapshot.phase).toBe("starting");
    expect(controller.snapshot.currentBoard).toBeUndefined();
    controller.receive("white", "readyok");
    controller.receive("white", state("b"));
    controller.receive("white", state("b"));
    controller.receive("white", "moves 6i6h");
    expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
    expect(controller.snapshot.moves).toEqual([]);
  });
});
