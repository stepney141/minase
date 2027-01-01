// @vitest-environment jsdom
import type Chart from "chart.js/auto";
import { afterEach, expect, it, vi } from "vitest";
import { queryElement } from "./dom";
import { createEvalGraph, evalCardTemplate, renderEvalGraph } from "./eval-graph";
import { appendKifuEntry, createKifuFromStartPosition, createKifuState, viewKifuPly } from "./kifu";

// Chart.js owns canvas sizing; jsdom has no canvas renderer.
vi.mock("chart.js/auto", () => ({
  default: class {
    constructor(private readonly canvas: HTMLCanvasElement) {
      this.resize();
    }

    resize(): void {
      this.canvas.width = this.canvas.parentElement!.clientWidth;
    }

    update(mode?: string): void {
      this.canvas.dataset.updatedMode = mode ?? "";
    }
  },
}));

afterEach(() => document.body.replaceChildren());

const BOARD = "11k/12/12/12/12/12/12/12/12/12/12/K10G";

const BLACK_MOVED = "11k/12/12/12/12/12/12/12/12/12/12/1K9G w";
const WHITE_MOVED = "10k1/12/12/12/12/12/12/12/12/12/12/K10G b";
const BOTH_MOVED = "10k1/12/12/12/12/12/12/12/12/12/12/1K9G";

function graph() {
  const chart = { data: { datasets: [] }, options: {}, update: vi.fn() };
  const canvas = document.createElement("canvas");
  const selection = document.createElement("span");
  return { chart: chart as unknown as Chart<"scatter">, canvas, selection };
}

it("extends the axis through the played moves without drawing any loaded evaluation", () => {
  const { chart, canvas, selection } = graph();
  // Only the graph is under test: repeat a four-ply fixture without adjudication.
  const moves = Array.from({ length: 10 }, () => ["12l11l", "1a2a", "11l12l", "2a1a"]).flat();
  const boards = Array.from({ length: 10 }, () => [
    BLACK_MOVED, `${BOTH_MOVED} b`, WHITE_MOVED.replace(/ b$/, " w"), `${BOARD} b`,
  ]).flat();
  const loaded = createKifuFromStartPosition({ baseSfen: `${BOARD} b - 41`, moves }, boards);
  renderEvalGraph(chart, canvas, selection, [], loaded);
  expect(chart.options.scales?.x?.max).toBeGreaterThanOrEqual(40);
  expect(chart.data.datasets).toEqual([]);
  const first = appendKifuEntry(loaded, "12l11l", BLACK_MOVED);
  const second = appendKifuEntry(first, "1a2a", `${BOTH_MOVED} b`);
  renderEvalGraph(chart, canvas, selection, ["cp 125", "cp 80"], viewKifuPly(second, 17));
  expect(chart.options.scales?.x?.max).toBeGreaterThanOrEqual(42);
  expect(chart.data.datasets.map(({ label, data }) => ({ label, data }))).toEqual([
    { label: "先手", data: [{ x: 41, y: 125 }] },
    { label: "後手", data: [{ x: 42, y: -80 }] },
  ]);
  expect(selection.textContent).toBe("17手目・評価値なし");
});

it.each([
  { turn: "w", loadedMove: "1a2a", loadedBoard: WHITE_MOVED, move: "12l11l", label: "先手", score: 125 },
  { turn: "b", loadedMove: "12l11l", loadedBoard: BLACK_MOVED, move: "1a2a", label: "後手", score: -125 },
] as const)("puts the first game evaluation on ply 2 in the $label series from a $turn origin", ({
  turn, loadedMove, loadedBoard, move, label, score,
}) => {
  const { chart, canvas, selection } = graph();
  const loaded = createKifuFromStartPosition({ baseSfen: `${BOARD} ${turn} - 41`, moves: [loadedMove] }, [loadedBoard]);
  const kifu = appendKifuEntry(loaded, move, `${BOTH_MOVED} ${turn}`);
  renderEvalGraph(chart, canvas, selection, ["cp 125"], kifu);
  expect(chart.data.datasets.map(({ label, data }) => ({ label, data }))).toEqual([
    { label, data: [{ x: 2, y: score }] },
  ]);
});

it("resizes a chart that was created while its panel was hidden", () => {
  document.body.innerHTML = evalCardTemplate();
  const container = queryElement<HTMLElement>("#eval-graph");
  const canvas = queryElement<HTMLCanvasElement>("#eval-chart");
  container.hidden = true;
  Object.defineProperty(container, "clientWidth", { get: () => container.hidden ? 0 : 420 });
  const kifu = createKifuState(`${BOARD} b`);
  const view = createEvalGraph(document.body, () => kifu, vi.fn());
  expect(canvas.width).toBe(0);
  container.hidden = false;

  view.resize();

  expect(canvas.width).toBe(420);
  expect(canvas.dataset.updatedMode).toBe("none");
});
