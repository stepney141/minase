import type { Seat } from "./seat";

export interface SearchMetrics {
  readonly depth?: number;
  readonly score?: string;
  readonly nodes?: number;
  readonly nps?: number;
}

export interface SearchInfo extends SearchMetrics {
  readonly multipv?: number;
  readonly pv?: string;
}

export interface SearchDisplay extends SearchMetrics {
  readonly variations: readonly {
    readonly rank: number;
    readonly score?: string;
    readonly pv: string;
  }[];
}

export type SearchInfoBySeat = Readonly<Record<Seat, SearchDisplay>>;

export function createSearchDisplay(): SearchDisplay {
  return { variations: [] };
}

export function createSearchInfoBySeat(): SearchInfoBySeat {
  return { black: createSearchDisplay(), white: createSearchDisplay() };
}

export function updateSearchInfo(
  current: SearchInfoBySeat,
  seat: Seat,
  update: SearchInfo,
): SearchInfoBySeat {
  return { ...current, [seat]: updateSearchDisplay(current[seat], update) };
}

export function updateSearchDisplay(current: SearchDisplay, update: SearchInfo): SearchDisplay {
  const { multipv: rank = 1, pv, score, ...metrics } = update;
  let variations = current.variations;
  if (pv !== undefined) {
    const row = { rank, score, pv };
    variations = rank === 1
      ? [row]
      : [...variations.filter((line) => line.rank !== rank), row].sort((a, b) => a.rank - b.rank);
  }
  return {
    ...current,
    ...metrics,
    ...(rank === 1 && score !== undefined ? { score } : {}),
    variations,
  };
}
