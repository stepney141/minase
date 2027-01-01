// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { Shogiground } from "shogiground";
import type { DestinationQuery } from "./board";
import { createBoardInput } from "./board-input";
import { boardPanelTemplate, createBoardPanel } from "./board-panel";
import { queryElement } from "./dom";
import { appendKifuEntry, createKifuState, viewKifuPly } from "./kifu";

vi.mock("shogiground", async (importOriginal) => {
  const original = await importOriginal<{ Shogiground: typeof Shogiground }>();
  return { ...original, Shogiground: vi.fn(original.Shogiground) };
});
const INITIAL_SFEN = "11k/12/12/12/12/12/12/12/12/12/12/K10G w 5f 41 2a";

function mountPanel(orientation: "black" | "white" = "black", returnLive?: () => void) {
  document.body.innerHTML = boardPanelTemplate();
  const panel = createBoardPanel(document.body, INITIAL_SFEN, orientation, async () => [], undefined, returnLive);
  panel.bindBoardControls();
  return panel;
}

function seatOrder(): string[] {
  return Array.from(document.querySelectorAll("#white-seat, #game-board-stage, #black-seat"), ({ id }) => id);
}

it("keeps the near-side seat below the board in DOM order when the board flips", () => {
  const panel = mountPanel("white");
  expect(seatOrder()).toEqual(["black-seat", "game-board-stage", "white-seat"]);
  panel.setOrientation("black");
  expect(seatOrder()).toEqual(["white-seat", "game-board-stage", "black-seat"]);
  queryElement<HTMLButtonElement>("#flip-board").click();
  expect(seatOrder()).toEqual(["black-seat", "game-board-stage", "white-seat"]);
});

it("offers to return to the live board when viewing an earlier move", () => {
  const returnLive = vi.fn();
  const panel = mountPanel("black", returnLive);
  const current = appendKifuEntry(createKifuState(INITIAL_SFEN), "1a2a", "10k1/12/12/12/12/12/12/12/12/12/12/K10G b");
  const banner = queryElement<HTMLElement>("#board-history");
  const button = queryElement<HTMLButtonElement>("#board-return-live");

  panel.render(current);
  expect(banner.hidden).toBe(true);
  panel.render(viewKifuPly(current, 0));
  expect(banner.hidden).toBe(false);
  expect(banner.textContent).toContain("過去局面を閲覧中です。");
  expect(button.textContent).toBe("現在局面へ戻る");
  button.click();
  expect(returnLive).toHaveBeenCalledOnce();
  panel.render(current);
  expect(banner.hidden).toBe(true);
});

it("explains how to finish or cancel the second step and clears the advice at the turn boundaries", async () => {
  const panel = mountPanel();
  const input = createBoardInput({
    boardView: panel.boardView,
    humanSeat: "black",
    submit: vi.fn(),
    currentBoard: () => ({ sfen: INITIAL_SFEN }),
    onSecondStepChange: panel.renderSecondStep,
  });
  const banner = queryElement<HTMLElement>("#board-second-step");
  expect(banner.hidden).toBe(true);

  input.beginTurn(["8h9h", "8h9h8i"]);
  input.onMove("8h", "9h", false);
  await Promise.resolve();
  expect(banner.hidden).toBe(false);
  expect(banner.textContent).toBe("2段階目を選べます。同じ升を再クリックすると1段階で確定し、候補以外の升で取り消します。");

  input.beginTurn(["8h9h8i"]);
  expect(banner.hidden).toBe(true);
  input.onMove("8h", "9h", false);
  await Promise.resolve();
  expect(banner.hidden).toBe(false);
  expect(banner.textContent).toBe("2段階目を選んでください。同じ升の再クリックまたは候補以外の升で取り消します。");

  input.endTurn();
  expect(banner.hidden).toBe(true);
});

it("keeps the editor toolbar above adjoining piece boxes and hides the seat bars until editing ends", () => {
  const panel = mountPanel();
  const seats = document.querySelectorAll<HTMLElement>("#white-seat, #black-seat");
  const finish = vi.fn();
  panel.editPosition({
    initial: { startPosition: { baseSfen: INITIAL_SFEN, moves: [] }, boardSfen: INITIAL_SFEN, boards: [], canonicalMoves: [] },
    rules: "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
    preview: vi.fn(),
    finish,
  });

  expect(Array.from(seats, ({ hidden }) => hidden)).toEqual([true, true]);
  const editor = queryElement(".position-editor");
  const stage = queryElement(".position-editor-stage", editor);
  expect(Array.from(editor.firstElementChild!.querySelectorAll("button"), ({ id }) => id)).toEqual([
    "position-editor-move", "position-editor-erase", "position-editor-initial",
    "position-editor-clear", "position-editor-apply", "position-editor-cancel",
  ]);
  expect(stage.previousElementSibling?.getAttribute("data-color")).toBe("gote");
  expect(stage.nextElementSibling?.getAttribute("data-color")).toBe("sente");
  panel.setOrientation("white");
  expect(stage.previousElementSibling?.getAttribute("data-color")).toBe("sente");
  expect(stage.nextElementSibling?.getAttribute("data-color")).toBe("gote");

  queryElement<HTMLButtonElement>("#position-editor-cancel").click();
  expect(Array.from(seats, ({ hidden }) => hidden)).toEqual([false, false]);
  expect(seatOrder()).toEqual(["black-seat", "game-board-stage", "white-seat"]);
  expect(finish).toHaveBeenCalledOnce();
});


afterEach(() => {
  for (const result of vi.mocked(Shogiground).mock.results) {
    if (result.type === "return" && !result.value.state.dom.destroyed) result.value.destroy();
  }
  vi.clearAllTimers();
  vi.useRealTimers();
  document.body.replaceChildren();
});

it("does not query game destinations when moving a piece on the start-position editor board", () => {
  vi.useFakeTimers();
  // A gote king on 1a, a sente king on 12l, and a sente gold on 1l.
  const initialSfen = INITIAL_SFEN;
  const queryDestinations = vi.fn<DestinationQuery>().mockResolvedValue([]);
  document.body.innerHTML = boardPanelTemplate();
  const panel = createBoardPanel(document.body, initialSfen, "black", queryDestinations);
  panel.editPosition({
    initial: { startPosition: { baseSfen: initialSfen, moves: [] }, boardSfen: initialSfen, boards: [], canonicalMoves: [] },
    rules: "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
    preview: vi.fn(),
    finish: vi.fn(),
  });

  const editorBoard = vi.mocked(Shogiground).mock.results.at(-1)!.value;
  editorBoard.selectSquare("1a");
  vi.advanceTimersByTime(1);
  editorBoard.selectSquare("2a");
  vi.advanceTimersByTime(1);

  expect(editorBoard.getBoardSfen()).toBe("10k1/12/12/12/12/12/12/12/12/12/12/K10G");
  expect(queryDestinations).not.toHaveBeenCalled();
});
