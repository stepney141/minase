// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { INITIAL_BOARD_SFEN, createBoardView } from "@stepney141/minase-chushogi-ui/board";
import type { EvalGraph } from "@stepney141/minase-chushogi-ui/eval-graph";
import type { Seat } from "@stepney141/minase-chushogi-ui/seat";
import type { Evaluation } from "../../crates/engine/web/protocol";
import { fetchEngines } from "../shared/engines";
import type { GameController } from "../shared/game";
import { fetchPositionPreview } from "../shared/position-preview";
import type { WorkerSessionHandlers } from "../shared/worker-session";
import { mountHumanVsAiPage } from "./page";

const sessions = vi.hoisted(() => [] as {
  seat: Seat;
  evaluation: Evaluation;
  initialRules: string;
  controller: GameController;
  handlers: WorkerSessionHandlers;
  sent: { seat: Seat; line: string }[];
  close: ReturnType<typeof vi.fn>;
}[]);

const boardView = vi.hoisted(() => ({
  setPosition: vi.fn(), setInput: vi.fn(), toggleOrientation: vi.fn(), destroy: vi.fn(),
}));
const renderGraph = vi.hoisted(() => vi.fn<EvalGraph["render"]>());
const resizeGraph = vi.hoisted(() => vi.fn<EvalGraph["resize"]>());

vi.mock("@stepney141/minase-chushogi-ui/board", async (importOriginal) => {
  const original = await importOriginal<typeof import("@stepney141/minase-chushogi-ui/board")>();
  return {
    ...original,
    createBoardView: vi.fn<typeof createBoardView>(() => boardView),
  };
});

vi.mock("@stepney141/minase-chushogi-ui/eval-graph", async (importOriginal) => {
  const original = await importOriginal<typeof import("@stepney141/minase-chushogi-ui/eval-graph")>();
  return {
    ...original,
    createEvalGraph: () => ({ render: renderGraph, resize: resizeGraph, bindEvalGraphControls: vi.fn() }),
  };
});

vi.mock("../shared/position-preview", () => ({ fetchPositionPreview: vi.fn() }));

vi.mock("../shared/worker-session", async () => {
  const { GameController } = await import("../shared/game");
  return {
    createWorkerSession(
      seat: Seat,
      evaluation: Evaluation,
      initialRules: string,
      handlers: WorkerSessionHandlers,
      now: () => number,
    ) {
      const sent: { seat: Seat; line: string }[] = [];
      const controller = new GameController({
        send: (seat, line) => sent.push({ seat, line }),
        changed: handlers.changed,
        searchInfo: handlers.searchInfo,
        analysisChanged: handlers.analysisChanged,
        diagnostic: vi.fn(),
      }, seat, now);
      const session = { seat, evaluation, initialRules, controller, handlers, sent, close: vi.fn() };
      sessions.push(session);
      return session;
    },
  };
});

function element<T extends Element>(selector: string): T {
  const found = document.querySelector<T>(selector);
  if (found === null) throw new Error(`Missing element: ${selector}`);
  return found;
}

function click(selector: string): void {
  element<HTMLButtonElement>(selector).click();
}

function fill(selector: string, value: string): void {
  const input = element<HTMLInputElement>(selector);
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

function resignGame(): void {
  click("#resign-game");
  expect(element<HTMLDialogElement>("#confirm-dialog").open).toBe(true);
  click("#confirm-accept");
}

function openPositionEditor(): void {
  click("#open-settings");
  click("#edit-start-position");
}

function declare(controller: GameController, seat: Seat, rules: string): void {
  controller.engineStarted(seat, 32, 1, rules);
  controller.receive(seat, "id name Test Minase");
  controller.receive(seat, "option name RuleSet type string default <empty>");
  controller.receive(seat, "usiok");
}

const ENGINES = await fetchEngines();

beforeEach(() => {
  vi.useFakeTimers();
  sessions.length = 0;
  vi.clearAllMocks();
  vi.mocked(fetchPositionPreview).mockReset();
  const root = document.createElement("div");
  document.body.append(root);
  mountHumanVsAiPage(root, ENGINES, RULES);
});

afterEach(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
  document.body.replaceChildren();
});

it("mounts human controls with the JCSA rules and sends the chosen preset to Minase", () => {
  const session = sessions[0]!;
  expect(element<HTMLInputElement>('input[name="human-seat"][value="black"]').checked).toBe(true);
  expect(element<HTMLButtonElement>("#resign-game").disabled).toBe(true);
  expect(element<HTMLButtonElement>("#start-game").disabled).toBe(true);

  expect(session.initialRules).toBe(RULES);
  declare(session.controller, "white", session.initialRules);
  expect(element('[data-rule-preset="JCSA"]').getAttribute("aria-pressed")).toBe("true");
  expect(element<HTMLButtonElement>("#start-game").disabled).toBe(false);
  click("#open-settings");
  const preset = element<HTMLButtonElement>('[data-rule-preset="lishogi"]');
  preset.click();
  click("#close-settings");
  const startGame = vi.spyOn(session.controller, "startGame");
  boardView.setPosition.mockClear();
  element<HTMLButtonElement>("#start-game").click();

  expect(session.sent).toContainEqual({
    seat: "white", line: `setoption name RuleSet value ${LISHOGI}`,
  });
  expect(session.sent.every(({ seat }) => seat === "white")).toBe(true);
  expect(session.controller.snapshot.phase).toBe("starting");
  expect(startGame).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
    startPosition: { baseSfen: INITIAL_BOARD_SFEN, moves: [] },
  }), INITIAL_BOARD_SFEN.split(" ", 2).join(" "));
  expect(boardView.setPosition).toHaveBeenLastCalledWith(INITIAL_BOARD_SFEN, undefined);
  expect(preset.matches(":disabled")).toBe(true);
});

it("opens a Worker for the other AI seat with the app's initial rules", () => {
  const previous = sessions[0]!;
  declare(previous.controller, "white", previous.initialRules);
  element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
  expect(previous.close).toHaveBeenCalledOnce();
  expect(sessions).toHaveLength(2);
  expect(element<HTMLButtonElement>("#start-game").disabled).toBe(true);
  const current = sessions[1]!;
  expect(current).toMatchObject({ seat: "black", initialRules: RULES });
  declare(current.controller, "black", current.initialRules);
  expect(element('[data-rule-preset="JCSA"]').getAttribute("aria-pressed")).toBe("true");
  element<HTMLButtonElement>("#start-game").click();
  expect(current.sent).toContainEqual({
    seat: "black", line: `setoption name RuleSet value ${RULES}`,
  });
  expect(current.sent.every(({ seat }) => seat === "black")).toBe(true);
});

it("locks seat selection during a game and restores it after human resignation", () => {
  const session = sessions[0]!;
  const radios = Array.from(document.querySelectorAll<HTMLInputElement>(
    'input[name="human-seat"]',
  ));
  const resign = element<HTMLButtonElement>("#resign-game");
  const engineSelect = element<HTMLSelectElement>("#white-engine");
  expect(radios).toHaveLength(2);
  expect(radios.every((radio) => !radio.disabled)).toBe(true);

  declare(session.controller, "white", RULES);
  element<HTMLButtonElement>("#start-game").click();
  expect(session.controller.snapshot.phase).toBe("starting");
  expect(radios.every((radio) => radio.disabled)).toBe(true);
  expect(engineSelect.disabled).toBe(true);
  expect(resign.disabled).toBe(true);
  expect(document.querySelector("#stop-game")).toBeNull();

  session.controller.receive("white", "readyok");
  session.controller.receive(
    "white",
    `state rules ${RULES} board ${INITIAL_BOARD_SFEN.split(" ")[0]} b status ongoing`,
  );
  session.controller.receive(
    "white",
    `state rules ${RULES} board ${INITIAL_BOARD_SFEN.split(" ")[0]} b status ongoing`,
  );
  session.controller.receive("white", "moves 6i6h 7i7h");
  expect(session.controller.snapshot.phase).toBe("playing");
  expect(radios.every((radio) => radio.disabled)).toBe(true);
  expect(engineSelect.disabled).toBe(true);
  expect(resign.disabled).toBe(false);

  resign.click();
  expect(element<HTMLDialogElement>("#confirm-dialog").open).toBe(true);
  expect(session.controller.snapshot.phase).toBe("playing");
  expect(element("#confirm-title").textContent).toBe("投了しますか？");
  expect(element("#confirm-accept").textContent).toBe("投了");
  click("#confirm-accept");
  expect(element<HTMLDialogElement>("#confirm-dialog").open).toBe(false);
  expect(session.controller.snapshot.phase).toBe("finished");
  expect(session.controller.snapshot.outcome).toEqual({
    kind: "win", winner: "white", reason: "先手の投了",
  });
  expect(resign.disabled).toBe(true);
  expect(radios.every((radio) => !radio.disabled)).toBe(true);
  expect(engineSelect.disabled).toBe(false);
});

const RULES = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const LISHOGI = "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only";
const HACHU = "lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only";
const PAST_POSITION_LABEL = "過去局面";

function state(side: "b" | "w", status = "ongoing", board = INITIAL_BOARD_SFEN.split(" ")[0]): string {
  return `state rules ${RULES} board ${board} ${side} status ${status}`;
}

function expectActivity(activeSeat?: Seat, activity?: string): void {
  for (const seat of ["black", "white"] as const) {
    expect(element(`#${seat}-activity`).textContent).toBe(
      seat === activeSeat ? `手番 · ${activity}` : "",
    );
    expect(element(`#${seat}-seat`).classList.contains("active")).toBe(seat === activeSeat);
  }
}

function expectTermination(heading: string, result: string, reason: string): void {
  expect(element("#status-heading").textContent).toBe(heading);
  expect(element<HTMLElement>("#game-termination").hidden).toBe(false);
  expect(element("#game-result").textContent).toBe(result);
  expect(element("#termination-reason").textContent).toBe(reason);
  expectActivity();
}

function startHumanGame(humanSeat: Seat = "black", clock = false): GameController {
  if (humanSeat === "white") {
    element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
  }
  const controller = sessions.at(-1)!.controller;
  const engineSeat = humanSeat === "black" ? "white" : "black";
  declare(controller, engineSeat, RULES);
  if (clock) click('[data-quick-time="clock"]');
  element<HTMLButtonElement>("#start-game").click();
  controller.receive(engineSeat, "readyok");
  controller.receive(engineSeat, state("b"));
  return controller;
}

function reachWhiteHumanTurn(): GameController {
  const controller = startHumanGame("white");
  controller.receive("black", state("b"));
  controller.receive("black", "moves 6i6h");
  controller.receive("black", "info depth 4 score cp 31 nodes 120 nps 600 pv 6i6h 6d6e");
  controller.receive("black", "bestmove 6i6h");
  controller.receive("black", state("w"));
  controller.receive("black", "moves 6d6e");
  return controller;
}

function expectFirstEngineSearch(viewedPly: number): void {
  expect(element("#search-kicker").textContent).toBe(`${viewedPly}手目の局面`);
  expect(element<HTMLElement>("#black-search-source").hidden).toBe(false);
  expect(element("#black-search-source").textContent).toBe("1手目の探索");
  expect([...document.querySelectorAll("#black-search dt")].map((node) => node.textContent))
    .toEqual(["深さ", "評価値", "局面数", "速度"]);
  expect([...document.querySelectorAll("#black-search dd")].map((node) => node.textContent))
    .toEqual(["4", "cp 31", "120", "600"]);
  expect(element("#black-search p").textContent).toBe("pv 6i6h 6d6e");
  expect(document.querySelector("#white-search")).toBeNull();
}

it("shows the engine move's search and carries it into the following confirmed human move", () => {
  const controller = reachWhiteHumanTurn();
  kifuRows()[0]!.click();
  expectFirstEngineSearch(1);
  element<HTMLButtonElement>("#live-position").click();

  controller.submitHumanMove("6d6e");
  const unconfirmed = kifuRows()[1]!;
  expect(unconfirmed.disabled).toBe(true);
  unconfirmed.click();
  expect(element("#search-kicker").textContent).toBe("最新値");

  controller.receive("black", state("b"));
  controller.receive("black", "moves 7i7h");
  const confirmed = kifuRows()[1]!;
  expect(confirmed.disabled).toBe(false);
  confirmed.click();
  expectFirstEngineSearch(2);

  const summary = element("#black-search dl");
  const pv = element("#black-search p");
  controller.receive("black", "info depth 7 score cp 70 pv 7i7h");
  expect(element("#black-search dl")).toBe(summary);
  expect(element("#black-search p")).toBe(pv);
  controller.receive("black", "bestmove 7i7h");
  controller.receive("black", state("w"));
  expect(element("#black-search dl")).toBe(summary);
  expect(element("#black-search p")).toBe(pv);
  expectFirstEngineSearch(2);

  element<HTMLButtonElement>("#live-position").click();
  expect(element("#search-kicker").textContent).toBe("最新値");
  expect(element<HTMLElement>("#black-search-source").hidden).toBe(true);
  expect(element("#black-search-source").textContent).toBe("");
  expect(element("#black-search dl").textContent).toContain("評価値cp 70");
  expect(element("#black-search p").textContent).toBe("pv 7i7h");
});

it("clears live search values when switching sides from a historical position", () => {
  const controller = reachWhiteHumanTurn();
  controller.resign();
  kifuRows()[0]!.click();
  expectFirstEngineSearch(1);

  element<HTMLInputElement>('input[name="human-seat"][value="black"]').click();

  expect(element("#search-kicker").textContent).toBe("最新値");
  expect(document.querySelector("#black-search")).toBeNull();
  expect(element<HTMLElement>("#white-search-source").hidden).toBe(true);
  expect(element("#white-search-source").textContent).toBe("");
  expect([...document.querySelectorAll("#white-search dd")].map((node) => node.textContent))
    .toEqual(["—", "—", "—", "—"]);
  expect(element("#white-search p").textContent).toBe("pv —");
});

it("keeps a submitted human move on the board until its position is confirmed", () => {
  const controller = startHumanGame();
  controller.receive("white", state("b"));
  controller.receive("white", "moves 6i6h");
  boardView.setPosition.mockClear();

  controller.submitHumanMove("6i6h");

  expect(controller.snapshot.moves).toEqual(["6i6h"]);
  expect(controller.snapshot.boardSnapshots).toHaveLength(0);
  expect(boardView.setPosition).not.toHaveBeenCalled();

  controller.receive("white", state("w"));

  expect(controller.snapshot.boardSnapshots).toHaveLength(1);
  expect(boardView.setPosition).toHaveBeenCalledExactlyOnceWith(
    `${INITIAL_BOARD_SFEN.split(" ")[0]} w`,
    "6i6h",
  );
});

it.each(["resign", "engineFailed"] as const)(
  "keeps an unconfirmed human move on the board after %s",
  (termination) => {
    const controller = startHumanGame();
    controller.receive("white", state("b"));
    controller.receive("white", "moves 6i6h");
    controller.submitHumanMove("6i6h");
    boardView.setPosition.mockClear();

    if (termination === "engineFailed") controller.engineFailed("エンジンが終了しました。");
    else controller.resign();

    expect(controller.snapshot.moves).toEqual(["6i6h"]);
    expect(controller.snapshot.boardSnapshots).toHaveLength(0);
    expect(controller.snapshot.terminationReason).toBeDefined();
    expect(boardView.setPosition).not.toHaveBeenCalled();
    expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  },
);

it.each(["black", "white"] as const)("shows each phase and the active seat when the human is %s", (humanSeat) => {
  if (humanSeat === "white") {
    element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
  }
  const controller = sessions.at(-1)!.controller;
  const engineSeat = humanSeat === "black" ? "white" : "black";
  expect(element("#status-heading").textContent).toBe("対局前");
  expectActivity();
  controller.engineStarted(engineSeat, 32, 1, RULES);
  expect(element("#status-heading").textContent).toBe("エンジン接続中");
  expectActivity();
  controller.receive(engineSeat, "id name Test Minase");
  controller.receive(engineSeat, "option name RuleSet type string default <empty>");
  controller.receive(engineSeat, "usiok");
  expect(element("#status-heading").textContent).toBe("開始可能");
  expect(element(`#${humanSeat}-engine-name`).textContent).toBe("あなた");
  expect(element(`#${engineSeat}-engine-name`).textContent).toBe("Test Minase");
  expectActivity();
  element<HTMLButtonElement>("#start-game").click();
  expect(element("#status-heading").textContent).toBe("対局準備中");
  expectActivity();
  controller.receive(engineSeat, "readyok");
  boardView.setPosition.mockClear();
  controller.receive(engineSeat, state("b"));
  expect(element("#status-heading").textContent).toBe("対局中");
  expectActivity("black", "局面確認中");
  expect(boardView.setPosition).not.toHaveBeenCalled();
  expect(element<HTMLElement>("#game-termination").hidden).toBe(true);
  controller.receive(engineSeat, state("b"));
  expectActivity("black", "局面確認中");
  controller.receive(engineSeat, "moves 6i6h");
  expectActivity("black", humanSeat === "black" ? "入力待ち" : "思考中");
  expect(element("#black-clock").textContent).toBe("");
  expect(element("#white-clock").textContent).toBe("");
  if (humanSeat === "black") controller.submitHumanMove("6i6h");
  else controller.receive(engineSeat, "bestmove 6i6h");
  expectActivity("white", "局面確認中");
  controller.receive(engineSeat, state("w"));
  controller.receive(engineSeat, "moves 6d6e");
  expectActivity("white", humanSeat === "white" ? "入力待ち" : "思考中");
});

it.each([
  ["win black mate", "先手勝ち", "mate"],
  ["win white royal-capture", "後手勝ち", "royal-capture"],
  ["draw repetition", "引き分け", "repetition"],
])("shows termination from %s and clears it on the next game", (status, result, reason) => {
  const controller = startHumanGame();
  controller.receive("white", state("b", status));
  expectTermination("対局終了", result, reason);
  controller.receive("white", "bestmove 6i6h");
  controller.receive("white", "readyok");
  expectTermination("対局終了", result, reason);
  element<HTMLButtonElement>("#start-game").click();
  expect(element("#status-heading").textContent).toBe("対局準備中");
  expect(element<HTMLElement>("#game-termination").hidden).toBe(true);
  expectActivity();
});

it("shows human resignation and clears it on the next game", () => {
  startHumanGame();
  resignGame();
  expectTermination("対局終了", "後手勝ち", "先手の投了");
  element<HTMLButtonElement>("#start-game").click();
  expect(element("#status-heading").textContent).toBe("対局準備中");
  expect(element<HTMLElement>("#game-termination").hidden).toBe(true);
  expectActivity();
});

it("shows a Worker error in the header and displays the reason play stopped", () => {
  const controller = startHumanGame();
  sessions.at(-1)!.handlers.connectionStateChanged("Worker の実行に失敗しました。", true);
  expect(element("#connection-state").textContent).toBe("Worker の実行に失敗しました。");
  expect(element("#connection-state").classList.contains("error")).toBe(true);
  expect(element("#status-heading").textContent).toBe("対局中");
  expectActivity("black", "局面確認中");
  expect(element<HTMLElement>("#game-termination").hidden).toBe(true);
  controller.engineFailed("エンジンが終了しました。");
  expectTermination("異常停止", "異常停止", "エンジンが終了しました。");
});

it("keeps the live turn on the card and disables human input while browsing, including after termination", () => {
  const controller = startHumanGame("white");
  controller.receive("black", state("b"));
  controller.receive("black", "moves 6i6h");
  controller.receive("black", "bestmove 6i6h");
  controller.receive("black", state("w"));
  controller.receive("black", "moves 6d6e");
  expect(boardView.setInput).toHaveBeenLastCalledWith(expect.objectContaining({ color: "white" }));
  element<HTMLButtonElement>("#previous-position").click();
  expect(element("#position-label").textContent).toBe(PAST_POSITION_LABEL);
  expect(element<HTMLElement>("#board-history").hidden).toBe(false);
  expect(element("#board-history span").textContent).toBe("過去局面を閲覧中です。");
  expect(element("#position-ply").textContent).toBe("0手目");
  expect(element("#status-heading").textContent).toBe("対局中");
  expectActivity("white", "入力待ち");
  expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  const live = element<HTMLButtonElement>("#live-position");
  expect(live.textContent).toBe("現在局面");
  live.click();
  expect(element("#position-label").textContent).toBe("現在局面");
  expect(element<HTMLElement>("#board-history").hidden).toBe(true);
  expect(element("#position-ply").textContent).toBe("1手目");
  expect(boardView.setInput).toHaveBeenLastCalledWith(expect.objectContaining({ color: "white" }));
  controller.resign();
  element<HTMLButtonElement>("#previous-position").click();
  expect(element("#position-label").textContent).toBe(PAST_POSITION_LABEL);
  expectTermination("対局終了", "先手勝ち", "後手の投了");
  expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  const returnLive = element<HTMLButtonElement>("#board-return-live");
  expect(returnLive.textContent).toBe("現在局面へ戻る");
  returnLive.click();
  expect(element("#position-label").textContent).toBe("現在局面");
  expect(element("#position-ply").textContent).toBe("1手目");
  expect(element<HTMLElement>("#board-history").hidden).toBe(true);
});

it("renders an idle controller snapshot as before the game", () => {
  const session = sessions[0]!;
  session.handlers.changed(session.controller.snapshot);
  expect(element("#status-heading").textContent).toBe("対局前");
  expect(element<HTMLElement>("#game-termination").hidden).toBe(true);
  expectActivity();
});

it("highlights position checks independently of the running clock", () => {
  const controller = startHumanGame("black", true);
  expectActivity("black", "局面確認中");
  expect(element("#black-clock").classList.contains("running")).toBe(false);
  controller.receive("white", state("b"));
  controller.receive("white", "moves 6i6h");
  expectActivity("black", "入力待ち");
  expect(element("#black-clock").classList.contains("running")).toBe(true);
  const before = element("#black-clock").textContent;
  vi.advanceTimersByTime(1_000);
  expect(element("#black-clock").textContent).not.toBe(before);
  controller.submitHumanMove("6i6h");
  expectActivity("white", "局面確認中");
  expect(element("#black-clock").classList.contains("running")).toBe(false);
  expect(element("#white-clock").classList.contains("running")).toBe(false);
});

it("copies the live heading and then the same termination shown on the card", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  const controller = startHumanGame();
  element<HTMLButtonElement>("#copy-game").click();
  await Promise.resolve();
  expect(writeText).toHaveBeenLastCalledWith(expect.stringContaining("結果: 対局中\n終局理由: 未確定"));
  controller.receive("white", state("b", "draw repetition"));
  element<HTMLButtonElement>("#copy-game").click();
  await Promise.resolve();
  expect(writeText).toHaveBeenLastCalledWith(expect.stringContaining("結果: 引き分け\n終局理由: repetition"));
  expect(element("#copy-status").textContent).toBe("対局情報をクリップボードへコピーしました。");
  Reflect.deleteProperty(navigator, "clipboard");
});


function selectEngine(name: string): void {
  const select = element<HTMLSelectElement>(".engine-select");
  select.value = name;
  select.dispatchEvent(new Event("change", { bubbles: true }));
}

function declareResources(controller: GameController, seat: Seat): void {
  controller.engineStarted(seat, 32, 1, RULES);
  controller.receive(seat, "id name Test Minase");
  controller.receive(seat, "option name RuleSet type string default <empty>");
  controller.receive(seat, "option name USI_Hash type spin default 16 min 1 max 32");
  controller.receive(seat, "option name MultiPV type spin default 1 min 1 max 35856");
  controller.receive(seat, "usiok");
}

function setInputs(seat: Seat, movetime: number, hash: number, multiPv: number): void {
  element<HTMLInputElement>(`#${seat}-movetime`).value = String(movetime);
  element<HTMLInputElement>(`#${seat}-usi-hash`).value = String(hash);
  element<HTMLInputElement>(`#${seat}-multipv`).value = String(multiPv);
}

function expectInputs(seat: Seat, movetime: number, hash: number, multiPv: number): void {
  expect(element<HTMLInputElement>(`#${seat}-movetime`).value).toBe(String(movetime));
  expect(element<HTMLInputElement>(`#${seat}-usi-hash`).value).toBe(String(hash));
  expect(element<HTMLInputElement>(`#${seat}-multipv`).value).toBe(String(multiPv));
}

it("starts with A型NNUE and offers both evaluations only on the AI seat", () => {
  expect(sessions[0]).toMatchObject({ seat: "white", evaluation: "nnue" });
  expect(Array.from(element<HTMLSelectElement>("#white-engine").options, (option) => option.value))
    .toEqual(["A型NNUE", "PST＋FM"]);
  expect(element<HTMLSelectElement>("#white-engine").value).toBe("A型NNUE");
  expect(document.querySelector("#black-engine")).toBeNull();
});

it("rejects an empty evaluation roster", () => {
  expect(() => mountHumanVsAiPage(document.createElement("div"), [], RULES)).toThrow();
  expect(sessions).toHaveLength(1);
});

it("recreates the Worker for a new evaluation and ignores selecting it again", () => {
  const previous = sessions[0]!;
  selectEngine("PST＋FM");
  expect(previous.close).toHaveBeenCalledOnce();
  expect(sessions).toHaveLength(2);
  expect(sessions[1]).toMatchObject({ seat: "white", evaluation: "pst" });
  selectEngine("PST＋FM");
  expect(sessions).toHaveLength(2);
  expect(boardView.toggleOrientation).not.toHaveBeenCalled();
});

it("moves the selected engine's inputs to the opposite AI seat when the human changes seats", () => {
  selectEngine("PST＋FM");
  const previous = sessions.at(-1)!;
  declareResources(previous.controller, "white");
  setInputs("white", 2400, 24, 3);
  expect(document.querySelector("#black-multipv")).toBeNull();
  element<HTMLInputElement>("#white-ponder").checked = true;
  element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
  expect(previous.close).toHaveBeenCalledOnce();
  const current = sessions.at(-1)!;
  expect(current).toMatchObject({ seat: "black", evaluation: "pst" });
  expect(element<HTMLSelectElement>("#black-engine").value).toBe("PST＋FM");
  expect(document.querySelector("#white-engine")).toBeNull();
  declareResources(current.controller, "black");
  expectInputs("black", 2400, 24, 3);
  expect(document.querySelector("#black-threads")).toBeNull();
  expect(element<HTMLInputElement>("#black-ponder").checked).toBe(true);
  expect(boardView.toggleOrientation).toHaveBeenCalledOnce();
});

it("shows ranked PVs with their scores and keeps the first score in the search summary", () => {
  const session = sessions[0]!;
  declareResources(session.controller, "white");
  element<HTMLInputElement>("#white-multipv").value = "3";
  element<HTMLButtonElement>("#start-game").click();
  expect(session.sent).toContainEqual({ seat: "white", line: "setoption name MultiPV value 3" });
  session.handlers.searchInfo("white", { multipv: 1, score: "cp 39", pv: "6d6e" });
  expect(element("#white-search p").textContent).toBe("pv 6d6e");
  session.handlers.searchInfo("white", { multipv: 3, pv: "8d8e" });
  session.handlers.searchInfo("white", { multipv: 2, score: "cp 36", pv: "7d7e" });
  const rows = [...document.querySelectorAll<HTMLLIElement>("#white-search ol li")];
  expect(rows.map((row) => [row.value, row.textContent?.split(/\s+/)])).toEqual([
    [1, ["cp", "39", "6d6e"]], [2, ["cp", "36", "7d7e"]], [3, ["—", "8d8e"]],
  ]);
  expect(element("#white-search dl").textContent).toContain("評価値cp 39");
});

it("remembers distinct engine inputs across reconnects, including changes before handshake", () => {
  declareResources(sessions[0]!.controller, "white");
  setInputs("white", 2300, 12, 2);
  selectEngine("PST＋FM");
  declareResources(sessions.at(-1)!.controller, "white");
  setInputs("white", 4100, 32, 4);
  selectEngine("A型NNUE");
  const interrupted = sessions.at(-1)!;
  selectEngine("PST＋FM");
  declareResources(sessions.at(-1)!.controller, "white");
  expectInputs("white", 4100, 32, 4);
  declareResources(interrupted.controller, "white");
  expectInputs("white", 4100, 32, 4);
  selectEngine("A型NNUE");
  declareResources(sessions.at(-1)!.controller, "white");
  expectInputs("white", 2300, 12, 2);
});

it("preserves movetime inputs from clock mode while resetting the time mode on reconnect", () => {
  declareResources(sessions[0]!.controller, "white");
  setInputs("white", 3700, 28, 2);
  element<HTMLInputElement>('input[name="timeMode"][value="clock"]').click();
  element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
  declareResources(sessions.at(-1)!.controller, "black");
  expectInputs("black", 3700, 28, 2);
  expect(element<HTMLInputElement>('input[name="timeMode"][value="movetime"]').checked).toBe(true);
});

const CUSTOM_BOARD = "11k/12/12/12/12/12/12/12/12/12/12/K10G";
const CUSTOM_START = `${CUSTOM_BOARD} b - 41 1l`;
const NEXT_START = "10k1/12/12/12/12/12/12/12/12/12/12/K10G w - 62";
const AFTER_GOLD = "11k/12/12/12/12/12/12/12/12/12/12/K9G1";
const LOADED_COMMAND = `position sfen ${CUSTOM_START} moves 1l2l 1a2a`;
const LOADED_FINAL = "10k1/12/12/12/12/12/12/12/12/12/12/K9G1";
const LOADED_BOARDS = [`${AFTER_GOLD} w`, `${LOADED_FINAL} b`];
const PLAYED_BOARD = "10k1/12/12/12/12/12/12/12/12/12/12/K8G2";
const NEXT_COMMAND = `position sfen ${NEXT_START} moves 2a2b`;
const NEXT_BOARD = "12/10k1/12/12/12/12/12/12/12/12/12/K10G b";

function typeStartPosition(sfen: string): void {
  const source = element<HTMLTextAreaElement>("#position-editor-source");
  source.value = sfen;
  source.dispatchEvent(new Event("input", { bubbles: true }));
}

function applyStartPosition(sfen: string): void {
  openPositionEditor();
  typeStartPosition(sfen);
  element<HTMLButtonElement>("#position-editor-apply").click();
}

async function applyLoadedPosition(
  command = LOADED_COMMAND, sfen = `${LOADED_FINAL} b - 43 -`, boards: readonly string[] = LOADED_BOARDS,
  canonicalMoves: readonly string[] = command.split(" moves ")[1].split(" "),
): Promise<void> {
  vi.mocked(fetchPositionPreview).mockResolvedValueOnce({ sfen, boards, canonicalMoves });
  openPositionEditor();
  typeStartPosition(command);
  await vi.advanceTimersByTimeAsync(0);
  const apply = element<HTMLButtonElement>("#position-editor-apply");
  expect(apply.disabled).toBe(false);
  apply.click();
}

function kifuRows(): HTMLButtonElement[] {
  return [...document.querySelectorAll<HTMLButtonElement>("#kifu-list button")];
}

function expectKifuMoves(...moves: string[]): void {
  expect(kifuRows().map((row) => row.querySelector("code")?.textContent)).toEqual(moves);
}

it("keeps the draft and settings lock through a Worker failure and disables editing during play", () => {
  click("#open-settings");
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(true);
  expect(element("#edit-start-position").textContent).toBe("盤面で編集する");
  const edit = element<HTMLButtonElement>("#edit-start-position");
  const session = sessions[0]!;
  edit.click();
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(false);
  expect(element<HTMLElement>("#position-editor-slot").hidden).toBe(false);
  expect(element<HTMLElement>("#black-seat").hidden).toBe(true);
  expect(element<HTMLElement>("#white-seat").hidden).toBe(true);
  typeStartPosition(CUSTOM_START);
  declare(session.controller, "white", RULES);
  for (const control of ["#edit-start-position", "[data-rule-preset]", "#white-engine", "#start-game", 'input[name="human-seat"]']) {
    expect(element(control).matches(":disabled")).toBe(true);
  }
  session.controller.engineFailed("エンジンが終了しました。");
  expect(element<HTMLButtonElement>("#start-game").disabled).toBe(true);
  expect(element<HTMLSelectElement>("#white-engine").disabled).toBe(true);
  expect(element<HTMLInputElement>('input[name="human-seat"]').disabled).toBe(true);
  expect(element<HTMLTextAreaElement>("#position-editor-source").value).toBe(CUSTOM_START);
  element<HTMLButtonElement>("#position-editor-apply").click();
  expect(document.activeElement).toBe(element("#open-settings"));
  expect(element<HTMLElement>("#black-seat").hidden).toBe(false);
  expect(element<HTMLElement>("#white-seat").hidden).toBe(false);
  expect(element("#start-position-summary").textContent).toBe(CUSTOM_START);
  expect(element<HTMLElement>("#game-board-stage").hidden).toBe(false);
  expect(element("#position-label").textContent).toBe("現在局面");
  expect(element<HTMLSelectElement>("#white-engine").disabled).toBe(false);
  expect(element<HTMLInputElement>('input[name="human-seat"]').disabled).toBe(false);

  selectEngine("PST＋FM");
  const { controller } = sessions.at(-1)!;
  declare(controller, "white", RULES);
  element<HTMLButtonElement>("#start-game").click();
  expect(element("#edit-start-position").matches(":disabled")).toBe(true);
  controller.receive("white", "readyok");
  controller.receive("white", state("b", "ongoing", CUSTOM_BOARD));
  expect(controller.snapshot.phase).toBe("playing");
  expect(element("#edit-start-position").matches(":disabled")).toBe(true);
});

it("keeps the start position through restart, engine reselection, and a human seat switch", () => {
  const session = sessions[0]!;
  declare(session.controller, "white", RULES);
  applyStartPosition(NEXT_START);
  expect(element("#start-position-summary").textContent).toBe(NEXT_START);
  expect(boardView.setPosition).toHaveBeenLastCalledWith(NEXT_START, undefined);
  const startGame = vi.spyOn(session.controller, "startGame");
  const start = element<HTMLButtonElement>("#start-game");
  const nextBoard = NEXT_START.split(" ")[0];
  boardView.setPosition.mockClear();
  start.click();
  expect(startGame).toHaveBeenLastCalledWith(
    expect.objectContaining({ startPosition: { baseSfen: NEXT_START, moves: [] } }),
    NEXT_START.split(" ", 2).join(" "),
  );
  expect(boardView.setPosition).toHaveBeenLastCalledWith(NEXT_START, undefined);
  session.controller.receive("white", "readyok");
  session.controller.receive("white", state("w", "ongoing", nextBoard));
  resignGame();
  start.click();
  expect(startGame).toHaveBeenCalledTimes(2);
  expect(startGame).toHaveBeenLastCalledWith(
    expect.objectContaining({ startPosition: { baseSfen: NEXT_START, moves: [] } }),
    NEXT_START.split(" ", 2).join(" "),
  );
  session.controller.receive("white", "readyok");
  session.controller.receive("white", "readyok");
  session.controller.receive("white", state("w", "ongoing", nextBoard));
  resignGame();

  selectEngine("PST＋FM");
  expect(element("#start-position-summary").textContent).toBe(NEXT_START);
  expect(boardView.setPosition).toHaveBeenLastCalledWith(NEXT_START, undefined);
  element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
  expect(element("#start-position-summary").textContent).toBe(NEXT_START);
  expect(boardView.setPosition).toHaveBeenLastCalledWith(NEXT_START, undefined);
  openPositionEditor();
  const editorStage = element(".position-editor-stage");
  expect(editorStage.nextElementSibling?.getAttribute("aria-label")).toBe("後手の駒箱");
  expect(editorStage.previousElementSibling?.getAttribute("aria-label")).toBe("先手の駒箱");
  expect(element("#position-editor-board").classList.contains("orientation-gote")).toBe(true);
  element<HTMLButtonElement>("#flip-board").click();
  expect(editorStage.nextElementSibling?.getAttribute("aria-label")).toBe("先手の駒箱");
  expect(element("#position-editor-board").classList.contains("orientation-sente")).toBe(true);
  expect(element<HTMLTextAreaElement>("#position-editor-source").value).toBe(NEXT_START);
  element<HTMLButtonElement>("#position-editor-cancel").click();
  const replacement = sessions.at(-1)!;
  declare(replacement.controller, "black", RULES);
  element<HTMLButtonElement>("#start-game").click();
  replacement.controller.receive("black", "readyok");
  expect(replacement.sent).toContainEqual({ seat: "black", line: `position sfen ${NEXT_START}` });
});

it("applies a new loaded kifu without leaking the previous game or duplicating its copied moves", async () => {
  const { controller, handlers, sent } = sessions[0]!;
  declare(controller, "white", RULES);
  await applyLoadedPosition();
  element<HTMLButtonElement>("#start-game").click();
  controller.receive("white", "readyok");
  controller.receive("white", state("b", "ongoing", LOADED_FINAL));
  controller.receive("white", state("b", "ongoing", LOADED_FINAL));
  controller.receive("white", "moves 2l3l");
  const boardHandlers = vi.mocked(createBoardView).mock.lastCall?.[4];
  if (boardHandlers === undefined) throw new Error("Missing human board handlers");
  boardHandlers.onMove("2l", "3l", false);
  await Promise.resolve();
  expect(sent).toContainEqual({ seat: "white", line: `${LOADED_COMMAND} 2l3l` });
  controller.receive("white", state("w", "ongoing", PLAYED_BOARD));
  expectKifuMoves("1l2l", "1a2a", "2l3l");
  expect(element("#position-ply").textContent).toBe("3手目");
  expect(boardView.setPosition).toHaveBeenLastCalledWith(`${PLAYED_BOARD} w`, "2l3l");
  controller.receive("white", "moves 2a3a");
  controller.receive("white", "info score cp 75");
  controller.receive("white", "bestmove 2a3a");
  controller.receive("white", state("b", "draw repetition", "9k2/12/12/12/12/12/12/12/12/12/12/K8G2"));
  expectKifuMoves("1l2l", "1a2a", "2l3l", "2a3a");
  expect(renderGraph).toHaveBeenLastCalledWith([undefined, "cp 75"], expect.objectContaining({ initialBoardSfen: CUSTOM_START }));
  const finished = controller.snapshot;

  const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  try {
    element<HTMLButtonElement>("#copy-game").click();
    await Promise.resolve();
    const copied = writeText.mock.lastCall?.[0];
    expect(copied?.split("\n").at(-1)).toBe(`position sfen ${CUSTOM_START} moves 1l2l 1a2a 2l3l 2a3a`);
    kifuRows()[3]!.click();
    expect(element("#search-kicker").textContent).toBe("4手目の局面");
    expect(element("#white-search-source").textContent).toBe("4手目の探索");
    await applyLoadedPosition(NEXT_COMMAND, `${NEXT_BOARD} - 63 -`, [NEXT_BOARD]);
    expect(element("#start-position-summary").textContent).toBe(NEXT_COMMAND);
    expectKifuMoves("2a2b");
    expect(element("#position-ply").textContent).toBe("1手目");
    expect(boardView.setPosition).toHaveBeenLastCalledWith(NEXT_BOARD, "2a2b");
    expect(renderGraph).toHaveBeenLastCalledWith([], expect.objectContaining({ initialBoardSfen: NEXT_START }));
    expectTermination("対局終了", "引き分け", "repetition");
    expect(element("#search-kicker").textContent).toBe("最新値");
    expect(element<HTMLElement>("#white-search-source").hidden).toBe(true);
    expect(element("#white-search dl").textContent).toContain("評価値cp 75");

    boardView.setPosition.mockClear();
    handlers.changed(finished);
    expect(boardView.setPosition).not.toHaveBeenCalled();
    expectKifuMoves("2a2b");
    expect(renderGraph).toHaveBeenLastCalledWith([], expect.objectContaining({ initialBoardSfen: NEXT_START, viewedPly: null }));
    kifuRows()[0]!.click();
    expect(boardView.setPosition).toHaveBeenLastCalledWith(NEXT_BOARD, "2a2b");
    expect(element("#position-label").textContent).toBe(PAST_POSITION_LABEL);
    expectKifuMoves("2a2b");
    expect(renderGraph).toHaveBeenLastCalledWith([], expect.objectContaining({ initialBoardSfen: NEXT_START, viewedPly: 1 }));
    expect(element("#search-kicker").textContent).toBe("1手目の局面");
    expect(element<HTMLElement>("#white-search-source").hidden).toBe(true);
    expect(element("#white-search-source").textContent).toBe("");
    expect(element("#white-search p").textContent).toBe("pv —");
    expectTermination("対局終了", "引き分け", "repetition");
    element<HTMLButtonElement>("#copy-game").click();
    await Promise.resolve();
    expect(writeText).toHaveBeenCalledTimes(2);
    expect(writeText).toHaveBeenLastCalledWith(copied);
  } finally {
    Reflect.deleteProperty(navigator, "clipboard");
  }
});

it("shows the applied loaded moves immediately and starts from the matched preview, not the selected past ply", async () => {
  const { controller, sent } = sessions[0]!;
  declare(controller, "white", RULES);
  await applyLoadedPosition();
  expectKifuMoves("1l2l", "1a2a");
  expect(element("#move-count").textContent).toBe("2手");
  expect(element("#position-ply").textContent).toBe("2手目");
  expect(boardView.setPosition).toHaveBeenLastCalledWith(LOADED_BOARDS[1], "1a2a");
  expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  kifuRows()[0]!.click();
  expect(boardView.setPosition).toHaveBeenLastCalledWith(LOADED_BOARDS[0], "1l2l");

  const startGame = vi.spyOn(controller, "startGame");
  element<HTMLButtonElement>("#start-game").click();
  expect(startGame).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ startPosition: { baseSfen: CUSTOM_START, moves: ["1l2l", "1a2a"] } }),
    LOADED_BOARDS[1],
  );
  expect(boardView.setPosition).toHaveBeenLastCalledWith(LOADED_BOARDS[1], "1a2a");
  expect(element("#position-label").textContent).toBe("現在局面");
  kifuRows()[0]!.click();
  boardView.setPosition.mockClear();
  controller.receive("white", "readyok");
  expect(controller.snapshot.phase).toBe("starting");
  expect(element("#position-ply").textContent).toBe("1手目");
  expect(boardView.setPosition).not.toHaveBeenCalled();
  expect(sent).toContainEqual({ seat: "white", line: LOADED_COMMAND });
  controller.receive("white", state("b", "ongoing", LOADED_FINAL));
  expect(controller.snapshot.phase).toBe("playing");
  controller.receive("white", state("b", "ongoing", LOADED_FINAL));
  controller.receive("white", "moves 2l3l");
  expect(controller.snapshot.turnActivity).toBe("awaiting-human-move");
  expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  element<HTMLButtonElement>("#live-position").click();
  expect(boardView.setInput).toHaveBeenLastCalledWith({ color: "black", dests: new Map([["2l", ["3l"]]]) });
  kifuRows()[0]!.click();
  expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  element<HTMLButtonElement>("#live-position").click();
  expect(boardView.setInput).toHaveBeenLastCalledWith({ color: "black", dests: new Map([["2l", ["3l"]]]) });

  boardView.setPosition.mockClear();
  controller.submitHumanMove("2l3l");
  expect(boardView.setPosition).not.toHaveBeenCalled();
  expect(element("#move-count").textContent).toBe("3手");
  expectKifuMoves("1l2l", "1a2a", "2l3l");
  expect(kifuRows()[2]!.disabled).toBe(true);
  expect(element("#position-ply").textContent).toBe("2手目");
  kifuRows()[0]!.click();
  element<HTMLButtonElement>("#live-position").click();
  expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  expect(element("#position-ply").textContent).toBe("2手目");
  controller.receive("white", state("w", "ongoing", PLAYED_BOARD));
  expect(boardView.setPosition).toHaveBeenLastCalledWith(`${PLAYED_BOARD} w`, "2l3l");
  expect(kifuRows()[2]!.disabled).toBe(false);
  expect(element("#position-ply").textContent).toBe("3手目");
});

it("preserves the hidden board on editor cancel and keeps loaded rows after rejection, engine reselection and seat change", async () => {
  const { controller } = sessions[0]!;
  declare(controller, "white", RULES);
  await applyLoadedPosition();
  openPositionEditor();
  kifuRows()[0]!.click();
  expect(boardView.setPosition).toHaveBeenLastCalledWith(LOADED_BOARDS[0], "1l2l");
  boardView.setPosition.mockClear();
  element<HTMLButtonElement>("#position-editor-cancel").click();
  expect(boardView.setPosition).not.toHaveBeenCalled();
  expect(element("#position-ply").textContent).toBe("1手目");
  expect(element("#position-label").textContent).toBe(PAST_POSITION_LABEL);
  expect(element("[data-rule-preset]").matches(":disabled")).toBe(false);
  expect(document.activeElement).toBe(element("#open-settings"));

  element<HTMLButtonElement>("#start-game").click();
  controller.receive("white", "readyok");
  controller.receive("white", "info string error: cannot apply start position");
  expect(controller.snapshot.outcome?.kind).toBe("cancelled");
  expectKifuMoves("1l2l", "1a2a");
  expect(boardView.setPosition).toHaveBeenLastCalledWith(LOADED_BOARDS[1], "1a2a");
  kifuRows()[0]!.click();
  selectEngine("PST＋FM");
  expectKifuMoves("1l2l", "1a2a");
  expect(element("#position-ply").textContent).toBe("2手目");
  kifuRows()[0]!.click();
  element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
  expectKifuMoves("1l2l", "1a2a");
  expect(element("#position-ply").textContent).toBe("2手目");
  expect(boardView.setPosition).toHaveBeenLastCalledWith(LOADED_BOARDS[1], "1a2a");
});

it("opens details beside the outer form and keeps edits when closed", () => {
  const controller = sessions[0]!.controller;
  declareResources(controller, "white");
  const form = element<HTMLFormElement>("#settings-form");
  const dialog = element<HTMLDialogElement>("#settings-dialog");
  expect(form.noValidate).toBe(true);
  expect(dialog.parentElement).toBe(form.parentElement);
  expect(dialog.open).toBe(false);
  click("#open-settings");
  expect(dialog.open).toBe(true);
  expect(element<HTMLInputElement>("#white-movetime").form).toBeNull();
  expect([...dialog.querySelectorAll(":scope > fieldset > legend")].map((node) => node.textContent))
    .toEqual(["時間方式", "対局規則", "開始局面", "AIエンジン詳細"]);
  fill("#white-movetime", "25");
  click('[data-rule-preset="hachu"]');
  click("#close-settings");
  expect(dialog.open).toBe(false);
  expect(controller.snapshot.phase).toBe("ready");
  click("#open-settings");
  expect(element<HTMLInputElement>("#white-movetime").value).toBe("25");
  expect(element('[data-rule-preset="hachu"]').getAttribute("aria-pressed")).toBe("true");
  click("#close-settings");
  click("#start-game");
  expect(controller.snapshot.phase).toBe("starting");
});

it.each([
  ["#white-usi-hash", "33", "#white-usi-hash-error", "後手のUSI_Hashは32 MiB以下で入力してください。"],
  ["#white-movetime", "0", "#white-movetime-error", "後手のmovetimeは正の整数で入力してください。"],
])("reopens details and announces the validation error for %s", (input, value, field, message) => {
  const controller = sessions[0]!.controller;
  declareResources(controller, "white");
  click("#open-settings");
  fill(input, value);
  click("#close-settings");
  click("#start-game");
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(true);
  expect(element(field).textContent).toBe(message);
  expect(element("#settings-status").textContent).toBe(message);
  expect(element("#settings-status").classList.contains("error")).toBe(true);
  expect(controller.snapshot.phase).toBe("ready");
});

it("preserves the open details and a custom rule choice during evaluation changes", () => {
  const controller = sessions[0]!.controller;
  declareResources(controller, "white");
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  click('[data-rule-tab="promotion"]');
  const modifier = '[data-rule-modifier="go-between-last-rank-rescue"]';
  const custom = "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+go-between-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only";
  element<HTMLInputElement>(modifier).click();
  selectEngine("PST＋FM");
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(true);
  expect(element("[data-rule-canonical-output]").textContent).toBe(custom);
  const next = sessions.at(-1)!;
  declareResources(next.controller, "white");
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(true);
  expect(element("[data-rule-canonical-output]").textContent).toBe(custom);
  expect(element<HTMLInputElement>(modifier).checked).toBe(true);
  click("#close-settings");
  click("#start-game");
  expect(next.sent).toContainEqual({ seat: "white", line: `setoption name RuleSet value ${custom}` });
});

it("restores all three raw clock inputs and the open dialog across an evaluation reconnect", () => {
  const previous = sessions[0]!;
  declareResources(previous.controller, "white");
  click('[data-quick-time="clock"]');
  click("#open-settings");
  fill("#main-minutes", "04");
  fill("#main-seconds", "");
  fill("#byoyomi-seconds", "15");

  selectEngine("PST＋FM");
  expect(previous.close).toHaveBeenCalledOnce();
  expect(sessions).toHaveLength(2);
  const next = sessions[1]!;
  expect(next.evaluation).toBe("pst");
  const clockValues = () => ["#main-minutes", "#main-seconds", "#byoyomi-seconds"]
    .map((selector) => element<HTMLInputElement>(selector).value);
  expect(clockValues()).toEqual(["04", "", "15"]);
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(true);

  declareResources(next.controller, "white");
  expect(next.controller.snapshot.phase).toBe("ready");
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(true);
  click('input[name="timeMode"][value="clock"]');
  expect(clockValues()).toEqual(["04", "", "15"]);
});

function selectedQuickTimes() {
  return [...document.querySelectorAll<HTMLButtonElement>('[data-quick-time][aria-pressed="true"]')]
    .map((button) => button.dataset.quickTime);
}

it.each([
  { source: "manual input", value: "725", pressed: [] },
  { source: "a quick-time button", value: "500", pressed: ["500"] },
])("preserves fixed thinking time set by $source before the Worker is ready", ({ source, value, pressed }) => {
  const { controller } = sessions[0]!;
  const movetime = element<HTMLInputElement>("#white-movetime");
  const summary = element("#settings-summary");
  expect(summary.textContent).toBe("1000ms · JCSA標準 · 初期局面");
  if (source === "manual input") {
    click("#open-settings");
    fill("#white-movetime", value);
    click("#close-settings");
  } else {
    click(`[data-quick-time="${value}"]`);
  }
  expect(movetime.value).toBe(value);
  expect(summary.textContent).toBe(`${value}ms · JCSA標準 · 初期局面`);
  expect(selectedQuickTimes()).toEqual(pressed);

  declareResources(controller, "white");
  expect(controller.snapshot.phase).toBe("ready");
  expect(movetime.value).toBe(value);
  expect(summary.textContent).toBe(`${value}ms · JCSA標準 · 初期局面`);
  expect(selectedQuickTimes()).toEqual(pressed);
});

it("keeps clock mode selected when the Worker becomes ready", () => {
  const { controller } = sessions[0]!;
  click('[data-quick-time="clock"]');
  click("#open-settings");
  fill("#main-minutes", "2");
  click("#close-settings");

  declareResources(controller, "white");
  expect(controller.snapshot.phase).toBe("ready");
  expect(element<HTMLInputElement>('input[name="timeMode"][value="clock"]').checked).toBe(true);
  expect(selectedQuickTimes()).toEqual(["clock"]);
  expect(element("#settings-summary").textContent).toBe("持ち時間制 120秒 / 秒読み 10秒 · JCSA標準 · 初期局面");
});

it("synchronizes quick thinking times and reports the actual custom time on the summary", () => {
  declareResources(sessions[0]!.controller, "white");
  expect(selectedQuickTimes()).toEqual(["1000"]);
  const dialog = element<HTMLDialogElement>("#settings-dialog");
  for (const time of [500, 1000, 3000]) {
    click(`[data-quick-time="${time}"]`);
    expect(selectedQuickTimes()).toEqual([String(time)]);
    expect(element("#settings-summary").textContent).toContain(`${time}ms`);
    expect(element<HTMLInputElement>("#white-movetime").valueAsNumber).toBe(time);
    expect(dialog.open).toBe(false);
  }
  click('[data-quick-time="clock"]');
  expect(selectedQuickTimes()).toEqual(["clock"]);
  expect(dialog.open).toBe(false);
  expect(element("#settings-summary").textContent).toContain("持ち時間制 300秒 / 秒読み 10秒");
  click("#open-settings");
  fill("#main-minutes", "2");
  fill("#byoyomi-seconds", "3");
  click("#close-settings");
  click('[data-quick-time="500"]');
  click('[data-quick-time="clock"]');
  expect(dialog.open).toBe(false);
  expect(element("#settings-summary").textContent).toContain("持ち時間制 120秒 / 秒読み 3秒");
  click("#open-settings");
  element<HTMLInputElement>('input[name="timeMode"][value="movetime"]').click();
  fill("#white-movetime", "25");
  click("#close-settings");
  expect(selectedQuickTimes()).toEqual([]);
  expect(element("#settings-summary").textContent).toContain("25ms");
});

it("keeps details and rule tabs available for inspection during a game", () => {
  const controller = sessions[0]!.controller;
  declareResources(controller, "white");
  click("#start-game");
  click("#open-settings");
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(true);
  for (const input of document.querySelectorAll('[data-quick-time], [name="human-seat"], #settings-dialog input, #settings-dialog select, [data-rule-preset], #edit-start-position')) {
    expect(input.matches(":disabled")).toBe(true);
  }
  click(".rules-canonical > summary");
  expect(element<HTMLDetailsElement>(".rules-canonical").open).toBe(true);
  click('[data-rule-tab="exhaustion"]');
  expect(element<HTMLElement>('[data-rule-panel="exhaustion"]').hidden).toBe(false);
  click("#close-settings");
  expect(element<HTMLDialogElement>("#settings-dialog").open).toBe(false);
});

it("does not end a game when resignation confirmation is cancelled", () => {
  const controller = startHumanGame();
  click("#resign-game");
  expect(element<HTMLDialogElement>("#confirm-dialog").open).toBe(true);
  expect(controller.snapshot.phase).toBe("playing");
  click("#confirm-cancel");
  expect(element<HTMLDialogElement>("#confirm-dialog").open).toBe(false);
  expect(controller.snapshot.phase).toBe("playing");
});

it.each(["finish", "failure"])("automatically closes pending confirmation on %s", (event) => {
  const controller = startHumanGame();
  click("#resign-game");
  const dialog = element<HTMLDialogElement>("#confirm-dialog");
  expect(dialog.open).toBe(true);
  if (event === "finish") controller.receive("white", state("b", "draw repetition"));
  else controller.engineFailed("エンジンが終了しました。");
  expect(dialog.open).toBe(false);
  const terminalSnapshot = controller.snapshot;
  click("#confirm-accept");
  expect(controller.snapshot).toEqual(terminalSnapshot);
});

it("shows three tabs and resizes the graph when Moves & Analysis becomes visible", () => {
  expect([...document.querySelectorAll(".game-tabs > .tab-list > [role=tab]")].map((node) => node.textContent))
    .toEqual(["対局", "棋譜・解析", "ログ"]);
  const kifu = element<HTMLElement>("#kifu-slot");
  expect([...kifu.children]).toEqual([element(".kifu-card"), element("#search-slot"), element(".eval-card")]);
  expect(element("#tab-settings").getAttribute("aria-selected")).toBe("true");
  expect(element<HTMLElement>("#settings-slot").hidden).toBe(false);
  expect(kifu.hidden).toBe(true);
  expect(element<HTMLElement>("#log-slot").hidden).toBe(true);
  expect(resizeGraph).not.toHaveBeenCalled();

  resizeGraph.mockImplementation(() => { expect(kifu.hidden).toBe(false); });
  const controller = startHumanGame();
  expect(element("#tab-kifu").getAttribute("aria-selected")).toBe("true");
  expect(element<HTMLElement>("#settings-slot").hidden).toBe(true);
  expect(kifu.hidden).toBe(false);
  expect(resizeGraph).toHaveBeenCalledOnce();

  controller.receive("white", state("b", "draw repetition"));
  expect(element("#tab-kifu").getAttribute("aria-selected")).toBe("true");
  expect(kifu.hidden).toBe(false);

  click("#tab-log");
  click("#tab-settings");
  expect(element<HTMLElement>("#settings-slot").hidden).toBe(false);
  click("#start-game");
  expect(element("#tab-log").getAttribute("aria-selected")).toBe("true");
  expect(kifu.hidden).toBe(true);
  expect(element<HTMLElement>("#log-slot").hidden).toBe(false);
  expect(resizeGraph).toHaveBeenCalledOnce();
  click("#tab-kifu");
  expect(kifu.hidden).toBe(false);
  expect(resizeGraph).toHaveBeenCalledTimes(2);
  resizeGraph.mockReset();
});

it("scrolls to a move confirmed while Moves & Analysis is hidden when the tab opens", () => {
  const kifu = element<HTMLElement>("#kifu-slot");
  const list = element<HTMLDivElement>("#kifu-list");
  Object.defineProperty(list, "clientHeight", { get: () => kifu.hidden ? 0 : 100 });
  click("#tab-log");
  click("#tab-settings");
  const controller = startHumanGame();
  controller.receive("white", state("b"));
  controller.receive("white", "moves 6i6h");
  controller.submitHumanMove("6i6h");
  controller.receive("white", state("w"));
  expect(kifu.hidden).toBe(true);
  expect(list.scrollTop).toBe(0);

  const move = element<HTMLButtonElement>("#kifu-list button");
  vi.spyOn(move, "getBoundingClientRect").mockImplementation(() =>
    new DOMRect(0, 110 - list.scrollTop, 80, 20));
  click("#tab-kifu");
  expect(kifu.hidden).toBe(false);
  expect(move.getBoundingClientRect().bottom).toBeLessThanOrEqual(list.clientHeight);
});

it("returns to game controls and focuses detailed settings when leaving the position editor from another tab", () => {
  declare(sessions[0]!.controller, "white", RULES);
  openPositionEditor();
  click("#tab-kifu");
  expect(element<HTMLElement>("#settings-slot").hidden).toBe(true);
  click("#position-editor-cancel");
  expect(element("#tab-settings").getAttribute("aria-selected")).toBe("true");
  expect(element<HTMLElement>("#settings-slot").hidden).toBe(false);
  expect(document.activeElement).toBe(element("#open-settings"));
});

it("keeps both seat bars beside the board and reverses them on a board flip", () => {
  const board = element("#game-board-stage");
  expect(board.previousElementSibling?.id).toBe("white-seat");
  expect(board.nextElementSibling?.id).toBe("black-seat");
  click("#flip-board");
  expect(board.previousElementSibling?.id).toBe("black-seat");
  expect(board.nextElementSibling?.id).toBe("white-seat");
});

it.each([
  ["8h9h8i 8h9h", "2段階目を選べます。同じ升を再クリックすると1段階で確定し、候補以外の升で取り消します。"],
  ["8h9h8i", "2段階目を選んでください。同じ升の再クリックまたは候補以外の升で取り消します。"],
])("shows second-step guidance on the live board for %s", async (moves, message) => {
  const controller = startHumanGame();
  controller.receive("white", state("b"));
  controller.receive("white", `moves ${moves}`);
  const handlers = vi.mocked(createBoardView).mock.lastCall?.[4];
  if (handlers === undefined) throw new Error("Missing human board handlers");
  const banner = element<HTMLElement>("#board-second-step");
  expect(banner.hidden).toBe(true);
  handlers.onMove("8h", "9h", false);
  await Promise.resolve();
  expect(banner.hidden).toBe(false);
  expect(banner.textContent).toBe(message);
  resignGame();
  expect(banner.hidden).toBe(true);
});

function commitNumber(selector: string, value: string): void {
  fill(selector, value);
  element(selector).dispatchEvent(new Event("change", { bubbles: true }));
}

function finishHumanGame(board = INITIAL_BOARD_SFEN.split(" ")[0]): void {
  const { controller } = sessions[0]!;
  if (controller.snapshot.phase === "idle") declareResources(controller, "white");
  click("#tab-settings");
  click("#start-game");
  controller.receive("white", "readyok");
  controller.receive("white", state("b", "ongoing", board));
  controller.receive("white", state("b", "draw repetition", board));
  controller.receive("white", "readyok");
}

it("toggles position analysis after a game and applies MultiPV and hash changes through the ready barriers", () => {
  const { controller, sent } = sessions[0]!;
  const toggle = element<HTMLButtonElement>("#analysis-toggle");
  const columns = element<HTMLElement>(".search-columns");
  expect(toggle.hidden).toBe(true);
  expect(toggle.disabled).toBe(true);
  declareResources(controller, "white");
  click("#tab-kifu");
  expect(toggle.hidden).toBe(true);
  expect(toggle.disabled).toBe(true);
  finishHumanGame();
  expect(toggle.hidden).toBe(false);
  expect(toggle.disabled).toBe(false);
  click("#analysis-toggle");
  expect(toggle.getAttribute("aria-pressed")).toBe("true");
  expect(columns.hidden).toBe(true);
  expect(sent.slice(-2).map(({ line }) => line)).toEqual(["setoption name MultiPV value 3", "isready"]);
  controller.receive("white", "readyok");
  controller.receive("white", state("b"));
  controller.receive("white", "info depth 1 score cp 42 pv 6i6h");
  expect(element(".analysis-pv-list").textContent).toContain("6i6h");

  commitNumber("#analysis-multipv", "25");
  expect(sent.slice(-2).map(({ line }) => line)).toEqual(["gameover", "isready"]);
  expect(element<HTMLElement>("#analysis-results").hidden).toBe(true);
  controller.receive("white", "readyok");
  expect(sent.slice(-2).map(({ line }) => line)).toEqual(["setoption name MultiPV value 25", "isready"]);
  controller.receive("white", "readyok");
  controller.receive("white", state("b"));

  click("#tab-settings");
  click("#open-settings");
  commitNumber("#white-usi-hash", "24");
  expect(sent.slice(-2).map(({ line }) => line)).toEqual(["gameover", "isready"]);
  controller.receive("white", "readyok");
  expect(sent.slice(-3).map(({ line }) => line)).toEqual([
    "setoption name USI_Hash value 24", "setoption name MultiPV value 25", "isready",
  ]);
  controller.receive("white", "readyok");
  controller.receive("white", state("b"));
  expect(sent.at(-1)?.line).toBe("go infinite");
  click("#close-settings");
  click("#tab-kifu");
  click("#analysis-toggle");
  expect(toggle.getAttribute("aria-pressed")).toBe("false");
  expect(columns.hidden).toBe(false);
  expect(sent.slice(-2).map(({ line }) => line)).toEqual(["gameover", "isready"]);
});

it("tracks the displayed move and ranks a canonical loaded move while preserving navigation focus", async () => {
  const { controller, sent } = sessions[0]!;
  declareResources(controller, "white");
  await applyLoadedPosition(
    `position sfen ${CUSTOM_START} moves 1l2l= 1a2a`,
    `${LOADED_FINAL} b - 43 -`, LOADED_BOARDS, ["1l2l", "1a2a"],
  );
  finishHumanGame(LOADED_FINAL);
  click("#first-position");
  commitNumber("#analysis-multipv", "25");
  click("#analysis-toggle");
  controller.receive("white", "readyok");
  expect(sent.slice(-2).map(({ line }) => line)).toEqual([`position sfen ${CUSTOM_START}`, "state"]);
  controller.receive("white", state("b", "ongoing", CUSTOM_BOARD));

  const next = element<HTMLButtonElement>("#next-position");
  const firstRow = kifuRows()[0];
  next.focus();
  expect(document.activeElement).toBe(next);
  renderGraph.mockClear();
  for (let rank = 1; rank <= 25; rank++) {
    const pv = rank === 25 ? "1l2l" : "12l11l";
    controller.receive("white", `info depth 3 multipv ${rank} score cp ${-rank} pv ${pv}`);
  }
  expect(element("#analysis-played-summary").textContent).toContain("実戦の1手目 1l2l=：25位");
  expect(document.querySelectorAll(".analysis-pv-list li")).toHaveLength(25);
  expect(element("#next-position")).toBe(next);
  expect(document.activeElement).toBe(next);
  expect(kifuRows()[0]).toBe(firstRow);
  expect(renderGraph).not.toHaveBeenCalled();

  next.click();
  expect(element("#analysis-target-heading").textContent).toBe("1手目終了後・後手の2手目候補");
  expect(element<HTMLElement>("#analysis-results").hidden).toBe(true);
  controller.receive("white", "readyok");
  expect(sent.slice(-2).map(({ line }) => line)).toEqual([`position sfen ${CUSTOM_START} moves 1l2l=`, "state"]);
  controller.receive("white", state("w", "ongoing", AFTER_GOLD));
  expect(sent.at(-1)?.line).toBe("go infinite");
});

it.each(["legal", "illegal"])("revalidates loaded moves (%s under JCSA) when the Worker restores the initial rules", async (verdict) => {
  const { controller, sent } = sessions[0]!;
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  click("#close-settings");
  await applyLoadedPosition();
  expect(vi.mocked(fetchPositionPreview).mock.calls).toEqual([[CUSTOM_START, ["1l2l", "1a2a"], LISHOGI]]);

  const preview = { sfen: `${LOADED_FINAL} b - 43 -`, boards: LOADED_BOARDS, canonicalMoves: ["1l2l", "1a2a"] };
  const stale = Promise.withResolvers<typeof preview>();
  const rechecked = Promise.withResolvers<typeof preview>();
  vi.mocked(fetchPositionPreview).mockReturnValueOnce(stale.promise).mockReturnValueOnce(rechecked.promise);
  click("#open-settings");
  click('[data-rule-preset="hachu"]');
  click("#close-settings");
  declareResources(controller, "white");
  expect(element('[data-rule-preset="JCSA"]').getAttribute("aria-pressed")).toBe("true");
  expect(vi.mocked(fetchPositionPreview).mock.calls.slice(1)).toEqual([
    [CUSTOM_START, ["1l2l", "1a2a"], HACHU],
    [CUSTOM_START, ["1l2l", "1a2a"], RULES],
  ]);

  const sentCount = sent.length;
  stale.reject(new Error("Old rules rejected the loaded moves"));
  await vi.advanceTimersByTimeAsync(0);
  click("#start-game");
  expect(sent).toHaveLength(sentCount);
  expect(element("#settings-status").textContent).toContain("選択した規則で読み込み棋譜を確認中です。");

  if (verdict === "legal") rechecked.resolve(preview);
  else rechecked.reject(new Error("初期規則では読み込み棋譜の2手目が不合法です。"));
  await vi.advanceTimersByTimeAsync(0);
  click("#start-game");
  if (verdict === "legal") {
    expect(controller.snapshot.phase).toBe("starting");
    expect(sent.slice(sentCount)).toContainEqual({ seat: "white", line: `setoption name RuleSet value ${RULES}` });
  } else {
    expect(controller.snapshot.phase).toBe("ready");
    expect(sent).toHaveLength(sentCount);
    expect(element("#settings-status").textContent).toContain("初期規則では読み込み棋譜の2手目が不合法です。");
  }
});

it("revalidates a start position applied from an editor opened before the Worker was ready", async () => {
  const { controller } = sessions[0]!;
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  click("#edit-start-position");
  const preview = { sfen: `${LOADED_FINAL} b - 43 -`, boards: LOADED_BOARDS, canonicalMoves: ["1l2l", "1a2a"] };
  const loaded = Promise.withResolvers<typeof preview>();
  vi.mocked(fetchPositionPreview).mockReturnValueOnce(loaded.promise)
    .mockRejectedValueOnce(new Error("初期規則では読み込み棋譜の2手目が不合法です。"));
  typeStartPosition(LOADED_COMMAND);
  declareResources(controller, "white");
  loaded.resolve(preview);
  await vi.advanceTimersByTimeAsync(0);
  click("#position-editor-apply");
  expect(vi.mocked(fetchPositionPreview).mock.calls).toEqual([
    [CUSTOM_START, ["1l2l", "1a2a"], LISHOGI],
    [CUSTOM_START, ["1l2l", "1a2a"], RULES],
  ]);
  await vi.advanceTimersByTimeAsync(0);
  click("#start-game");
  expect(controller.snapshot.phase).toBe("ready");
  expect(element("#settings-status").textContent).toContain("初期規則では読み込み棋譜の2手目が不合法です。");
});

it.each(["success", "failure"])("revalidates loaded moves and ignores an obsolete %s response", async (oldReply) => {
  const { controller } = sessions[0]!;
  declareResources(controller, "white");
  await applyLoadedPosition();

  const preview = { sfen: `${LOADED_FINAL} b - 43 -`, boards: LOADED_BOARDS, canonicalMoves: ["1l2l", "1a2a"] };
  const stale = Promise.withResolvers<typeof preview>();
  vi.mocked(fetchPositionPreview).mockReturnValueOnce(stale.promise).mockResolvedValueOnce(preview);
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  click('[data-rule-preset="hachu"]');
  expect(vi.mocked(fetchPositionPreview).mock.calls.slice(-2)).toEqual([
    [CUSTOM_START, ["1l2l", "1a2a"], LISHOGI],
    [CUSTOM_START, ["1l2l", "1a2a"], HACHU],
  ]);
  await vi.advanceTimersByTimeAsync(0);

  boardView.setPosition.mockClear();
  if (oldReply === "success") stale.resolve({ ...preview, boards: LOADED_BOARDS.slice().reverse() });
  else stale.reject(new Error("Obsolete move rejection"));
  await vi.advanceTimersByTimeAsync(0);
  expect(boardView.setPosition).not.toHaveBeenCalled();
  click("#close-settings");
  click("#start-game");
  expect(controller.snapshot.phase).toBe("starting");
});

it("blocks starting on a loaded-move validation error and retries after a valid rule change", async () => {
  const { controller, sent } = sessions[0]!;
  declareResources(controller, "white");
  await applyLoadedPosition();
  vi.mocked(fetchPositionPreview).mockRejectedValueOnce(new Error("読み込み棋譜の2手目が不合法です。"));
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  await vi.advanceTimersByTimeAsync(0);
  click("#close-settings");
  const sentCount = sent.length;
  click("#start-game");
  expect(element("#settings-status").textContent).toContain("読み込み棋譜の2手目が不合法です。");
  expect(sent).toHaveLength(sentCount);
  expect(controller.snapshot.phase).toBe("ready");

  vi.mocked(fetchPositionPreview).mockResolvedValueOnce({
    sfen: `${LOADED_FINAL} b - 43 -`, boards: LOADED_BOARDS, canonicalMoves: ["1l2l", "1a2a"],
  });
  click("#open-settings");
  click('[data-rule-preset="JCSA"]');
  await vi.advanceTimersByTimeAsync(0);
  click("#close-settings");
  click("#start-game");
  expect(controller.snapshot.phase).toBe("starting");
});

it("uses the recorded rules after a game and disables analysis after an engine failure", () => {
  const controller = startHumanGame();
  const { sent } = sessions[0]!;
  expect(element<HTMLButtonElement>("#analysis-toggle").disabled).toBe(true);
  controller.receive("white", state("b", "draw repetition"));
  controller.receive("white", "readyok");
  click("#tab-settings");
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  click("#close-settings");
  click("#tab-kifu");
  const toggle = element<HTMLButtonElement>("#analysis-toggle");
  expect(toggle.disabled).toBe(false);
  click("#analysis-toggle");
  expect(sent.slice(-3).map(({ line }) => line)).toEqual([
    `setoption name RuleSet value ${RULES}`, "setoption name MultiPV value 3", "isready",
  ]);
  controller.engineFailed("エンジンが停止しました。");
  expect(toggle.disabled).toBe(true);
  expect(toggle.getAttribute("aria-pressed")).toBe("false");
  expect(element<HTMLElement>(".search-columns").hidden).toBe(false);
  expect(element<HTMLButtonElement>("#start-game").disabled).toBe(true);
  expect(element("#analysis-notice").textContent).toBe("エンジンが停止しました。");
  expectTermination("対局終了", "引き分け", "repetition");
});

it("validates loaded starting moves against new rematch rules before replacing a finished game", async () => {
  const { controller, sent } = sessions[0]!;
  declareResources(controller, "white");
  await applyLoadedPosition();
  click("#start-game");
  controller.receive("white", "readyok");
  controller.receive("white", state("b", "ongoing", LOADED_FINAL));
  controller.receive("white", state("b", "draw repetition", LOADED_FINAL));
  controller.receive("white", "readyok");
  expectTermination("対局終了", "引き分け", "repetition");

  click("#tab-settings");
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  click("#close-settings");
  const sentBefore = sent.length;
  vi.mocked(fetchPositionPreview).mockRejectedValueOnce(new Error("新ルールでは読み込み棋譜が不合法です。"));
  click("#start-game");
  await vi.advanceTimersByTimeAsync(0);
  expect(sent).toHaveLength(sentBefore);
  expect(element("#settings-status").textContent).toContain("新ルールでは読み込み棋譜が不合法です。");
  expect(element("#settings-status").classList.contains("error")).toBe(true);
  expectTermination("対局終了", "引き分け", "repetition");

  vi.mocked(fetchPositionPreview).mockResolvedValueOnce({
    sfen: `${LOADED_FINAL} b - 43 -`, boards: LOADED_BOARDS, canonicalMoves: ["1l2l", "1a2a"],
  });
  click("#start-game");
  await vi.advanceTimersByTimeAsync(0);
  expect(sent.slice(sentBefore).map(({ line }) => line)).toContain(`setoption name RuleSet value ${LISHOGI}`);
  expect(controller.snapshot.phase).toBe("starting");
});

it("preserves a loaded-move validation error when the position editor applies an unchanged draft", async () => {
  const { controller } = sessions[0]!;
  declareResources(controller, "white");
  await applyLoadedPosition();
  vi.mocked(fetchPositionPreview).mockRejectedValueOnce(new Error("読み込み棋譜が不合法です。"));
  click("#open-settings");
  click('[data-rule-preset="lishogi"]');
  await vi.advanceTimersByTimeAsync(0);
  click("#edit-start-position");
  click("#position-editor-apply");
  click("#start-game");
  expect(element("#settings-status").textContent).toContain("読み込み棋譜が不合法です。");
  expect(controller.snapshot.phase).toBe("ready");
});

it("keeps live analysis running when re-selecting the already displayed position", () => {
  const { controller, sent } = sessions[0]!;
  finishHumanGame();
  click("#analysis-toggle");
  controller.receive("white", "readyok");
  controller.receive("white", state("b"));
  controller.receive("white", "info depth 5 score cp 20 pv 6i6h");
  const sentCount = sent.length;
  click("#live-position");
  expect(sent).toHaveLength(sentCount);
  expect(element(".analysis-pv-list").textContent).toContain("6i6h");
});

it.each(["position editor", "new game", "change of seat", "change of evaluation"])(
  "turns analysis off for %s", (action) => {
    finishHumanGame();
    click("#analysis-toggle");
    click("#tab-settings");
    if (action === "position editor") openPositionEditor();
    else if (action === "new game") click("#start-game");
    else if (action === "change of seat") element<HTMLInputElement>('input[name="human-seat"][value="white"]').click();
    else selectEngine("PST＋FM");
    const toggle = element<HTMLButtonElement>("#analysis-toggle");
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    expect(toggle.disabled).toBe(true);
    expect(element<HTMLElement>(".search-columns").hidden).toBe(false);
  },
);

it("hides the analysis controls with a notice before and during a game and restores them after termination", () => {
  const { controller } = sessions[0]!;
  click("#tab-kifu");
  const toggle = element<HTMLButtonElement>("#analysis-toggle");
  const multiPvField = element<HTMLElement>(".analysis-multipv-field");
  const notice = element("#analysis-notice");
  expect([toggle.hidden, multiPvField.hidden]).toEqual([true, true]);
  expect(notice.textContent).toBe("局面解析は対局終了後に利用できます。");

  declare(controller, "white", RULES);
  expect([toggle.hidden, multiPvField.hidden]).toEqual([true, true]);
  expect(toggle.disabled).toBe(true);
  expect(notice.textContent).toBe("局面解析は対局終了後に利用できます。");

  click("#tab-settings");
  click("#start-game");
  expect(controller.snapshot.phase).toBe("starting");
  expect([toggle.hidden, multiPvField.hidden]).toEqual([true, true]);
  expect(notice.textContent).toBe("局面解析は対局終了後に利用できます。");

  controller.receive("white", "readyok");
  controller.receive("white", state("b", "ongoing"));
  expect(controller.snapshot.phase).toBe("playing");
  expect([toggle.hidden, multiPvField.hidden]).toEqual([true, true]);
  expect(notice.textContent).toBe("局面解析は対局終了後に利用できます。");

  controller.receive("white", state("b", "draw repetition"));
  expect(controller.snapshot.phase).toBe("finished");
  expect([toggle.hidden, multiPvField.hidden]).toEqual([false, false]);
  expect(toggle.disabled).toBe(false);
  expect(notice.textContent).toBe("");

  click("#tab-settings");
  openPositionEditor();
  click("#position-editor-apply");
  expect([toggle.hidden, multiPvField.hidden]).toEqual([true, true]);
  expect(toggle.disabled).toBe(true);
  expect(notice.textContent).toBe("局面解析は対局終了後に利用できます。");
});

it("localizes the header, right tabs, detailed settings, rules, and search labels in English", async () => {
  // Language is set once per module instance, so the English mount needs fresh modules.
  vi.resetModules();
  const { setLanguage } = await import("@stepney141/minase-chushogi-ui/i18n");
  setLanguage("en");
  const { mountHumanVsAiPage: mountEnglishPage } = await import("./page");
  const root = document.createElement("div");
  document.body.replaceChildren(root);
  mountEnglishPage(root, ENGINES, RULES);
  expect(element("h1").textContent).toBe("minase Chu Shogi");
  expect(element("#language-en").getAttribute("aria-pressed")).toBe("true");
  expect(element("#connection-state").textContent).toBe("Loading engine…");
  expect([...document.querySelectorAll(".game-tabs > .tab-list > [role=tab]")].map((node) => node.textContent))
    .toEqual(["Game", "Moves & Analysis", "Log"]);
  expect(element("#open-settings").textContent).toBe("Detailed settings…");
  click("#open-settings");
  expect([...document.querySelectorAll("#settings-dialog > fieldset > legend")].map((node) => node.textContent))
    .toEqual(["Time control", "Game rules", "Start position", "AI engine details"]);
  expect(element("#edit-start-position").textContent).toBe("Edit on the board");
  declare(sessions.at(-1)!.controller, "white", RULES);
  expect(element("[data-rule-draft-preset]").textContent).toBe("JCSA standard");
  click('[data-rule-preset="lishogi"]');
  expect(element("[data-rule-draft-preset]").textContent).toBe("Lishogi");
  click('[data-rule-tab="promotion"]');
  click('[data-rule-modifier="go-between-last-rank-rescue"]');
  expect(element("[data-rule-draft-preset]").textContent).toBe("Custom");
  expect(element("#settings-summary").textContent).toContain(" · Custom · ");
  click("#close-settings");
  click("#tab-kifu");
  expect([...document.querySelectorAll("#white-search dt")].map((node) => node.textContent))
    .toEqual(["Depth", "Score", "Nodes", "NPS"]);
  expect(element<HTMLButtonElement>("#analysis-toggle").hidden).toBe(true);
  expect(element("#analysis-notice").textContent).toBe("Position analysis is available after the game.");
  click("#tab-settings");
  click("#start-game");
  expect(element<HTMLButtonElement>("#analysis-toggle").hidden).toBe(true);
  expect(element("#analysis-notice").textContent).toBe("Position analysis is available after the game.");
});
