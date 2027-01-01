import { describe, expect, it, vi } from "vitest";

import { createBoardInput } from "./board-input";
import type { BoardView } from "./board";

function createBoardViewStub(): BoardView {
  return {
    setPosition: vi.fn(),
    setInput: vi.fn(),
    toggleOrientation: vi.fn(),
    destroy: vi.fn(),
  };
}

describe("board input adapter", () => {
  it("notifies listeners to hide guidance at both turn boundaries even if already idle", () => {
    const onSecondStepChange = vi.fn();
    const input = createBoardInput({
      boardView: createBoardViewStub(),
      humanSeat: "black",
      submit: vi.fn(),
      currentBoard: () => ({ sfen: "position" }),
      onSecondStepChange,
    });

    input.beginTurn(["1c1b"]);
    input.endTurn();
    expect(onSecondStepChange.mock.calls).toEqual([
      [{ active: false, canFinishSingleStep: false }],
      [{ active: false, canFinishSingleStep: false }],
    ]);
  });

  it("enables legal first steps and disables input at turn end", () => {
    const boardView = createBoardViewStub();
    const input = createBoardInput({
      boardView,
      humanSeat: "black",
      submit: vi.fn(),
      currentBoard: () => ({ sfen: "position" }),
    });

    input.beginTurn(["1c1b", "1c1b+", "2c2b+", "8h9h8i"]);

    expect(boardView.setInput).toHaveBeenCalledWith({
      color: "black",
      dests: new Map([
        ["1c", ["1b"]],
        ["2c", ["2b"]],
        ["8h", ["9h"]],
      ]),
    });
    expect(input.movePromotionDialog("1c", "1b")).toBe(true);
    expect(input.forceMovePromotion("1c", "1b")).toBe(false);
    expect(input.movePromotionDialog("2c", "2b")).toBe(false);
    expect(input.forceMovePromotion("2c", "2b")).toBe(true);

    input.endTurn();
    expect(boardView.setInput).toHaveBeenLastCalledWith(undefined);
  });

  it("applies a lion second step after Shogiground finishes its callback", async () => {
    const boardView = createBoardViewStub();
    const submit = vi.fn();
    const input = createBoardInput({
      boardView,
      humanSeat: "black",
      submit,
      currentBoard: () => ({ sfen: "position" }),
    });
    input.beginTurn(["8h9h8i"]);

    input.onMove("8h", "9h", false);
    expect(boardView.setInput).toHaveBeenCalledTimes(1);
    expect(input.movePromotionDialog("8h", "9h")).toBe(false);
    expect(input.forceMovePromotion("8h", "9h")).toBe(false);

    await Promise.resolve();
    expect(boardView.setInput).toHaveBeenLastCalledWith({
      color: "black",
      dests: new Map([["9h", ["8i"]]]),
      selected: "9h",
    });

    input.onMove("9h", "8i", false);
    expect(submit).not.toHaveBeenCalled();
    await Promise.resolve();
    expect(submit).toHaveBeenCalledWith("8h9h8i");
  });

  it("restores the live board after cancelling a required second step", async () => {
    const boardView = createBoardViewStub();
    const input = createBoardInput({
      boardView,
      humanSeat: "white",
      submit: vi.fn(),
      currentBoard: () => ({ sfen: "live position", lastMove: "7d7e" }),
    });
    input.beginTurn(["8h9h8i"]);
    input.onMove("8h", "9h", false);
    await Promise.resolve();

    input.onUnselect("9h");
    await Promise.resolve();

    expect(boardView.setPosition).toHaveBeenCalledWith(
      "live position",
      "7d7e",
    );
    expect(boardView.setInput).toHaveBeenLastCalledWith({
      color: "white",
      dests: new Map([["8h", ["9h"]]]),
    });
  });

  it("discards an unfinished second step when the turn ends", async () => {
    const boardView = createBoardViewStub();
    const submit = vi.fn();
    const input = createBoardInput({
      boardView,
      humanSeat: "black",
      submit,
      currentBoard: () => ({ sfen: "live position", lastMove: "7d7e" }),
    });
    input.beginTurn(["8h9h8i"]);
    input.onMove("8h", "9h", false);
    await Promise.resolve();
    vi.mocked(boardView.setInput).mockClear();

    input.endTurn();
    input.onSelect("7g");
    await Promise.resolve();

    expect(boardView.setPosition).not.toHaveBeenCalled();
    expect(boardView.setInput).toHaveBeenCalledExactlyOnceWith(undefined);
    expect(submit).not.toHaveBeenCalled();
  });
});
