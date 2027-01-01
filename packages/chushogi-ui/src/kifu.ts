import { tr } from "./i18n";
import { createSearchInfoBySeat, type SearchDisplay, type SearchInfoBySeat } from "./search-display";
import type { BoardOrientation, Seat } from "./seat";
import type { StartPosition } from "./start-position";

export const DEFAULT_BOARD_ORIENTATION: BoardOrientation = "black";

export interface KifuEntry {
  readonly move: string;
  readonly boardSfen: string;
}

export interface KifuState {
  readonly initialBoardSfen: string;
  readonly loadedPlyCount: number;
  readonly entries: readonly KifuEntry[];
  /** `null` means that the live position follows the latest entry. */
  readonly viewedPly: number | null;
}

export function createKifuState(initialBoardSfen: string): KifuState {
  return {
    initialBoardSfen,
    loadedPlyCount: 0,
    entries: [],
    viewedPly: null,
  };
}

export function createKifuFromStartPosition(
  startPosition: StartPosition,
  boards: readonly string[],
): KifuState {
  const { baseSfen, moves } = startPosition;
  if (moves.length !== boards.length) {
    throw new Error(tr({
      ja: "読み込んだ着手と盤面の数が一致しません。",
      en: "The numbers of loaded moves and board positions do not match.",
    }));
  }
  const initial = createKifuState(baseSfen);
  if (moves.length === 0) return initial;
  return {
    ...initial,
    loadedPlyCount: moves.length,
    entries: boards.map((boardSfen, index) => ({ move: moves[index]!, boardSfen })),
  };
}

export function appendKifuEntry(
  current: KifuState,
  move: string,
  boardSfen: string,
): KifuState {
  return {
    ...current,
    entries: [...current.entries, { move, boardSfen }],
  };
}

export function getKifuFirstSeat(kifu: KifuState): Seat {
  const turn = kifu.initialBoardSfen.split(" ", 2)[1];
  if (turn !== "b" && turn !== "w") {
    throw new Error(tr({
      ja: `起点の手番が不正です: ${kifu.initialBoardSfen}`,
      en: `Invalid side to move for the start position: ${kifu.initialBoardSfen}`,
    }));
  }
  return turn === "b" ? "black" : "white";
}

export interface RecordedSearchView {
  /** 表示している通しの手数。 */
  readonly ply: number;
  readonly searchInfo: SearchInfoBySeat;
  /** 記録を表示している列の出典の通しの手数。対応する対局の手がない座席は持たない。 */
  readonly sourcePly: Readonly<Partial<Record<Seat, number>>>;
}

export function viewRecordedSearches(
  searches: readonly SearchDisplay[],
  kifu: KifuState,
): RecordedSearchView | undefined {
  const ply = kifu.viewedPly;
  if (ply === null) return undefined;

  const searchInfo: Record<Seat, SearchDisplay> = createSearchInfoBySeat();
  const sourcePly: Partial<Record<Seat, number>> = {};
  const firstSeat = getKifuFirstSeat(kifu);
  const secondSeat = firstSeat === "black" ? "white" : "black";
  for (let q = ply; q >= ply - 1 && q > kifu.loadedPlyCount; q -= 1) {
    const search = searches[q - kifu.loadedPlyCount - 1];
    if (search === undefined) {
      throw new Error(tr({ ja: `missing search record for ply ${q}`, en: `Missing search record for move ${q}.` }));
    }
    const seat = q % 2 === 1 ? firstSeat : secondSeat;
    searchInfo[seat] = search;
    sourcePly[seat] = q;
  }
  return { ply, searchInfo, sourcePly };
}

export function viewKifuPly(current: KifuState, ply: number): KifuState {
  if (!Number.isInteger(ply) || ply < 0 || ply > current.entries.length) {
    throw new RangeError(`ply must be between 0 and ${current.entries.length}`);
  }

  return { ...current, viewedPly: ply };
}

export function viewLivePosition(current: KifuState): KifuState {
  return { ...current, viewedPly: null };
}

export function viewPreviousPosition(current: KifuState): KifuState {
  const displayedPly = getDisplayedPly(current);
  return displayedPly === 0 ? current : viewKifuPly(current, displayedPly - 1);
}

export function viewNextPosition(current: KifuState): KifuState {
  if (current.viewedPly === null) {
    return current;
  }

  const nextPly = current.viewedPly + 1;
  return nextPly > current.entries.length
    ? viewLivePosition(current)
    : viewKifuPly(current, nextPly);
}

export function getDisplayedPly(current: KifuState): number {
  return current.viewedPly ?? current.entries.length;
}

export function getDisplayedBoardSfen(current: KifuState): string {
  const displayedPly = getDisplayedPly(current);
  if (displayedPly === 0) {
    return current.initialBoardSfen;
  }

  const entry = current.entries[displayedPly - 1];
  if (entry === undefined) {
    throw new Error(tr({
      ja: `missing board snapshot for ply ${displayedPly}`,
      en: `Missing board snapshot for move ${displayedPly}.`,
    }));
  }

  return entry.boardSfen;
}

export function getDisplayedLastMove(current: KifuState): string | undefined {
  const displayedPly = getDisplayedPly(current);
  return displayedPly === 0 ? undefined : current.entries[displayedPly - 1]?.move;
}

export function isViewingLivePosition(current: KifuState): boolean {
  return current.viewedPly === null;
}

export function flipBoardOrientation(
  orientation: BoardOrientation,
): BoardOrientation {
  return orientation === "black" ? "white" : "black";
}
