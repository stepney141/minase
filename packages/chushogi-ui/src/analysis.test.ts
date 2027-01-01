import { expect, it } from "vitest";

import {
  DEFAULT_ANALYSIS_MULTIPV,
  MAX_ANALYSIS_MULTIPV,
  buildAnalysisTarget,
  createAnalysisSearchState,
  displayedAnalysisSearch,
  effectiveAnalysisMultiPvMax,
  evaluatePlayedMoveRanking,
  firstMoveOfPv,
  updateAnalysisSearch,
} from "./analysis";
import { INITIAL_START_POSITION } from "./start-position";
import { appendKifuEntry, createKifuFromStartPosition, createKifuState, viewKifuPly } from "./kifu";

const BOARD = "11k/12/12/12/12/12/12/12/12/12/12/K10G";
const WHITE_BOARD = `${BOARD} w`;
const AFTER_LOADED = "10k1/12/12/12/12/12/12/12/12/12/12/K10G b";
const AFTER_GAME = "10k1/12/12/12/12/12/12/12/12/12/11G/K11 w";
const KIFU = appendKifuEntry(
  createKifuFromStartPosition({ baseSfen: `${WHITE_BOARD} 5f 41 2a`, moves: ["1a2a="] }, [AFTER_LOADED]),
  "1l1k",
  AFTER_GAME,
);

it("uses a MultiPV default of 3 and caps the engine's declared maximum at 32", () => {
  expect(DEFAULT_ANALYSIS_MULTIPV).toBe(3);
  expect(MAX_ANALYSIS_MULTIPV).toBe(32);
  expect(effectiveAnalysisMultiPvMax()).toBe(32);
  expect(effectiveAnalysisMultiPvMax(1)).toBe(1);
  expect(effectiveAnalysisMultiPvMax(32)).toBe(32);
  expect(effectiveAnalysisMultiPvMax(35_856)).toBe(32);
});

it.each([0, -1, 1.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1])("rejects invalid MultiPV values (%s)", (value) => {
  expect(() => effectiveAnalysisMultiPvMax(value)).toThrow(RangeError);
  expect(() => updateAnalysisSearch(createAnalysisSearchState(), { pv: "1a2a" }, value)).toThrow(RangeError);
});

it("extracts the two comparison fields at the standard initial position", () => {
  const { baseSfen } = INITIAL_START_POSITION;
  expect(buildAnalysisTarget(createKifuState(baseSfen), [], [])).toEqual({
    ply: 0,
    baseSfen,
    moves: [],
    expectedBoard: `${baseSfen.split(" ")[0]} b`,
    sideToMove: "black",
  });
});

it.each([`${WHITE_BOARD} - 41`, `${WHITE_BOARD} 5f 41 2a`])(
  "retains the full edited start position and compares its first two fields (%s)",
  (baseSfen) => {
    const target = buildAnalysisTarget(createKifuState(baseSfen), [], []);
    expect(target.baseSfen).toBe(baseSfen);
    expect(target.expectedBoard).toBe(WHITE_BOARD);
    expect(target.sideToMove).toBe("white");
  },
);

it("uses canonical notation for the last loaded move and the stored notation for the next game move", () => {
  const allMoves = ["1a2a=", "1l1k"];
  const canonicalMoves = ["1a2a"];
  const firstTarget = buildAnalysisTarget(viewKifuPly(KIFU, 0), allMoves, canonicalMoves);
  expect(firstTarget).toMatchObject({ ply: 0, moves: [], playedMove: "1a2a=", canonicalPlayedMove: "1a2a" });

  const secondTarget = buildAnalysisTarget(viewKifuPly(KIFU, 1), allMoves, canonicalMoves);
  expect(secondTarget).toMatchObject({
    ply: 1,
    moves: ["1a2a="],
    expectedBoard: AFTER_LOADED,
    sideToMove: "black",
    playedMove: "1l1k",
    canonicalPlayedMove: "1l1k",
  });
  const latestTarget = buildAnalysisTarget(KIFU, allMoves, canonicalMoves);
  expect(latestTarget).toMatchObject({ ply: 2, moves: allMoves, expectedBoard: AFTER_GAME, sideToMove: "white" });
  expect(latestTarget.playedMove).toBeUndefined();
  expect(latestTarget.canonicalPlayedMove).toBeUndefined();

  const ranked = updateAnalysisSearch(createAnalysisSearchState(), { pv: "1a2a 1l1k", score: "cp 80" }, 1);
  expect(evaluatePlayedMoveRanking(ranked, firstTarget.canonicalPlayedMove)).toEqual({
    kind: "ranked", rank: 1, score: "cp 80", pv: "1a2a 1l1k", provisional: false,
  });
});

it("rejects mismatched move counts and invalid displayed turns", () => {
  expect(() => buildAnalysisTarget(KIFU, ["1a2a=", "1l1k"], [])).toThrow(/canonical moves/);
  expect(() => buildAnalysisTarget(KIFU, ["1a2a=", "1l1k"], ["1a2a", "1l1k"])).toThrow(/canonical moves/);
  expect(() => buildAnalysisTarget(KIFU, ["1a2a="], ["1a2a"])).toThrow(/too short/);
  expect(() => buildAnalysisTarget(createKifuState(`${BOARD} x - 1`), [], [])).toThrow(/side to move/);
  expect(() => buildAnalysisTarget(createKifuState(BOARD), [], [])).toThrow(/side to move/);
  const invalidEntry = appendKifuEntry(createKifuState(WHITE_BOARD), "1a2a", `${BOARD} white`);
  expect(() => buildAnalysisTarget(invalidEntry, ["1a2a"], [])).toThrow(/side to move/);
});

it("reads the first move token and treats whitespace-only variations as empty", () => {
  expect(firstMoveOfPv("  1a2a\t1l1k ")).toBe("1a2a");
  expect(firstMoveOfPv("1a2a")).toBe("1a2a");
  expect(firstMoveOfPv(" \t\n")).toBeUndefined();
});

it("shows partial candidates and provisional rank until the first set is complete", () => {
  const empty = createAnalysisSearchState();
  expect(displayedAnalysisSearch(empty)).toEqual({ search: { variations: [] }, updating: false });
  expect(evaluatePlayedMoveRanking(empty, undefined)).toEqual({ kind: "none" });
  expect(evaluatePlayedMoveRanking(empty, "1a2a")).toEqual({ kind: "checking" });

  const partial = updateAnalysisSearch(empty, { depth: 2, pv: "1a2a 1l1k" }, 2);
  expect(displayedAnalysisSearch(partial)).toMatchObject({ search: { variations: [{ rank: 1, pv: "1a2a 1l1k" }] }, updating: true });
  expect(evaluatePlayedMoveRanking(partial, "1a2a")).toEqual({
    kind: "ranked", rank: 1, pv: "1a2a 1l1k", provisional: true,
  });
  expect(evaluatePlayedMoveRanking(partial, "1l1k")).toEqual({ kind: "checking" });

  const complete = updateAnalysisSearch(partial, { depth: 2, multipv: 2, pv: "1a1b" }, 2);
  expect(displayedAnalysisSearch(complete)).toMatchObject({
    search: { variations: [{ rank: 1, pv: "1a2a 1l1k" }, { rank: 2, pv: "1a1b" }] }, updating: false,
  });
  expect(evaluatePlayedMoveRanking(complete, "1a2a")).toMatchObject({ kind: "ranked", rank: 1, provisional: false });
});

it("keeps the previous depth's candidates and played-move rank while the next depth is incomplete", () => {
  const first = updateAnalysisSearch(createAnalysisSearchState(), { depth: 2, pv: "1a2a", score: "cp 30" }, 2);
  const complete = updateAnalysisSearch(first, { depth: 2, multipv: 2, pv: "1a1b", score: "cp 10" }, 2);
  const next = updateAnalysisSearch(complete, { depth: 3, pv: "1a1b", score: "cp 60" }, 2);
  expect(displayedAnalysisSearch(next)).toEqual({ search: displayedAnalysisSearch(complete).search, updating: true });
  expect(evaluatePlayedMoveRanking(next, "1a1b")).toEqual({
    kind: "ranked", rank: 2, score: "cp 10", pv: "1a1b", provisional: false,
  });

  const nextComplete = updateAnalysisSearch(next, { depth: 3, multipv: 2, pv: "1a2a", score: "cp 25" }, 2);
  expect(displayedAnalysisSearch(nextComplete)).toMatchObject({ search: { depth: 3, score: "cp 60" }, updating: false });
  expect(evaluatePlayedMoveRanking(nextComplete, "1a1b")).toMatchObject({ kind: "ranked", rank: 1, provisional: false });
});

it("finalizes a short set, as in repetition:fourfold-draw filtering, when the next depth starts and uses its actual size", () => {
  const soleCandidate = updateAnalysisSearch(createAnalysisSearchState(), { depth: 2, pv: "1a2a", score: "mate 1" }, 3);
  expect(evaluatePlayedMoveRanking(soleCandidate, "1a1b")).toEqual({ kind: "checking" });

  const next = updateAnalysisSearch(soleCandidate, { depth: 3, multipv: 1, pv: "1a2a", score: "mate 1" }, 3);
  expect(displayedAnalysisSearch(next)).toMatchObject({
    search: { depth: 2, variations: [{ pv: "1a2a" }] }, updating: true,
  });
  expect(evaluatePlayedMoveRanking(next, "1a1b")).toEqual({ kind: "outside", topCount: 1 });
});

it("updates metrics on the displayed complete set and preserves it while receiving another set", () => {
  const first = updateAnalysisSearch(createAnalysisSearchState(), { depth: 2, pv: "1a2a" }, 2);
  const complete = updateAnalysisSearch(first, { multipv: 2, pv: "1a1b" }, 2);
  const metrics = updateAnalysisSearch(complete, { nodes: 1_500, nps: 500 }, 2);
  expect(displayedAnalysisSearch(metrics)).toEqual({
    search: { ...displayedAnalysisSearch(complete).search, nodes: 1_500, nps: 500 }, updating: false,
  });

  const partial = updateAnalysisSearch(metrics, { depth: 3, pv: "1a1b" }, 2);
  const partialMetrics = updateAnalysisSearch(partial, { nodes: 2_000, nps: 750 }, 2);
  expect(displayedAnalysisSearch(partialMetrics)).toEqual({ search: displayedAnalysisSearch(metrics).search, updating: true });
  const next = updateAnalysisSearch(partialMetrics, { multipv: 2, pv: "1a2a" }, 2);
  expect(displayedAnalysisSearch(next)).toMatchObject({ search: { depth: 3, nodes: 2_000, nps: 750 }, updating: false });
});

it("updates metrics on a complete short set even when the latest request calls for more variations", () => {
  const complete = updateAnalysisSearch(createAnalysisSearchState(), { pv: "1a2a" }, 1);
  const metrics = updateAnalysisSearch(complete, { nps: 250 }, 3);
  expect(displayedAnalysisSearch(metrics)).toMatchObject({ search: { nps: 250 }, updating: false });
});

it("keeps rank 1's depth when lower-ranked variations report a different depth", () => {
  const first = updateAnalysisSearch(createAnalysisSearchState(), { depth: 8, multipv: 1, score: "cp 40", pv: "1a2a" }, 2);
  const complete = updateAnalysisSearch(first, { depth: 3, multipv: 2, score: "cp 10", pv: "1a1b" }, 2);
  expect(displayedAnalysisSearch(complete)).toMatchObject({
    search: { depth: 8, score: "cp 40" },
    updating: false,
  });
});
