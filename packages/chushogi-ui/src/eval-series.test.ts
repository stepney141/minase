import { describe, expect, it } from "vitest";
import {
  EVAL_GRAPH_MIN_LIMIT,
  createEvalGraphPoints,
  createEvalGraphSegments,
  formatEvalGraphSelection,
  getEvalGraphLimit,
  nearestEvalGraphPly,
  prependLoadedEvaluations,
} from "./eval-series";

describe("evaluation graph", () => {
  it("normalizes each score to Black's perspective", () => {
    expect(createEvalGraphPoints(["cp 125", "cp 200"], "black")).toEqual([
      { ply: 1, seat: "black", kind: "cp", value: 125, display: "+125" },
      { ply: 2, seat: "white", kind: "cp", value: -200, display: "-200" },
    ]);
  });

  it("normalizes a White-first game and splits White's series at a missing score", () => {
    const points = createEvalGraphPoints(["cp 125", "mate 3", undefined, "cp -25", "mate 2"], "white");
    expect(points).toEqual([
      { ply: 1, seat: "white", kind: "cp", value: -125, display: "-125" },
      { ply: 2, seat: "black", kind: "mate", sign: 1, value: 3, display: "mate +3" },
      { ply: 4, seat: "black", kind: "cp", value: -25, display: "-25" },
      { ply: 5, seat: "white", kind: "mate", sign: -1, value: -2, display: "mate -2" },
    ]);
    expect(createEvalGraphSegments(points, 5, "white", 3_000, "white")).toEqual([
      [{ x: 1, y: -125 }],
      [{ x: 5, y: -3_000 }],
    ]);
    expect(createEvalGraphSegments(points, 5, "black", 3_000, "white")).toEqual([
      [{ x: 2, y: 3_000 }, { x: 4, y: -25 }],
    ]);
  });

  it("retains centipawn scores beyond the minimum display range", () => {
    expect(
      createEvalGraphPoints([
        "cp 4000",
        "cp 4000",
        "cp -4000",
        "cp -4000",
      ], "black"),
    ).toEqual([
      {
        ply: 1,
        seat: "black",
        kind: "cp",
        value: 4_000,
        display: "+4,000",
      },
      {
        ply: 2,
        seat: "white",
        kind: "cp",
        value: -4_000,
        display: "-4,000",
      },
      {
        ply: 3,
        seat: "black",
        kind: "cp",
        value: -4_000,
        display: "-4,000",
      },
      {
        ply: 4,
        seat: "white",
        kind: "cp",
        value: 4_000,
        display: "+4,000",
      },
    ]);
  });

  it("normalizes mate scores without assigning a graph limit", () => {
    expect(
      createEvalGraphPoints(["mate 3", "mate 3", "mate -4", "mate -1"], "black"),
    ).toEqual([
      {
        ply: 1,
        seat: "black",
        kind: "mate",
        sign: 1,
        value: 3,
        display: "mate +3",
      },
      {
        ply: 2,
        seat: "white",
        kind: "mate",
        sign: -1,
        value: -3,
        display: "mate -3",
      },
      {
        ply: 3,
        seat: "black",
        kind: "mate",
        sign: -1,
        value: -4,
        display: "mate -4",
      },
      {
        ply: 4,
        seat: "white",
        kind: "mate",
        sign: 1,
        value: 1,
        display: "mate +1",
      },
    ]);
  });

  it.each([
    { score: "mate +0", seat: "black", display: "mate +0", y: 6_000 },
    { score: "mate +0", seat: "white", display: "mate -0", y: -6_000 },
    { score: "mate -0", seat: "black", display: "mate -0", y: -6_000 },
    { score: "mate -0", seat: "white", display: "mate +0", y: 6_000 },
  ] as const)("plots $seat's $score at the correct edge with display $display", ({ score, seat, display, y }) => {
    const evals = seat === "black" ? [score] : [undefined, score];
    const points = createEvalGraphPoints(evals, "black");

    expect(points).toHaveLength(1);
    expect(points[0]?.display).toBe(display);
    expect(createEvalGraphSegments(points, evals.length, seat, 6_000, "black")).toEqual([
      [{ x: evals.length, y }],
    ]);
    expect(getEvalGraphLimit(points)).toBe(3_000);
    expect(formatEvalGraphSelection(points, evals.length)).toBe(
      `${evals.length}手目・${seat === "black" ? "先手" : "後手"}・${display}`,
    );
  });

  it("treats an explicit plus on nonzero mate scores identically to an unsigned score", () => {
    expect(createEvalGraphPoints(["mate +3", "mate +3"], "black")).toEqual(
      createEvalGraphPoints(["mate 3", "mate 3"], "black"),
    );
  });

  it.each(["cp +0", "cp +3", "mate +", "mate --0", "mate +-0", "mate 0.5"])(
    "rejects invalid graph score %s",
    (score) => {
      expect(() => createEvalGraphPoints([score], "black")).toThrow();
    },
  );

  it("treats mate 0 as missing", () => {
    expect(
      createEvalGraphPoints(["mate 0", "mate 0", "cp 30"], "black"),
    ).toEqual([
      {
        ply: 3,
        seat: "black",
        kind: "cp",
        value: 30,
        display: "+30",
      },
    ]);
    const points = createEvalGraphPoints(["mate 0", "mate 0"], "black");
    expect(createEvalGraphSegments(points, 2, "black", 3_000, "black")).toEqual([]);
    expect(createEvalGraphSegments(points, 2, "white", 3_000, "black")).toEqual([]);
  });

  it("skips missing scores without changing their ply or seat", () => {
    expect(createEvalGraphPoints([undefined, "cp 120", "cp 50"], "black")).toEqual([
      { ply: 2, seat: "white", kind: "cp", value: -120, display: "-120" },
      { ply: 3, seat: "black", kind: "cp", value: 50, display: "+50" },
    ]);
  });

  it("expands a symmetric limit in 3000 cp steps and ignores mate scores", () => {
    expect(getEvalGraphLimit(createEvalGraphPoints([], "black"))).toBe(
      EVAL_GRAPH_MIN_LIMIT,
    );
    expect(getEvalGraphLimit(createEvalGraphPoints(["cp 3000"], "black"))).toBe(3_000);
    expect(getEvalGraphLimit(createEvalGraphPoints(["cp 3001"], "black"))).toBe(6_000);
    expect(
      getEvalGraphLimit(createEvalGraphPoints(["cp -12001", "mate -1"], "black")),
    ).toBe(15_000);
  });

  it("keeps missing values as gaps and maps mate scores to the current limit", () => {
    const points = createEvalGraphPoints([
      "cp 120",
      "cp -40",
      undefined,
      "mate -3",
      "cp 240",
    ], "black");

    expect(createEvalGraphSegments(points, 5, "black", 6_000, "black")).toEqual([
      [{ x: 1, y: 120 }],
      [{ x: 5, y: 240 }],
    ]);
    expect(createEvalGraphSegments(points, 5, "white", 6_000, "black")).toEqual([
      [
        { x: 2, y: 40 },
        { x: 4, y: 6_000 },
      ],
    ]);
  });

  it("clamps a clicked x position to the nearest available ply", () => {
    expect(nearestEvalGraphPly(-1, 5)).toBe(0);
    expect(nearestEvalGraphPly(2.6, 5)).toBe(3);
    expect(nearestEvalGraphPly(12, 5)).toBe(5);
  });

  it("formats the selected evaluation and missing values", () => {
    const points = createEvalGraphPoints([
      "cp 4000",
      undefined,
      "mate 3",
    ], "black");

    expect(formatEvalGraphSelection(points, 0)).toBe("0手目・評価値なし");
    expect(formatEvalGraphSelection(points, 1)).toBe(
      "1手目・先手・+4,000",
    );
    expect(formatEvalGraphSelection(points, 2)).toBe("2手目・評価値なし");
    expect(formatEvalGraphSelection(points, 3)).toBe(
      "3手目・先手・mate +3",
    );
  });

  it("adds one missing evaluation per loaded move without changing the game evaluations", () => {
    const gameEvals = Object.freeze(["cp 125", undefined, "mate -3"]);
    expect(prependLoadedEvaluations(gameEvals, 0)).toEqual(["cp 125", undefined, "mate -3"]);
    expect(prependLoadedEvaluations(gameEvals, 2)).toEqual([
      undefined, undefined, "cp 125", undefined, "mate -3",
    ]);
  });
});
