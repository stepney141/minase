import { describe, expect, it } from "vitest";

import { stepInput } from "./input-machine";
import type { InputState } from "./input-machine";
import { parseMoveCandidates } from "./move-candidates";

const idle = { kind: "idle" } as const;

describe("input machine", () => {
  it("submits a plain move", () => {
    const result = stepInput(
      idle,
      { type: "moved", orig: "6i", dest: "6h", promote: false },
      parseMoveCandidates(["6i6h"]),
    );

    expect(result).toEqual({
      state: idle,
      effect: { type: "submit", usi: "6i6h" },
    });
  });

  it("submits a promoted move with a trailing plus", () => {
    const result = stepInput(
      idle,
      { type: "moved", orig: "1c", dest: "1b", promote: true },
      parseMoveCandidates(["1c1b+"]),
    );

    expect(result.effect).toEqual({ type: "submit", usi: "1c1b+" });
  });

  it("selects the available destinations after a lion's first step", () => {
    const result = stepInput(
      idle,
      { type: "moved", orig: "8h", dest: "9h", promote: false },
      parseMoveCandidates(["8h9h8i", "8h9h8h"]),
    );

    expect(result).toEqual({
      state: { kind: "awaitingSecondStep", from: "8h", mid: "9h" },
      effect: {
        type: "selectSecondStep",
        mid: "9h",
        dests: ["8i", "8h"],
      },
    });
  });

  it("submits a lion's second step", () => {
    const state: InputState = {
      kind: "awaitingSecondStep",
      from: "8h",
      mid: "9h",
    };

    expect(
      stepInput(
        state,
        { type: "moved", orig: "9h", dest: "8i", promote: false },
        parseMoveCandidates(["8h9h8i"]),
      ),
    ).toEqual({
      state: idle,
      effect: { type: "submit", usi: "8h9h8i" },
    });
  });

  it("submits a legal single-step move when the middle square is unselected", () => {
    const state: InputState = {
      kind: "awaitingSecondStep",
      from: "8h",
      mid: "9h",
    };

    expect(
      stepInput(
        state,
        { type: "unselect", key: "9h" },
        parseMoveCandidates(["8h9h", "8h9h8i"]),
      ),
    ).toEqual({
      state: idle,
      effect: { type: "submit", usi: "8h9h" },
    });
  });

  it("restores the board when stopping on the middle square is illegal", () => {
    const state: InputState = {
      kind: "awaitingSecondStep",
      from: "8h",
      mid: "9h",
    };

    expect(
      stepInput(
        state,
        { type: "unselect", key: "9h" },
        parseMoveCandidates(["8h9h8i"]),
      ),
    ).toEqual({ state: idle, effect: { type: "restore" } });
  });

  it("restores the board and becomes idle after selecting outside the second-step choices", () => {
    const state: InputState = {
      kind: "awaitingSecondStep",
      from: "8h",
      mid: "9h",
    };

    expect(
      stepInput(
        state,
        { type: "select", key: "7g" },
        parseMoveCandidates(["8h9h8i"]),
      ),
    ).toEqual({ state: idle, effect: { type: "restore" } });
  });

  it.each(["9h", "8i"] as const)(
    "keeps waiting when selecting the middle square or a candidate: %s",
    (key) => {
      const state: InputState = {
        kind: "awaitingSecondStep",
        from: "8h",
        mid: "9h",
      };

      expect(
        stepInput(
          state,
          { type: "select", key },
          parseMoveCandidates(["8h9h8i"]),
        ),
      ).toEqual({ state, effect: { type: "none" } });
    },
  );

  it.each([
    { type: "select", key: "6i" },
    { type: "unselect", key: "6i" },
  ] as const)("ignores $type while idle", (event) => {
    expect(stepInput(idle, event, [])).toEqual({
      state: idle,
      effect: { type: "none" },
    });
  });
});
