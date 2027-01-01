// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Shogiground } from "shogiground";
import type { Api } from "shogiground/api";
import { sfenToBoard } from "shogiground/sfen";
import type { Key, Piece } from "shogiground/types";

import {
  INITIAL_BOARD_SFEN,
  chuRoleFromForsyth,
  createBoardView,
  usiMoveToKeys,
} from "./board";
import type { BoardInputHandlers, BoardView } from "./board";

// Retain the real instance for animation-plan assertions without changing BoardView.
vi.mock("shogiground", async (importOriginal) => {
  const original = await importOriginal<typeof import("shogiground")>();
  return { ...original, Shogiground: vi.fn(original.Shogiground) };
});

const AT_ORIG = "12/12/12/12/12/12/12/4N7/12/12/12/12 b - 1";
const CAPTURE_MID = "12/12/12/12/12/12/12/3pN7/12/12/12/12 b - 1";
const CAPTURE_DEST = "12/12/12/12/12/12/12/4N7/4p7/12/12/12 b - 1";
const AT_DEST = "12/12/12/12/12/12/12/12/4N7/12/12/12 w - 2";
const AT_OTHER_DEST = "12/12/12/12/12/12/12/12/2N9/12/12/12 w - 2";
const MOVE = "8h9h8i";
const LION: Piece = { role: "lion", color: "sente" };
const PAWN: Piece = { role: "pawn", color: "gote" };
const boards: { view: BoardView; api: Api }[] = [];

function create(sfen = AT_ORIG, input?: BoardInputHandlers) {
  const element = document.createElement("div");
  document.body.append(element);
  const view = createBoardView(element, sfen, "black", async () => [], input);
  const api: Api = vi.mocked(Shogiground).mock.results.at(-1)!.value;
  boards.push({ view, api });
  return { view, api, set: vi.spyOn(api, "set") };
}

function inputHandlers(): BoardInputHandlers {
  return {
    onMove: vi.fn(),
    onSelect: vi.fn(),
    onUnselect: vi.fn(),
    movePromotionDialog: () => false,
    forceMovePromotion: () => false,
  };
}

function expectVector(api: Api, dest: Key, vector: readonly number[]): void {
  expect(api.state.animation.current?.plan.anims.size).toBe(1);
  expect(api.state.animation.current?.plan.anims.get(dest)?.slice(0, 2)).toEqual(vector);
}

function expectInputDisabled(api: Api): void {
  expect(api.state.activeColor).toBeUndefined();
  expect(api.state.selected).toBeUndefined();
  expect(api.state.movable.dests).toEqual(new Map());
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
});

afterEach(() => {
  for (const { view, api } of boards) {
    if (!api.state.dom.destroyed) view.destroy();
  }
  boards.length = 0;
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe("two-step rendering with real Shogiground", () => {
  it.each([
    { name: "normal two-step", sfen: AT_ORIG, remaining: [] },
    { name: "capture at mid", sfen: CAPTURE_MID, remaining: [] },
    { name: "capture at dest", sfen: CAPTURE_DEST, remaining: [["8i", PAWN]] },
  ] satisfies { name: string; sfen: string; remaining: [Key, Piece][] }[])("animates both legs of $name", ({ sfen, remaining }) => {
    const { view, api, set } = create(sfen);

    view.setPosition(AT_DEST, MOVE);

    expect(api.state.pieces).toEqual(new Map([["9h", LION], ...remaining]));
    expect(api.state.lastDests).toEqual(["8h", "9h"]);
    expectVector(api, "9h", [-1, 0]);
    expect(api.state.turnColor).toBe("sente");
    expect(set.mock.calls.filter(([config]) => config.sfen !== undefined)).toHaveLength(0);

    vi.advanceTimersByTime(api.state.animation.duration - 1);
    expect(api.state.pieces.has("9h")).toBe(true);
    vi.advanceTimersByTime(1);

    expect(api.state.pieces).toEqual(new Map([["8i", LION]]));
    expect(api.state.lastDests).toEqual(usiMoveToKeys(MOVE));
    expectVector(api, "8i", [1, -1]);
    expect(api.state.turnColor).toBe("gote");
    expect(set.mock.calls.filter(([config]) => config.sfen !== undefined)).toHaveLength(1);
  });

  it("animates igui out and back, without replaying it after confirmation", () => {
    const { view, api, set } = create(CAPTURE_MID);
    const target = AT_ORIG.replace("b - 1", "w - 2");

    view.setPosition(target, "8h9h8h");
    expect(api.state.pieces).toEqual(new Map([["9h", LION]]));
    expect(api.state.lastDests).toEqual(["8h", "9h"]);
    expectVector(api, "9h", [-1, 0]);

    vi.advanceTimersByTime(api.state.animation.duration);
    expect(api.state.pieces).toEqual(new Map([["8h", LION]]));
    expect(api.state.lastDests).toEqual(usiMoveToKeys("8h9h8h"));
    expectVector(api, "8h", [1, 0]);

    vi.runAllTimers();
    set.mockClear();
    view.setPosition(target, "8h9h8h");
    expect(api.state.pieces).toEqual(new Map([["8h", LION]]));
    expect(api.state.animation.current).toBeUndefined();
    vi.runAllTimers();
    expect(set).toHaveBeenCalledOnce();
  });

  it("keeps the original deadline and animation when identical arguments arrive during the wait", () => {
    const { view, api, set } = create();
    view.setPosition(AT_DEST, MOVE);
    const animation = api.state.animation.current;
    const duration = api.state.animation.duration;
    vi.advanceTimersByTime(duration / 2);
    set.mockClear();

    view.setPosition(AT_DEST, MOVE);

    expect(set).not.toHaveBeenCalled();
    expect(api.state.animation.current).toBe(animation);
    expect(api.state.pieces).toEqual(new Map([["9h", LION]]));
    vi.advanceTimersByTime(duration / 2);
    expect(api.state.pieces).toEqual(new Map([["8i", LION]]));
    expectVector(api, "8i", [1, -1]);
  });

  it.each([
    { name: "another board", target: AT_ORIG, move: "9h8h", expected: new Map([["8h", LION]]) },
    { name: "the same board with another move", target: AT_DEST, move: "9h8i", expected: new Map([["8i", LION]]) },
    {
      name: "the initial board without a move",
      target: INITIAL_BOARD_SFEN,
      move: undefined,
      expected: sfenToBoard(INITIAL_BOARD_SFEN.split(" ")[0]!, { files: 12, ranks: 12 }, chuRoleFromForsyth),
    },
  ])("cancels the wait and immediately renders $name", ({ target, move, expected }) => {
    const { view, api, set } = create();
    view.setPosition(AT_DEST, MOVE);
    vi.advanceTimersByTime(api.state.animation.duration / 2);
    set.mockClear();

    view.setPosition(target, move);

    expect(api.state.pieces).toEqual(expected);
    expect(api.state.lastDests).toEqual(move === undefined ? [] : usiMoveToKeys(move));
    expect(set).toHaveBeenCalledOnce();
    vi.runAllTimers();
    expect(set).toHaveBeenCalledOnce();
    expect(api.state.pieces).toEqual(expected);
  });

  it.each([
    { name: "another board", target: AT_OTHER_DEST, move: "9h10h10i", mid: "10h", dest: "10i", first: [-1, 0], second: [0, -1] },
    { name: "the same board with another move", target: AT_DEST, move: "9h9i8i", mid: "9i", dest: "8i", first: [0, -1], second: [1, 0] },
  ] satisfies { name: string; target: string; move: string; mid: Key; dest: Key; first: number[]; second: number[] }[])("re-evaluates $name and starts a fresh two-step from the displayed position", ({ target, move, mid, dest, first, second }) => {
    const { view, api, set } = create();
    const duration = api.state.animation.duration;
    view.setPosition(AT_DEST, MOVE);
    vi.advanceTimersByTime(duration / 2);
    set.mockClear();

    view.setPosition(target, move);

    expect(api.state.pieces).toEqual(new Map([[mid, LION]]));
    expect(api.state.lastDests).toEqual(["9h", mid]);
    expectVector(api, mid, first);
    vi.advanceTimersByTime(duration / 2);
    expect(api.state.pieces).toEqual(new Map([[mid, LION]]));
    expect(set.mock.calls.filter(([config]) => config.sfen !== undefined)).toHaveLength(0);
    vi.advanceTimersByTime(duration / 2);
    expect(api.state.pieces).toEqual(new Map([[dest, LION]]));
    expect(api.state.lastDests).toEqual(usiMoveToKeys(move));
    expectVector(api, dest, second);
    vi.runAllTimers();
    expect(set.mock.calls.filter(([config]) => config.sfen !== undefined)).toHaveLength(1);
  });

  it("disables existing input and applies only the latest deferred input after the final board", () => {
    const handlers = inputHandlers();
    const { view, api, set } = create(AT_ORIG, handlers);
    view.setInput({ color: "black", dests: new Map([["8h", ["9h"]]]), selected: "8h" });
    expect(api.state.activeColor).toBe("sente");

    view.setPosition(AT_DEST, MOVE);
    expectInputDisabled(api);
    const animation = api.state.animation.current;
    set.mockClear();
    view.setInput({ color: "black", dests: new Map([["9h", ["8i"]]]), selected: "9h" });
    const dests = new Map<Key, readonly Key[]>([["8i", ["8j"]]]);
    view.setInput({ color: "white", dests, selected: "8i" });
    view.setPosition(AT_DEST, MOVE);

    expect(set).not.toHaveBeenCalled();
    expectInputDisabled(api);
    expect(api.state.animation.current).toBe(animation);
    vi.advanceTimersByTime(api.state.animation.duration);

    expect(set.mock.calls.map(([config]) => config.sfen?.board)).toEqual([AT_DEST.split(" ")[0], undefined]);
    expect(api.state.pieces).toEqual(new Map([["8i", LION]]));
    expect(api.state.activeColor).toBe("gote");
    expect(api.state.turnColor).toBe("gote");
    expect(api.state.movable.dests).toEqual(dests);
    expect(api.state.selected).toBe("8i");
    expectVector(api, "8i", [1, -1]);
    expect(handlers.onMove).not.toHaveBeenCalled();
    expect(handlers.onSelect).not.toHaveBeenCalled();
    expect(handlers.onUnselect).not.toHaveBeenCalled();
  });

  it("applies disabling input immediately and cancels an earlier deferred enabling", () => {
    const { view, api, set } = create(AT_ORIG, inputHandlers());
    view.setPosition(AT_DEST, MOVE);
    view.setInput({ color: "black", dests: new Map([["8i", ["8j"]]]) });
    // Clicks while input is disabled must not move the intermediate piece.
    api.selectSquare("9h");
    api.selectSquare("8i");
    expect(api.state.pieces).toEqual(new Map([["9h", LION]]));
    set.mockClear();

    view.setInput(undefined);

    expect(set).toHaveBeenCalledOnce();
    expect(set).toHaveBeenCalledWith({
      activeColor: undefined,
      selected: undefined,
      movable: { dests: new Map() },
    });
    expectInputDisabled(api);
    vi.advanceTimersByTime(api.state.animation.duration);
    expect(api.state.pieces).toEqual(new Map([["8i", LION]]));
    expectInputDisabled(api);
    expect(set).toHaveBeenCalledTimes(2);
  });

  it.each([
    { name: "one-step rendering", target: AT_ORIG, move: "9h8h" },
    { name: "another two-step", target: AT_OTHER_DEST, move: "9h10h10i" },
  ])("drops deferred input when the wait is replaced by $name", ({ target, move }) => {
    const { view, api } = create(AT_ORIG, inputHandlers());
    view.setPosition(AT_DEST, MOVE);
    view.setInput({ color: "black", dests: new Map([["8i", ["8j"]]]) });

    view.setPosition(target, move);
    vi.runAllTimers();

    expectInputDisabled(api);
    const dests = new Map<Key, readonly Key[]>([["8h", ["8i"]]]);
    view.setInput({ color: "black", dests });
    expect(api.state.activeColor).toBe("sente");
    expect(api.state.movable.dests).toEqual(dests);
  });

  it("clears the wait and deferred input on destroy", () => {
    const { view, api, set } = create(AT_ORIG, inputHandlers());
    view.setPosition(AT_DEST, MOVE);
    view.setInput({ color: "black", dests: new Map([["8i", ["8j"]]]) });
    set.mockClear();

    view.destroy();
    // Shogiground's already queued animation frames drain on the next frame.
    vi.advanceTimersToNextFrame();

    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(api.state.animation.duration);
    expect(set).not.toHaveBeenCalled();
    expect(api.state.pieces).toEqual(new Map([["9h", LION]]));
    expect(api.state.activeColor).toBeUndefined();
    expect(api.state.movable.dests).toBeUndefined();
  });

  it("keeps the wait through orientation changes", () => {
    const { view, api } = create();
    view.setPosition(AT_DEST, MOVE);
    vi.advanceTimersByTime(api.state.animation.duration / 2);

    view.toggleOrientation();

    expect(api.state.orientation).toBe("gote");
    expect(api.state.pieces).toEqual(new Map([["9h", LION]]));
    vi.advanceTimersByTime(api.state.animation.duration / 2);
    expect(api.state.pieces).toEqual(new Map([["8i", LION]]));
    expectVector(api, "8i", [1, -1]);
  });

  it.each([
    { name: "two-square move", target: AT_DEST, move: "8h8i", dest: "8i" },
    { name: "mismatching three-square move", target: AT_OTHER_DEST, move: MOVE, dest: "10i" },
    { name: "three-square move without a piece at orig", target: AT_DEST, move: "7h9h8i", dest: "8i" },
    { name: "jitto", target: AT_ORIG, move: "8h9h8h", dest: "8h" },
  ])("renders a $name in one set", ({ target, move, dest }) => {
    const { view, api, set } = create();

    view.setPosition(target, move);

    expect(api.state.pieces).toEqual(new Map([[dest, LION]]));
    expect(api.state.lastDests).toEqual(usiMoveToKeys(move));
    expect(set).toHaveBeenCalledOnce();
    vi.runAllTimers();
    expect(set).toHaveBeenCalledOnce();
  });
});
