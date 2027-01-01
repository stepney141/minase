import type { Key } from "shogiground/types";

export interface MoveCandidate {
  readonly usi: string;
  readonly from: Key;
  readonly to: Key;
  readonly second?: Key;
  readonly promote: boolean;
}

export type PromotionChoice = "none" | "forced" | "optional";

const SQUARE = "(?:1[0-2]|[1-9])[a-l]";
const MOVE_PATTERN = new RegExp(`^(${SQUARE})(${SQUARE})(${SQUARE})?(\\+)?$`);

export function parseMoveCandidate(usi: string): MoveCandidate {
  const match = MOVE_PATTERN.exec(usi);
  if (match === null) {
    throw new Error(`Invalid move candidate: ${usi}`);
  }
  const from = match[1];
  const to = match[2];
  if (from === undefined || to === undefined) {
    throw new Error(`Invalid move candidate: ${usi}`);
  }

  const candidate = {
    usi,
    from: from as Key,
    to: to as Key,
    promote: match[4] !== undefined,
  };
  const second = match[3];
  return second === undefined
    ? candidate
    : { ...candidate, second: second as Key };
}

export function parseMoveCandidates(
  moves: readonly string[],
): MoveCandidate[] {
  return moves.map(parseMoveCandidate);
}

export function firstStepDests(
  candidates: readonly MoveCandidate[],
): Map<Key, Key[]> {
  const dests = new Map<Key, Key[]>();
  for (const { from, to } of candidates) {
    const fromDests = dests.get(from);
    if (fromDests === undefined) {
      dests.set(from, [to]);
    } else if (!fromDests.includes(to)) {
      fromDests.push(to);
    }
  }
  return dests;
}

export function secondStepDests(
  candidates: readonly MoveCandidate[],
  from: Key,
  mid: Key,
): Key[] {
  const dests: Key[] = [];
  for (const candidate of candidates) {
    if (
      candidate.from === from &&
      candidate.to === mid &&
      candidate.second !== undefined &&
      !dests.includes(candidate.second)
    ) {
      dests.push(candidate.second);
    }
  }
  return dests;
}

export function hasSingleStep(
  candidates: readonly MoveCandidate[],
  from: Key,
  to: Key,
): boolean {
  return candidates.some(
    (candidate) =>
      candidate.from === from &&
      candidate.to === to &&
      candidate.second === undefined,
  );
}

export function promotionChoice(
  candidates: readonly MoveCandidate[],
  from: Key,
  to: Key,
): PromotionChoice {
  let unpromoted = false;
  let promoted = false;
  for (const candidate of candidates) {
    if (
      candidate.from !== from ||
      candidate.to !== to ||
      candidate.second !== undefined
    ) {
      continue;
    }
    if (candidate.promote) {
      promoted = true;
    } else {
      unpromoted = true;
    }
  }

  if (!promoted) return "none";
  return unpromoted ? "optional" : "forced";
}
