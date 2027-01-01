import Chart from "chart.js/auto";
import type { ChartDataset, Plugin } from "chart.js";
import { getRelativePosition } from "chart.js/helpers";

import { numberFormatter, queryElement } from "./dom";
import { seatName, tr } from "./i18n";
import type { Seat } from "./seat";
import {
  EVAL_GRAPH_MIN_LIMIT,
  createEvalGraphPoints,
  createEvalGraphSegments,
  formatEvalGraphSelection,
  getEvalGraphLimit,
  nearestEvalGraphPly,
  prependLoadedEvaluations,
  type EvalGraphDatum,
  type EvalGraphPoint,
} from "./eval-series";
import {
  getDisplayedPly,
  getKifuFirstSeat,
  viewKifuPly,
  viewNextPosition,
  viewPreviousPosition,
  type KifuState,
} from "./kifu";

export const EVAL_BLACK_COLOR = "#1480c9";
export const EVAL_WHITE_COLOR = "#fb7d00";
export const EVAL_CURRENT_COLOR = "#c43b32";
export const EVAL_GRID_COLOR = "#e5dfd6";
export const EVAL_ZERO_GRID_COLOR = "#a99d8b";
export const EVAL_TICK_COLOR = "#71695e";

export interface EvalGraph {
  bindEvalGraphControls(): void;
  render(evals: readonly (string | undefined)[], kifu: KifuState): void;
  resize(): void;
}

export function evalCardTemplate(): string {
  return `
    <section class="card eval-card" aria-labelledby="eval-heading">
      <div class="section-heading compact-heading">
        <div class="eval-heading-main">
          <div>
            <p class="section-kicker">${tr({ ja: `${seatName("black")}視点 cp`, en: `${seatName("black")}'s perspective (cp)` })}</p>
            <h2 id="eval-heading">${tr({ ja: "評価値", en: "Evaluation" })}</h2>
          </div>
          <div class="eval-legend" aria-label="${tr({ ja: "評価値の系列", en: "Evaluation series" })}">
            <span><i class="eval-black-swatch" aria-hidden="true"></i>${seatName("black")}</span>
            <span><i class="eval-white-swatch" aria-hidden="true"></i>${seatName("white")}</span>
          </div>
        </div>
        <p id="eval-selection" class="eval-selection numeric">${formatEvalGraphSelection([], 0)}</p>
      </div>
      <div id="eval-graph" class="eval-graph">
        <canvas id="eval-chart" tabindex="0" aria-label="${tr({
          ja: `手数ごとの${seatName("black")}視点の評価値グラフ。左右矢印キーで局面を移動できます。`,
          en: `Evaluation by move from ${seatName("black")}'s perspective. Use the left and right arrow keys to move between positions.`,
        })}"></canvas>
      </div>
    </section>
  `;
}

export function createEvalGraph(
  root: ParentNode,
  getKifu: () => KifuState,
  navigateTo: (nextKifu: KifuState) => void,
): EvalGraph {
  const canvas = queryElement<HTMLCanvasElement>("#eval-chart", root);
  const selection = queryElement<HTMLElement>("#eval-selection", root);
  const chart = createEvalChart(canvas, () => getDisplayedPly(getKifu()));
  return {
    bindEvalGraphControls(): void {
      bindEvalGraphControls(canvas, chart, getKifu, navigateTo);
    },
    render(evals, kifu): void {
      renderEvalGraph(chart, canvas, selection, evals, kifu);
    },
    resize(): void {
      chart.resize();
      chart.update("none");
    },
  };
}

export function renderEvalGraph(
  evalChart: Chart<"scatter">,
  canvas: HTMLCanvasElement,
  selection: HTMLElement,
  gameEvals: readonly (string | undefined)[],
  kifu: KifuState,
): void {
  const evals = prependLoadedEvaluations(gameEvals, kifu.loadedPlyCount);
  const firstSeat = getKifuFirstSeat(kifu);
  const points = createEvalGraphPoints(evals, firstSeat);
  const limit = getEvalGraphLimit(points);
  const selectedPly = getDisplayedPly(kifu);
  const pointsByPly = new Map(points.map((point) => [point.ply, point]));
  const datasets = [
    ...createEvalDatasets(
      "black",
      EVAL_BLACK_COLOR,
      points,
      pointsByPly,
      evals.length,
      selectedPly,
      limit,
      firstSeat,
    ),
    ...createEvalDatasets(
      "white",
      EVAL_WHITE_COLOR,
      points,
      pointsByPly,
      evals.length,
      selectedPly,
      limit,
      firstSeat,
    ),
  ];
  evalChart.data.datasets.splice(
    0,
    evalChart.data.datasets.length,
    ...datasets,
  );
  evalChart.options.scales = createEvalScales(
    evals.length,
    limit,
    selectedPly,
  );
  evalChart.update("none");
  const selectionText = formatEvalGraphSelection(points, selectedPly);
  selection.textContent = selectionText;
  canvas.setAttribute(
    "aria-label",
    tr({
      ja: `手数ごとの${seatName("black")}視点の評価値グラフ。${selectionText}。左右矢印キーで局面を移動できます。`,
      en: `Evaluation by move from ${seatName("black")}'s perspective. ${selectionText}. Use the left and right arrow keys to move between positions.`,
    }),
  );
}

export function createEvalChart(
  canvas: HTMLCanvasElement,
  currentPly: () => number,
): Chart<"scatter"> {
  return new Chart(canvas, {
    type: "scatter",
    data: { datasets: [] },
    plugins: [createCurrentPositionPlugin(currentPly)],
    options: {
      animation: false,
      responsive: true,
      maintainAspectRatio: false,
      resizeDelay: 100,
      normalized: true,
      events: [],
      scales: createEvalScales(0, EVAL_GRAPH_MIN_LIMIT, 0),
      plugins: {
        legend: { display: false },
        title: { display: false },
        tooltip: { enabled: false },
      },
    },
  });
}

export function createCurrentPositionPlugin(
  currentPly: () => number,
): Plugin<"scatter"> {
  return {
    id: "currentPosition",
    afterDraw(chart): void {
      const xScale = chart.scales.x;
      const { chartArea } = chart;
      if (xScale === undefined || chartArea === undefined) {
        return;
      }
      const { ctx } = chart;
      const x = xScale.getPixelForValue(currentPly());
      ctx.save();
      ctx.beginPath();
      ctx.rect(
        chartArea.left,
        chartArea.top,
        chartArea.width,
        chartArea.height,
      );
      ctx.clip();
      ctx.beginPath();
      ctx.moveTo(x, chartArea.top);
      ctx.lineTo(x, chartArea.bottom);
      ctx.strokeStyle = EVAL_CURRENT_COLOR;
      ctx.lineWidth = 1.5;
      ctx.stroke();
      ctx.restore();
    },
  };
}

export function createEvalDatasets(
  seat: Seat,
  color: string,
  points: readonly EvalGraphPoint[],
  pointsByPly: ReadonlyMap<number, EvalGraphPoint>,
  totalPly: number,
  selectedPly: number,
  limit: number,
  firstSeat: Seat,
): readonly ChartDataset<"scatter">[] {
  return createEvalGraphSegments(points, totalPly, seat, limit, firstSeat).map(
    (data) => ({
      label: seatName(seat),
      data: [...data],
      showLine: true,
      spanGaps: false,
      borderColor: color,
      backgroundColor: color,
      borderWidth: 2,
      borderCapStyle: "round",
      borderJoinStyle: "round",
      tension: 0,
      fill: false,
      pointRadius: (context) => {
        const datum = asScatterDataPoint(context.raw);
        const point = datum === undefined ? undefined : pointsByPly.get(datum.x);
        return point?.kind === "mate" || datum?.x === selectedPly ? 4 : 0;
      },
      pointStyle: (context) => {
        const datum = asScatterDataPoint(context.raw);
        return datum !== undefined && pointsByPly.get(datum.x)?.kind === "mate"
          ? "rectRot"
          : "circle";
      },
      pointBorderColor: (context) => {
        const datum = asScatterDataPoint(context.raw);
        return datum?.x === selectedPly ? EVAL_CURRENT_COLOR : "#ffffff";
      },
      pointBorderWidth: (context) => {
        const datum = asScatterDataPoint(context.raw);
        return datum?.x === selectedPly ? 2.5 : 1.5;
      },
      pointHoverRadius: 0,
      pointHitRadius: 0,
      order: 1,
    }),
  );
}

export function createEvalScales(
  totalPly: number,
  limit: number,
  selectedPly: number,
) {
  return {
    x: {
      type: "linear" as const,
      min: 0,
      max: Math.max(10, totalPly + 10),
      border: { color: EVAL_ZERO_GRID_COLOR },
      grid: { color: EVAL_GRID_COLOR },
      ticks: {
        color: EVAL_TICK_COLOR,
        maxTicksLimit: 7,
        precision: 0,
        callback: (value: string | number) =>
          numberFormatter.format(Number(value)),
      },
      title: {
        display: true,
        text: tr({ ja: "手数", en: "Move number" }),
        color: EVAL_TICK_COLOR,
        font: { weight: 650 },
      },
    },
    y: {
      type: "linear" as const,
      min: -limit,
      max: limit,
      border: {
        color: selectedPly === 0 ? EVAL_CURRENT_COLOR : EVAL_ZERO_GRID_COLOR,
      },
      grid: {
        color: (context: { tick: { value: number } }) =>
          context.tick.value === 0 ? EVAL_ZERO_GRID_COLOR : EVAL_GRID_COLOR,
      },
      ticks: {
        color: EVAL_TICK_COLOR,
        stepSize: limit / 2,
        maxTicksLimit: 5,
        callback: (value: string | number) =>
          formatSignedNumber(Number(value)),
      },
    },
  };
}

export function asScatterDataPoint(
  value: unknown,
): EvalGraphDatum | undefined {
  if (
    typeof value !== "object" ||
    value === null ||
    !("x" in value) ||
    !("y" in value) ||
    typeof value.x !== "number" ||
    typeof value.y !== "number"
  ) {
    return undefined;
  }
  return { x: value.x, y: value.y };
}

export function formatSignedNumber(value: number): string {
  return `${value > 0 ? "+" : ""}${numberFormatter.format(value)}`;
}

export function bindEvalGraphControls(
  canvas: HTMLCanvasElement,
  evalChart: Chart<"scatter">,
  getKifu: () => KifuState,
  navigateTo: (nextKifu: KifuState) => void,
): void {
  canvas.addEventListener("keydown", (event) => {
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      navigateTo(viewPreviousPosition(getKifu()));
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      navigateTo(viewNextPosition(getKifu()));
    }
  });
  canvas.addEventListener("click", (event) => {
    const { x, y } = getRelativePosition(event, evalChart);
    const { left, right, top, bottom } = evalChart.chartArea;
    if (x < left || x > right || y < top || y > bottom) {
      return;
    }
    const xScale = evalChart.scales.x;
    if (xScale === undefined) {
      throw new Error(tr({ ja: "評価値グラフの横軸がありません。", en: "The evaluation graph has no horizontal axis." }));
    }
    const clickedPly = xScale.getValueForPixel(x);
    if (clickedPly === undefined) {
      throw new Error(tr({
        ja: "評価値グラフのクリック位置を手数へ変換できません。",
        en: "Could not determine the move number from the click on the evaluation graph.",
      }));
    }
    const kifu = getKifu();
    const ply = nearestEvalGraphPly(clickedPly, kifu.entries.length);
    canvas.focus({ preventScroll: true });
    navigateTo(viewKifuPly(kifu, ply));
  });
}
