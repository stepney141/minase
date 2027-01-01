import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { GameController } from "./game";
import type { AnalysisRequest, AnalysisSnapshot } from "./game";
import type { Seat } from "@stepney141/minase-chushogi-ui/seat";
import { INITIAL_START_POSITION } from "@stepney141/minase-chushogi-ui/start-position";
import type { TimeControl } from "@stepney141/minase-chushogi-ui/usi-commands";
import type { GameSettings } from "./types";

const BOARD = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL";
const AFTER_HUMAN = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I2P1I3/PPPPPP1PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL";
const RULES = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const MOVETIME: TimeControl = { kind: "movetime", movetimeMs: { black: 100, white: 200 } };
const CLOCK: TimeControl = { kind: "clock", mainTimeMs: 1_000, byoyomiMs: 500 };

function settings(engineSeat: Seat, timeControl: TimeControl = MOVETIME): GameSettings {
  return {
    ruleSet: RULES,
    startPosition: INITIAL_START_POSITION,
    seats: {
      black: engineSeat === "black" ? { kind: "engine", usiHash: 16 } : { kind: "human" },
      white: engineSeat === "white" ? { kind: "engine", usiHash: 16 } : { kind: "human" },
    },
    timeControl,
  };
}

function state(side: "b" | "w", board = BOARD, status = "ongoing"): string {
  return `state rules ${RULES} board ${board} ${side} status ${status}`;
}

function createGame(seat: Seat = "white") {
  const observer = {
    send: vi.fn(), changed: vi.fn(), searchInfo: vi.fn(), diagnostic: vi.fn(),
    analysisChanged: vi.fn<(snapshot: AnalysisSnapshot) => void>(),
  };
  const game = new GameController(observer, seat, Date.now);
  const receive = (line: string) => game.receive(seat, line);
  const commands = () => observer.send.mock.calls.map(([, line]) => line);

  function handshake(multiPvMax = 35856): void {
    game.engineStarted(seat, 32, 1, RULES);
    receive("id name Fixed Minase");
    receive("option name USI_Hash type spin default 16 min 1 max 32");
    receive(`option name MultiPV type spin default 1 min 1 max ${multiPvMax}`);
    receive("usiok");
  }

  function start(timeControl: TimeControl = MOVETIME): void {
    game.startGame(settings(seat, timeControl), `${BOARD} b`);
    receive("readyok");
    receive(state("b"));
    receive(state("b"));
    receive("moves 6i6h 7i7h");
  }

  return { game, observer, receive, commands, handshake, start };
}

describe("single USI engine setup", () => {
  it("handshakes only with the assigned engine and waits for usiok", () => {
    const { game, observer, receive } = createGame();
    game.engineStarted("white", 32, 1, RULES);
    expect(observer.send).toHaveBeenCalledExactlyOnceWith("white", "usi");
    receive("id name Fixed Minase");
    expect(game.snapshot.phase).toBe("handshake");
    receive("usiok");
    expect(game.snapshot.phase).toBe("ready");
    expect(game.snapshot.engines.white).toMatchObject({ handshakeComplete: true, maxHashMiB: 32, maxThreads: 1 });
    expect(game.snapshot.engines.black.handshakeComplete).toBe(false);
  });

  it("rejects settings for the wrong seat before sending commands", () => {
    const { game, observer, handshake } = createGame();
    handshake();
    observer.send.mockClear();
    expect(() => game.startGame(settings("black"), `${BOARD} b`)).toThrow();
    expect(game.snapshot.phase).toBe("ready");
    expect(observer.send).not.toHaveBeenCalled();
  });

  it.each([33, 0, 1.5, Number.POSITIVE_INFINITY, 9_007_199_254_740_992])("rejects invalid USI_Hash %s before sending commands", (usiHash) => {
    const { game, observer, handshake } = createGame();
    handshake();
    observer.send.mockClear();
    const defaults = settings("white");
    expect(() => game.startGame({
      ...defaults, seats: { ...defaults.seats, white: { kind: "engine", usiHash } },
    }, `${BOARD} b`)).toThrow(/USI_Hash/);
    expect(observer.send).not.toHaveBeenCalled();
  });

  it("waits for readyok after the network checksum and uses the engine to check the human turn", () => {
    const { game, observer, receive, commands, handshake } = createGame();
    handshake();
    observer.send.mockClear();
    game.startGame(settings("white"), `${BOARD} b`);
    receive(`info string network_sha256 ${"a".repeat(64)}`);
    expect(commands()).toEqual([`setoption name RuleSet value ${RULES}`, "setoption name USI_Hash value 16", "isready"]);
    expect(game.snapshot.phase).toBe("starting");
    receive("readyok");
    expect(commands().slice(-3)).toEqual(["usinewgame", "position startpos", "state"]);
    receive(state("b"));
    expect(game.snapshot).toMatchObject({ activeSeat: "black", turnActivity: "checking-position" });
    expect(game.snapshot.currentBoard).toBeUndefined();
    receive(state("b"));
    expect(commands().at(-1)).toBe("moves");
    receive("moves 6i6h 7i7h");
    expect(game.snapshot).toMatchObject({ activeSeat: "black", turnActivity: "awaiting-human-move", legalMoves: ["6i6h", "7i7h"] });
    expect(observer.send.mock.calls.every(([seat]) => seat === "white")).toBe(true);
  });
});

const ANALYSIS_START: AnalysisRequest = {
  ruleSet: RULES,
  usiHash: 16,
  multiPv: 3,
  target: {
    ply: 0, baseSfen: INITIAL_START_POSITION.baseSfen, moves: [], expectedBoard: `${BOARD} b`,
    sideToMove: "black", playedMove: "6i6h", canonicalPlayedMove: "6i6h",
  },
};
const ANALYSIS_AFTER_MOVE: AnalysisRequest = {
  ...ANALYSIS_START,
  target: {
    ply: 1, baseSfen: INITIAL_START_POSITION.baseSfen, moves: ["6i6h"], expectedBoard: `${AFTER_HUMAN} w`,
    sideToMove: "white",
  },
};

const BARRIERS = ["gameover", "configuration", "state", "search", "stopping"] as const;

function finishGame(setup: ReturnType<typeof createGame>, drain = true): void {
  setup.start();
  setup.game.resign();
  if (drain) setup.receive("readyok");
}

function analysisAt(stage: (typeof BARRIERS)[number]) {
  const setup = createGame();
  const { game, receive, handshake } = setup;
  handshake();
  finishGame(setup, stage !== "gameover");
  game.startAnalysis(ANALYSIS_START);
  if (stage === "state" || stage === "search" || stage === "stopping") receive("readyok");
  if (stage === "search" || stage === "stopping") receive(state("b"));
  if (stage === "stopping") game.startAnalysis(ANALYSIS_AFTER_MOVE);
  return setup;
}

describe("position analysis", () => {
  it.each(["idle", "ready", "playing"] as const)("rejects analysis before a game finishes (%s)", (phase) => {
    const { game, observer, commands, handshake, start } = createGame();
    if (phase !== "idle") handshake();
    if (phase === "playing") start();
    observer.send.mockClear();
    game.startAnalysis(ANALYSIS_START);
    expect(commands()).toEqual([]);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: false, run: { kind: "error", message: expect.any(String) },
    });
  });
  it.each(BARRIERS)("coalesces rapid navigation while waiting on %s", (stage) => {
    const { game, observer, receive, commands } = analysisAt(stage);
    observer.send.mockClear();
    game.startAnalysis(ANALYSIS_START);
    game.startAnalysis(ANALYSIS_AFTER_MOVE);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: true, target: ANALYSIS_AFTER_MOVE.target, run: { kind: "preparing" },
    });
    const stoppingNow = stage === "state" || stage === "search";
    expect(commands()).toEqual(stoppingNow ? ["gameover", "isready"] : []);
    if (stage !== "configuration") {
      receive(state("b"));
      receive("info string error: stale error");
      receive("bestmove 6i6h");
    }
    receive("readyok");
    if (stage === "gameover") {
      expect(commands()).toContain(`setoption name RuleSet value ${RULES}`);
      receive("readyok");
    }
    expect(commands().filter((line) => line.startsWith("position"))).toEqual(["position startpos moves 6i6h"]);
    receive(state("w", AFTER_HUMAN));
    expect(commands().filter((line) => line === "go infinite")).toHaveLength(1);
  });

  it.each(BARRIERS)("gives a rematch priority over analysis waiting on %s", (stage) => {
    const { game, observer, receive, commands } = analysisAt(stage);
    observer.send.mockClear();
    game.startGame(settings("white"), `${BOARD} b`);
    expect(game.snapshot.phase).toBe("starting");
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({ active: false, run: { kind: "idle" } });
    expect(commands()).toEqual(stage === "state" || stage === "search" ? ["gameover", "isready"] : []);

    receive("info string error: stale error before the barrier");
    receive(state("b"));
    receive("readyok");
    expect(commands().at(-1)).toBe("isready");
    expect(commands()).not.toContain("usinewgame");
    receive("readyok");
    receive(state("b"));
    receive(state("b"));
    receive("moves 6i6h");
    expect(commands().filter((line) => line === "usinewgame")).toHaveLength(1);
    expect(commands()).not.toContain("go infinite");
    expect(game.snapshot).toMatchObject({ phase: "playing", turnActivity: "awaiting-human-move" });
  });

  it.each([
    { ruleSet: "" }, { usiHash: 33 }, { usiHash: Number.NaN }, { multiPv: 0 }, { multiPv: 33 },
  ])("reports an invalid analysis request without sending USI commands (%o)", (invalid) => {
    const setup = createGame();
    const { game, observer, commands, handshake } = setup;
    expect(game.snapshot.engineUsable).toBe(true);
    game.startAnalysis(ANALYSIS_START);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: false, run: { kind: "error", message: expect.any(String) },
    });
    expect(commands()).toEqual([]);
    handshake();
    finishGame(setup);
    observer.send.mockClear();
    game.startAnalysis({ ...ANALYSIS_START, ...invalid });
    expect(commands()).toEqual([]);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: true, target: ANALYSIS_START.target, run: { kind: "error", message: expect.any(String) },
    });
  });

  it("waits for the failed configuration to drain, then configures the latest request", () => {
    const { game, commands, receive, observer } = analysisAt("configuration");
    observer.send.mockClear();
    const error = "info string error: could not apply settings";
    receive(error);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: true, target: ANALYSIS_START.target, run: { kind: "error", message: error },
    });
    const latest = { ...ANALYSIS_AFTER_MOVE, multiPv: 5 };
    game.startAnalysis(latest);
    expect(commands()).toEqual([]);
    receive("readyok");
    expect(commands()).toEqual([
      `setoption name RuleSet value ${RULES}`, "setoption name USI_Hash value 16",
      "setoption name MultiPV value 5", "isready",
    ]);
    receive("readyok");
    expect(commands().slice(-2)).toEqual(["position startpos moves 6i6h", "state"]);
  });

  it("caps analysis MultiPV at the engine's declared maximum when it is below 32", () => {
    const setup = createGame();
    const { game, observer, commands, handshake } = setup;
    handshake(2);
    finishGame(setup);
    observer.send.mockClear();
    game.startAnalysis(ANALYSIS_START);
    expect(commands()).toEqual([]);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith(expect.objectContaining({
      run: { kind: "error", message: expect.stringContaining("MultiPV") },
    }));
    game.startAnalysis({ ...ANALYSIS_START, multiPv: 2 });
    expect(commands().slice(-2)).toEqual(["setoption name MultiPV value 2", "isready"]);
  });

  it("does not query a position after a failed configuration even when readyok arrives", () => {
    const { commands, receive, observer, game } = analysisAt("configuration");
    observer.send.mockClear();
    receive("info string network_sha256 example");
    receive("info string error: rejected configuration");
    receive("readyok");
    expect(commands()).toEqual([]);
    expect(game.snapshot).toMatchObject({ phase: "finished", engineUsable: true });
  });

  it("applies a changed configuration before querying the latest position", () => {
    const { game, commands, receive, observer } = analysisAt("configuration");
    observer.send.mockClear();
    game.startAnalysis({ ...ANALYSIS_AFTER_MOVE, usiHash: 24, multiPv: 12 });
    expect(commands()).toEqual([]);
    receive("readyok");
    expect(commands()).toEqual([
      `setoption name RuleSet value ${RULES}`, "setoption name USI_Hash value 24",
      "setoption name MultiPV value 12", "isready",
    ]);
    receive("readyok");
    expect(commands().slice(-2)).toEqual(["position startpos moves 6i6h", "state"]);
  });

  it.each([
    state("b").replace(RULES, "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard"),
    state("w"), state("b", AFTER_HUMAN),
    "info string error: state rejected",
  ])("rejects an invalid analysis state without starting search (%s)", (line) => {
    const { commands, receive, observer, game } = analysisAt("state");
    observer.send.mockClear();
    receive(line);
    expect(commands()).toEqual(["gameover", "isready"]);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: true, target: ANALYSIS_START.target, run: { kind: "error", message: expect.any(String) },
    });
    expect(game.snapshot).toMatchObject({ phase: "finished", engineUsable: true });
  });

  it("reuses a terminal reply and resumes analysis one move earlier", () => {
    const setup = createGame();
    const { game, commands, receive, observer, handshake } = setup;
    handshake();
    finishGame(setup);
    game.startAnalysis(ANALYSIS_AFTER_MOVE);
    receive("readyok");
    receive(state("w", AFTER_HUMAN, "draw repetition"));
    expect(commands()).not.toContain("go infinite");
    expect(commands().slice(-2)).toEqual(["gameover", "isready"]);
    const terminal = { active: true, target: ANALYSIS_AFTER_MOVE.target, run: { kind: "terminal", reason: "repetition" } };
    expect(observer.analysisChanged).toHaveBeenLastCalledWith(terminal);
    observer.send.mockClear();
    game.startAnalysis(ANALYSIS_AFTER_MOVE);
    receive("readyok");
    game.startAnalysis(ANALYSIS_AFTER_MOVE);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith(terminal);
    expect(commands()).toEqual([]);
    game.startAnalysis(ANALYSIS_START);
    receive(state("b"));
    expect(commands()).toEqual(["position startpos", "state", "go infinite"]);
  });

  it("discards an obsolete state reply after analysis is turned off", () => {
    const { game, commands, receive, observer } = analysisAt("state");
    observer.send.mockClear();
    game.stopAnalysis();
    receive(state("b"));
    receive("readyok");
    expect(commands()).toEqual(["gameover", "isready"]);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({ active: false, run: { kind: "idle" } });
  });

  it("drains an engine-reported analysis error and allows a new analysis", () => {
    const { game, commands, receive, observer } = analysisAt("search");
    observer.send.mockClear();
    const message = "info string error: search failed";
    receive(message);
    expect(commands()).toEqual(["gameover", "isready"]);
    expect(game.snapshot).toMatchObject({ phase: "finished", engineUsable: true });
    expect(observer.analysisChanged).toHaveBeenLastCalledWith(expect.objectContaining({
      run: { kind: "error", message },
    }));
    game.startAnalysis(ANALYSIS_AFTER_MOVE);
    receive("readyok");
    receive(state("w", AFTER_HUMAN));
    expect(commands().at(-1)).toBe("go infinite");
  });

  it("marks the engine unusable on a malformed search reply", () => {
    const { game, receive, observer } = analysisAt("search");
    receive("info depth invalid");
    expect(game.snapshot).toMatchObject({ phase: "finished", engineUsable: false });
    expect(observer.analysisChanged).toHaveBeenLastCalledWith(expect.objectContaining({
      run: { kind: "error", message: expect.any(String) },
    }));
  });

  it("ends active analysis on engine failure after a game and preserves its result", () => {
    const { game, receive, commands, observer } = analysisAt("gameover");
    const { outcome, terminationReason } = game.snapshot;
    receive("readyok");
    receive("readyok");
    receive(state("b"));
    expect(commands().at(-1)).toBe("go infinite");
    observer.send.mockClear();
    game.engineFailed("worker error");
    expect(game.snapshot).toMatchObject({ phase: "finished", engineUsable: false, outcome, terminationReason });
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: false, target: ANALYSIS_START.target, run: { kind: "error", message: "worker error" },
    });
    game.startAnalysis(ANALYSIS_START);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: false, run: { kind: "error", message: expect.any(String) },
    });
    expect(() => game.startGame(settings("white"), `${BOARD} b`)).toThrow();
    expect(commands()).toEqual([]);
  });

  it("stops and drains an active search when replacement analysis settings are invalid", () => {
    const { game, commands, receive, observer } = analysisAt("search");
    observer.send.mockClear();
    game.startAnalysis({ ...ANALYSIS_START, usiHash: 64 });
    expect(commands()).toEqual(["gameover", "isready"]);
    expect(observer.analysisChanged).toHaveBeenLastCalledWith({
      active: true, target: ANALYSIS_START.target, run: { kind: "error", message: expect.stringContaining("USI_Hash") },
    });
    receive("readyok");
    expect(commands()).toEqual(["gameover", "isready"]);
  });

  it("keeps an ongoing search running when asked to analyze the same position and settings", () => {
    const { game, commands, receive, observer } = analysisAt("search");
    receive("info depth 4 score cp 35 pv 6i6h");
    observer.send.mockClear();
    observer.analysisChanged.mockClear();
    game.startAnalysis(ANALYSIS_START);
    expect(commands()).toEqual([]);
    expect(observer.analysisChanged).not.toHaveBeenCalled();
  });
});

describe("human and engine turns", () => {
  it("rejects a move out of phase or not in the engine's legal list", () => {
    const { game, handshake, start } = createGame();
    const idle = game.snapshot;
    expect(() => game.submitHumanMove("6i6h")).toThrow();
    expect(game.snapshot).toEqual(idle);
    handshake();
    start();
    const playing = game.snapshot;
    expect(() => game.submitHumanMove("8i8h")).toThrow();
    expect(game.snapshot).toEqual(playing);
  });

  it("alternates human and engine turns, recording ranked searches only for the engine move", () => {
    const { game, receive, commands, observer, handshake, start } = createGame();
    handshake();
    start();
    expect(commands().some((line) => line.startsWith("go "))).toBe(false);
    expect(game.snapshot.clock).toBeUndefined();
    game.submitHumanMove("6i6h");
    expect(game.snapshot).toMatchObject({ moves: ["6i6h"], evals: [undefined], turnActivity: "checking-position" });
    expect(game.snapshot.legalMoves).toBeUndefined();
    expect(commands().slice(-2)).toEqual(["position startpos moves 6i6h", "state"]);
    receive(state("w", AFTER_HUMAN));
    receive("moves 6d6e 7d7e");
    expect(game.snapshot.turnActivity).toBe("searching");
    expect(commands().at(-1)).toBe("go movetime 200");
    receive("info depth 7 multipv 1 score cp 42 nodes 600 pv 6d6e 7i7h");
    receive("info depth 7 multipv 2 score cp 37 pv 7d7e");
    expect(observer.searchInfo).toHaveBeenLastCalledWith("white", { depth: 7, multipv: 2, score: "cp 37", pv: "7d7e" });
    receive("bestmove 6d6e");
    receive(state("b"));
    receive("moves 7i7h");
    expect(game.snapshot).toMatchObject({
      moves: ["6i6h", "6d6e"], boardSnapshots: [`${AFTER_HUMAN} w`, `${BOARD} b`], evals: [undefined, "cp 42"],
      searches: [{ variations: [] }, { score: "cp 42", variations: [
        { rank: 1, score: "cp 42", pv: "6d6e 7i7h" }, { rank: 2, score: "cp 37", pv: "7d7e" },
      ] }],
      turnActivity: "awaiting-human-move",
    });
  });

  it("stops on an unexpected response while awaiting a human move", () => {
    const { game, receive, handshake, start } = createGame();
    handshake();
    start();
    receive("info depth 1");
    expect(game.snapshot.phase).toBe("stopped");
    expect(game.snapshot.legalMoves).toBeUndefined();
  });

  it.each(["info string error: search failed", "info score mate +-0", "bestmove win", "bestmove 3a3b"])(
    "stops on an invalid search response: %s", (line) => {
      const { game, receive, handshake, start } = createGame("black");
      handshake();
      start();
      receive(line);
      expect(game.snapshot.phase).toBe("stopped");
      expect(game.snapshot.moves).toEqual([]);
    },
  );

  it.each(["black", "white"] as const)("starts at a White-to-move SFEN when the engine is %s", (engineSeat) => {
    const { game, receive, commands, handshake } = createGame(engineSeat);
    const board = "11k/12/12/12/12/12/12/12/12/12/12/K10G";
    const sfen = `${board} w - 41`;
    handshake();
    game.startGame({ ...settings(engineSeat), startPosition: { baseSfen: sfen, moves: [] } }, `${board} w`);
    receive("readyok");
    expect(commands()).toContain(`position sfen ${sfen}`);
    receive(state("w", board));
    receive(state("w", board));
    receive("moves 1a2a");
    expect(game.snapshot.activeSeat).toBe("white");
    if (engineSeat === "white") receive("bestmove 1a2a");
    else game.submitHumanMove("1a2a");
    expect(commands().slice(-2)).toEqual([`position sfen ${sfen} moves 1a2a`, "state"]);
    expect(game.snapshot.activeSeat).toBe("black");
  });

  it.each(["wrong board", "terminal state", "engine rejection"])("cancels an invalid start (%s) and drains it before retrying", (invalid) => {
    const { game, receive, commands, handshake } = createGame();
    handshake();
    game.startGame(settings("white"), `${BOARD} b`);
    receive("readyok");
    receive(invalid === "wrong board" ? state("w") : invalid === "terminal state"
      ? state("b", BOARD, "win black royal-capture") : "info string error: invalid start position");
    expect(game.snapshot).toMatchObject({ phase: "finished", outcome: { kind: "cancelled" } });
    expect(commands().slice(-2)).toEqual(["gameover", "isready"]);
    game.startGame(settings("white"), `${BOARD} b`);
    receive("readyok"); // The failed game's barrier.
    expect(game.snapshot.phase).toBe("starting");
    expect(commands().at(-1)).toBe("isready");
    receive("readyok");
    expect(commands().slice(-3)).toEqual(["usinewgame", "position startpos", "state"]);
  });
});

describe("game boundaries without ponder", () => {
  beforeEach(() => { vi.useFakeTimers(); vi.setSystemTime(0); });
  afterEach(() => { vi.clearAllTimers(); vi.useRealTimers(); });

  it.each([
    { ending: "human resignation", command: "gameover win", outcome: { kind: "win", winner: "white", reason: "先手の投了" } },
    { ending: "engine resignation", command: "gameover lose", outcome: { kind: "win", winner: "black", reason: "後手の投了" } },
    { ending: "timeout", command: "gameover lose", outcome: { kind: "win", winner: "black", reason: "後手の時間切れ" } },
    { ending: "draw", command: "gameover draw", outcome: { kind: "draw", reason: "repetition" } },
  ])("drains stale replies before a rematch after $ending", ({ ending, command, outcome }) => {
    const { game, receive, observer, commands, handshake, start } = createGame();
    handshake();
    start(ending === "timeout" ? CLOCK : MOVETIME);
    game.submitHumanMove("6i6h");
    if (ending !== "draw") {
      receive(state("w", AFTER_HUMAN));
      receive("moves 6d6e");
    }
    observer.send.mockClear();
    if (ending === "human resignation") game.resign();
    else if (ending === "engine resignation") receive("bestmove resign");
    else if (ending === "timeout") vi.advanceTimersByTime(1_500);
    else receive(state("w", AFTER_HUMAN, "draw repetition"));
    expect(commands()).toEqual([command, "isready"]);
    expect(game.snapshot).toMatchObject({ phase: "finished", outcome });

    game.startGame(settings("white"), `${BOARD} b`);
    receive("bestmove 6d6e");
    receive("info string error: stale failure");
    receive("readyok");
    expect(game.snapshot).toMatchObject({ phase: "starting", moves: [] });
    expect(commands().at(-1)).toBe("isready");
    receive("readyok");
    receive(state("b"));
    receive(state("b"));
    receive("moves 6i6h");
    expect(game.snapshot).toMatchObject({ phase: "playing", turnActivity: "awaiting-human-move", moves: [] });
  });

  it("uses both remaining times and resets byoyomi for the next turn", () => {
    const { game, receive, commands, handshake, start } = createGame();
    handshake();
    start(CLOCK);
    vi.advanceTimersByTime(300);
    game.submitHumanMove("6i6h");
    expect(game.snapshot.clock).toEqual({ byoyomiMs: 500, mainMs: { black: 700, white: 1_000 } });
    receive(state("w", AFTER_HUMAN));
    receive("moves 6d6e");
    expect(commands().at(-1)).toBe("go btime 700 wtime 1000 byoyomi 500");
    vi.advanceTimersByTime(1_200);
    receive("bestmove 6d6e");
    receive(state("b"));
    receive("moves 7i7h");
    expect(game.snapshot.clock?.mainMs).toEqual({ black: 700, white: 0 });
    vi.advanceTimersByTime(900);
    game.submitHumanMove("7i7h");
    receive(state("w"));
    receive("moves 7d7e");
    expect(commands().at(-1)).toBe("go btime 0 wtime 0 byoyomi 500");
  });

  it("expires the clock when a late bestmove arrives before the background timer", () => {
    const { game, receive, commands, handshake, start } = createGame("black");
    handshake();
    start(CLOCK);
    vi.setSystemTime(1_500);
    receive("bestmove 6i6h");
    expect(game.snapshot).toMatchObject({ phase: "finished", moves: [], outcome: { winner: "white", reason: "先手の時間切れ" } });
    const sentAtFinish = commands();
    expect(sentAtFinish.slice(-2)).toEqual(["gameover lose", "isready"]);
    vi.advanceTimersByTime(5_000);
    expect(commands()).toEqual(sentAtFinish);
  });
});
