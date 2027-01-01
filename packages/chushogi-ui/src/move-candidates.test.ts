import { describe, expect, it } from "vitest";

import {
  firstStepDests,
  hasSingleStep,
  parseMoveCandidate,
  parseMoveCandidates,
  promotionChoice,
  secondStepDests,
} from "./move-candidates";

describe("move candidates", () => {
  it.each([
    [
      "6i6h",
      { usi: "6i6h", from: "6i", to: "6h", promote: false },
    ],
    [
      "10c10d+",
      { usi: "10c10d+", from: "10c", to: "10d", promote: true },
    ],
    [
      "8h9h8i",
      {
        usi: "8h9h8i",
        from: "8h",
        to: "9h",
        second: "8i",
        promote: false,
      },
    ],
    [
      "8h9h8h",
      {
        usi: "8h9h8h",
        from: "8h",
        to: "9h",
        second: "8h",
        promote: false,
      },
    ],
  ])("parses %s", (usi, expected) => {
    expect(parseMoveCandidate(usi)).toEqual(expected);
  });

  it.each([
    "6i6h=",
    "6i6h?",
    "6i6h++",
    "6i",
    "1a2b3c4d",
  ])("rejects invalid move %s", (usi) => {
    expect(() => parseMoveCandidate(usi)).toThrow();
  });

  it("parses a list of candidates", () => {
    expect(parseMoveCandidates(["6i6h", "10c10d+"])).toEqual([
      { usi: "6i6h", from: "6i", to: "6h", promote: false },
      { usi: "10c10d+", from: "10c", to: "10d", promote: true },
    ]);
  });

  it("folds promotion and one-step or two-step variants into unique first destinations", () => {
    const candidates = parseMoveCandidates([
      "1c1b",
      "1c1b+",
      "8h9h",
      "8h9h8i",
      "8h9h8h",
    ]);

    expect(firstStepDests(candidates)).toEqual(
      new Map([
        ["1c", ["1b"]],
        ["8h", ["9h"]],
      ]),
    );
  });

  it("returns unique second destinations, including the origin for igui", () => {
    const candidates = parseMoveCandidates([
      "8h9h8i",
      "8h9h8h",
      "8h9h8i",
      "8h8i7i",
    ]);

    expect(secondStepDests(candidates, "8h", "9h")).toEqual(["8i", "8h"]);
  });

  it("detects only a two-square candidate as a single-step move", () => {
    const candidates = parseMoveCandidates(["8h9h8i", "8h9h"]);

    expect(hasSingleStep(candidates, "8h", "9h")).toBe(true);
    expect(hasSingleStep(candidates, "8h", "8i")).toBe(false);
    expect(
      hasSingleStep(parseMoveCandidates(["8h9h8i"]), "8h", "9h"),
    ).toBe(false);
  });

  it("classifies absent, forced, and optional promotion", () => {
    expect(
      promotionChoice(parseMoveCandidates(["1c1b"]), "1c", "1b"),
    ).toBe("none");
    expect(
      promotionChoice(parseMoveCandidates(["1c1b+"]), "1c", "1b"),
    ).toBe("forced");
    expect(
      promotionChoice(
        parseMoveCandidates(["1c1b", "1c1b+"]),
        "1c",
        "1b",
      ),
    ).toBe("optional");
  });
});
