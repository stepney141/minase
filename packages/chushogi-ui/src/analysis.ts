import { getDisplayedBoardSfen, getDisplayedPly } from "./kifu";
import type { KifuState } from "./kifu";
import { createSearchDisplay, updateSearchDisplay } from "./search-display";
import type { SearchDisplay, SearchInfo } from "./search-display";
import type { Seat } from "./seat";

export const DEFAULT_ANALYSIS_MULTIPV = 3;
export const MAX_ANALYSIS_MULTIPV = 32;

export function effectiveAnalysisMultiPvMax(engineDeclaredMax?: number): number {
  if (engineDeclaredMax === undefined) return MAX_ANALYSIS_MULTIPV;
  if (!Number.isSafeInteger(engineDeclaredMax) || engineDeclaredMax < 1) {
    throw new RangeError("The engine's MultiPV maximum must be a positive safe integer.");
  }
  return Math.min(engineDeclaredMax, MAX_ANALYSIS_MULTIPV);
}

export interface AnalysisTarget {
  readonly ply: number;
  readonly baseSfen: string;
  readonly moves: readonly string[];
  readonly expectedBoard: string;
  readonly sideToMove: Seat;
  readonly playedMove?: string;
  readonly canonicalPlayedMove?: string;
}

export function buildAnalysisTarget(
  kifu: KifuState,
  allMoves: readonly string[],
  loadedCanonicalMoves: readonly string[],
): AnalysisTarget {
  if (loadedCanonicalMoves.length !== kifu.loadedPlyCount) {
    throw new RangeError("The numbers of loaded moves and canonical moves do not match.");
  }
  const ply = getDisplayedPly(kifu);
  if (allMoves.length < ply) {
    throw new RangeError(`The move sequence is too short for displayed ply ${ply}.`);
  }
  const [board, side] = getDisplayedBoardSfen(kifu).trim().split(/\s+/, 2);
  if (side !== "b" && side !== "w") {
    throw new Error("The displayed board must specify b or w as the side to move.");
  }
  if (!board) throw new Error("The displayed board is missing its board field.");

  const playedMove = allMoves[ply];
  const canonicalPlayedMove = playedMove === undefined
    ? undefined
    : ply < kifu.loadedPlyCount ? loadedCanonicalMoves[ply] : playedMove;
  if (playedMove !== undefined && canonicalPlayedMove === undefined) {
    throw new Error(`Missing canonical move at ply ${ply + 1}.`);
  }
  return {
    ply,
    baseSfen: kifu.initialBoardSfen,
    moves: allMoves.slice(0, ply),
    expectedBoard: `${board} ${side}`,
    sideToMove: side === "b" ? "black" : "white",
    playedMove,
    canonicalPlayedMove,
  };
}

export interface AnalysisSearchState {
  readonly inProgress: SearchDisplay;
  readonly completed?: SearchDisplay;
}

export function createAnalysisSearchState(): AnalysisSearchState {
  return { inProgress: createSearchDisplay() };
}

export function updateAnalysisSearch(
  state: AnalysisSearchState,
  update: SearchInfo,
  requestedMultiPv: number,
): AnalysisSearchState {
  if (!Number.isSafeInteger(requestedMultiPv) || requestedMultiPv < 1) {
    throw new RangeError("The requested MultiPV must be a positive safe integer.");
  }

  const rank = update.multipv ?? 1;
  let { completed } = state;
  if (update.pv !== undefined && rank === 1 && state.inProgress.variations.length > 0) {
    completed = state.inProgress;
  }
  const { depth: _ignoredDepth, ...withoutDepth } = update;
  const inProgress = updateSearchDisplay(state.inProgress, rank > 1 ? withoutDepth : update);
  if (
    inProgress.variations.length >= requestedMultiPv ||
    (update.pv === undefined && completed !== undefined && state.inProgress === completed)
  ) {
    completed = inProgress;
  }
  return { inProgress, completed };
}

export function firstMoveOfPv(pv: string): string | undefined {
  const [move] = pv.trim().split(/\s+/, 1);
  return move === "" ? undefined : move;
}

export function displayedAnalysisSearch(
  state: AnalysisSearchState,
): { readonly search: SearchDisplay; readonly updating: boolean } {
  if (state.completed !== undefined) {
    return { search: state.completed, updating: state.inProgress !== state.completed };
  }
  return { search: state.inProgress, updating: state.inProgress.variations.length > 0 };
}

export type PlayedMoveRanking =
  | { readonly kind: "none" }
  | { readonly kind: "checking" }
  | { readonly kind: "ranked"; readonly rank: number; readonly score?: string; readonly pv: string; readonly provisional: boolean }
  | { readonly kind: "outside"; readonly topCount: number };

export function evaluatePlayedMoveRanking(
  state: AnalysisSearchState,
  canonicalPlayedMove: string | undefined,
): PlayedMoveRanking {
  if (canonicalPlayedMove === undefined) return { kind: "none" };
  const { search } = displayedAnalysisSearch(state);
  const match = search.variations.find(({ pv }) => firstMoveOfPv(pv) === canonicalPlayedMove);
  const provisional = state.completed === undefined;
  if (match !== undefined) return { kind: "ranked", ...match, provisional };
  return provisional ? { kind: "checking" } : { kind: "outside", topCount: search.variations.length };
}
