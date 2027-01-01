import { describe, expect, it } from "vitest";
import type { Key, Piece } from "shogiground/types";

import {
  INITIAL_BOARD_SFEN,
  chuRoleFromForsyth,
  chuRoleToForsyth,
  promotedRole,
  shouldAnimateTwoStep,
  usiMoveToKeys,
  usiMoveToSquares,
} from "./board";

describe("Chu Shogi board", () => {
  it("provides a 12 by 12 initial position with Black to move", () => {
    const [board, turn] = INITIAL_BOARD_SFEN.split(" ");

    expect(board?.split("/")).toHaveLength(12);
    expect(turn).toBe("b");
  });

  it("maps Chu Shogi pieces and promoted pieces for Shogiground", () => {
    expect(chuRoleFromForsyth("N")).toBe("lion");
    expect(chuRoleFromForsyth("+O")).toBe("lionpromoted");
    expect(chuRoleFromForsyth("+D")).toBe("eagle");
    expect(chuRoleFromForsyth("+I")).toBe("elephantpromoted");
    expect(chuRoleFromForsyth("?")).toBeUndefined();
  });

  it("reverses Forsyth roles and keeps distinct promotions", () => {
    expect(chuRoleToForsyth("lion")).toBe("n");
    expect(chuRoleToForsyth("lionpromoted")).toBe("+o");
    expect(chuRoleToForsyth("rookpromoted")).toBe("+g");
    expect(chuRoleToForsyth("rook")).toBe("r");
    expect(chuRoleToForsyth("unknown")).toBeUndefined();
  });

  it("derives only defined Chu Shogi promotions", () => {
    expect(promotedRole("leopard")).toBe("bishoppromoted");
    expect(promotedRole("king")).toBeUndefined();
    expect(promotedRole("lion")).toBeUndefined();
    expect(promotedRole("queen")).toBeUndefined();
  });
});

describe("USI move conversion", () => {
  it.each([
    ["6i6h", ["6i", "6h"]],
    ["10c10d", ["10c", "10d"]],
    ["1c1b+", ["1c", "1b"]],
    ["1c1b=", ["1c", "1b"]],
    ["1c1b?", ["1c", "1b"]],
    ["8h9h8i", ["8h", "9h", "8i"]],
    ["8h9h8h", ["8h", "9h", "8h"]],
  ])("preserves every square of %s in order", (move, expected) => {
    expect(usiMoveToSquares(move)).toEqual(expected);
  });

  it.each([
    ["6i6h", ["6i", "6h"]],
    ["10c10d", ["10c", "10d"]],
    ["1c1b+", ["1c", "1b"]],
    ["1c1b=", ["1c", "1b"]],
    ["8h9h8i", ["8h", "9h", "8i"]],
    ["8h9h8h", ["8h", "9h"]],
  ])("converts %s to board keys", (move, expected) => {
    expect(usiMoveToKeys(move)).toEqual(expected);
  });

  it.each(["6i", "6i6h7g8f", "13a1a", "6m6l", "6i6h++"])(
    "rejects invalid move %s",
    (move) => {
      expect(() => usiMoveToSquares(move)).toThrow();
      expect(() => usiMoveToKeys(move)).toThrow();
    },
  );
});

describe("two-step animation decision", () => {
  const lion: Piece = { role: "lion", color: "sente" };
  const pawn: Piece = { role: "pawn", color: "gote" };
  const atOrig = "12/12/12/12/12/12/12/4N7/12/12/12/12";
  const atDest = "12/12/12/12/12/12/12/12/4N7/12/12/12";
  const move: readonly Key[] = ["8h", "9h", "8i"];

  it.each([
    { name: "normal two-step", extra: [] },
    { name: "capture at mid", extra: [["9h", pawn]] },
    { name: "capture at dest", extra: [["8i", pawn]] },
    { name: "capture at both mid and dest", extra: [["9h", pawn], ["8i", pawn]] },
  ] satisfies { name: string; extra: [Key, Piece][] }[])("accepts $name without mutating the displayed pieces", ({ extra }) => {
    const pieces = new Map<Key, Piece>([["8h", lion], ...extra]);
    const before = new Map(pieces);

    expect(shouldAnimateTwoStep(pieces, move, `${atDest} w - 2`)).toBe(true);
    expect(pieces).toEqual(before);
  });

  it("accepts igui with a capture at mid and a return to orig", () => {
    const pieces = new Map<Key, Piece>([["8h", lion], ["9h", pawn]]);

    expect(shouldAnimateTwoStep(pieces, ["8h", "9h", "8h"], atOrig)).toBe(true);
  });

  it.each(["already-confirmed igui", "jitto"])("rejects %s because the displayed pieces already equal the target", () => {
    const pieces = new Map<Key, Piece>([["8h", lion]]);

    expect(shouldAnimateTwoStep(pieces, ["8h", "9h", "8h"], `${atOrig} w - 2`)).toBe(false);
  });

  it("rejects a move with no piece at orig", () => {
    expect(shouldAnimateTwoStep(new Map(), move, atDest)).toBe(false);
  });

  it.each([
    ["square", "12/12/12/12/12/12/12/12/5N6/12/12/12"],
    ["role", "12/12/12/12/12/12/12/12/4P7/12/12/12"],
    ["color", "12/12/12/12/12/12/12/12/4n7/12/12/12"],
    ["extra piece", "12/12/12/12/12/12/12/12/4N6p/12/12/12"],
  ])("rejects a result that differs from the target by %s", (_difference, target) => {
    expect(shouldAnimateTwoStep(new Map([["8h", lion]]), move, target)).toBe(false);
  });

  it("rejects a result with a displayed piece missing from the target", () => {
    const pieces = new Map<Key, Piece>([["8h", lion], ["1a", pawn]]);

    expect(shouldAnimateTwoStep(pieces, move, atDest)).toBe(false);
  });

  it("rejects a two-square move even if it yields the target", () => {
    expect(shouldAnimateTwoStep(new Map([["8h", lion]]), ["8h", "8i"], atDest)).toBe(false);
  });

  it.each([
    ["lionpromoted", "+O"],
    ["eagle", "+D"],
    ["falcon", "+H"],
  ])("recognizes a two-step by %s in the target SFEN", (role, forsyth) => {
    const pieces = new Map<Key, Piece>([["8h", { role, color: "sente" }]]);
    const target = `12/12/12/12/12/12/12/12/4${forsyth}7/12/12/12`;

    expect(shouldAnimateTwoStep(pieces, move, target)).toBe(true);
  });
});
