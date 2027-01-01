import { seatName, tr } from "./i18n";
import type { Seat } from "./seat";

const evalScoreFormatter = new Intl.NumberFormat("ja-JP");

export const EVAL_GRAPH_MIN_LIMIT = 3_000;
export const EVAL_GRAPH_LIMIT_STEP = 3_000;

export type EvalGraphPoint = {
  readonly ply: number;
  readonly seat: Seat;
  readonly value: number;
  readonly display: string;
} & (
  | { readonly kind: "cp" }
  | { readonly kind: "mate"; readonly sign: 1 | -1 }
);

export interface EvalGraphDatum {
  readonly x: number;
  readonly y: number;
}

export function createEvalGraphPoints(
  evals: readonly (string | undefined)[],
  firstSeat: Seat,
): readonly EvalGraphPoint[] {
  const points: EvalGraphPoint[] = [];
  for (const [index, score] of evals.entries()) {
    if (score === undefined) {
      continue;
    }
    const match = /^(cp|mate) ([+-]?\d+)$/.exec(score);
    if (match === null) {
      throw new Error(tr({ ja: `評価値の形式が不正です: ${score}`, en: `Invalid evaluation format: ${score}` }));
    }
    const kind = match[1];
    const scoreText = match[2];
    if (
      (kind !== "cp" && kind !== "mate") ||
      scoreText === undefined ||
      (kind === "cp" && scoreText.startsWith("+"))
    ) {
      throw new Error(tr({ ja: `評価値の形式が不正です: ${score}`, en: `Invalid evaluation format: ${score}` }));
    }
    const scoreValue = Number(scoreText);
    const seat = index % 2 === 0 ? firstSeat : firstSeat === "black" ? "white" : "black";
    if (kind === "mate") {
      if (scoreValue === 0 && !/^[+-]/.test(scoreText)) {
        continue;
      }
      let sign: 1 | -1 = scoreText.startsWith("-") ? -1 : 1;
      if (seat === "white") {
        sign = sign === 1 ? -1 : 1;
      }
      const magnitude = Math.abs(scoreValue);
      points.push({
        ply: index + 1,
        seat,
        kind,
        sign,
        value: magnitude === 0 ? 0 : sign * magnitude,
        display: `mate ${sign === 1 ? "+" : "-"}${evalScoreFormatter.format(magnitude)}`,
      });
      continue;
    }
    const normalizedScoreValue = seat === "black" ? scoreValue : -scoreValue;
    const signedScore = `${normalizedScoreValue >= 0 ? "+" : ""}${evalScoreFormatter.format(
      normalizedScoreValue,
    )}`;
    points.push({
      ply: index + 1,
      seat,
      kind,
      value: normalizedScoreValue,
      display: signedScore,
    });
  }
  return points;
}

export function getEvalGraphLimit(
  points: readonly EvalGraphPoint[],
): number {
  const maxCp = points.reduce(
    (maximum, point) =>
      point.kind === "cp" ? Math.max(maximum, Math.abs(point.value)) : maximum,
    0,
  );
  return Math.max(
    EVAL_GRAPH_MIN_LIMIT,
    Math.ceil(maxCp / EVAL_GRAPH_LIMIT_STEP) * EVAL_GRAPH_LIMIT_STEP,
  );
}

export function createEvalGraphSegments(
  points: readonly EvalGraphPoint[],
  totalPly: number,
  seat: Seat,
  limit: number,
  firstSeat: Seat,
): readonly (readonly EvalGraphDatum[])[] {
  const pointsByPly = new Map(points.map((point) => [point.ply, point]));
  const segments: EvalGraphDatum[][] = [];
  let segment: EvalGraphDatum[] = [];
  const firstPly = seat === firstSeat ? 1 : 2;
  for (let ply = firstPly; ply <= totalPly; ply += 2) {
    const point = pointsByPly.get(ply);
    if (point === undefined) {
      if (segment.length > 0) {
        segments.push(segment);
        segment = [];
      }
      continue;
    }
    const y =
      point.kind === "cp"
        ? point.value
        : point.sign * limit;
    segment.push({ x: ply, y });
  }
  if (segment.length > 0) {
    segments.push(segment);
  }
  return segments;
}

export function nearestEvalGraphPly(value: number, maxPly: number): number {
  return Math.max(0, Math.min(maxPly, Math.round(value)));
}

export function prependLoadedEvaluations(
  evals: readonly (string | undefined)[],
  loadedPlyCount: number,
): readonly (string | undefined)[] {
  return loadedPlyCount === 0
    ? evals
    : [...Array<undefined>(loadedPlyCount).fill(undefined), ...evals];
}

export function formatEvalGraphSelection(
  points: readonly EvalGraphPoint[],
  selectedPly: number,
): string {
  const point = points.find(({ ply }) => ply === selectedPly);
  return point === undefined
    ? tr({ ja: `${selectedPly}手目・評価値なし`, en: `Move ${selectedPly} · No evaluation` })
    : tr({
        ja: `${selectedPly}手目・${seatName(point.seat)}・${point.display}`,
        en: `Move ${selectedPly} · ${seatName(point.seat)} · ${point.display}`,
      });
}
