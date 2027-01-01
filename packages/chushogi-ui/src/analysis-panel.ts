import {
  DEFAULT_ANALYSIS_MULTIPV,
  MAX_ANALYSIS_MULTIPV,
  displayedAnalysisSearch,
  evaluatePlayedMoveRanking,
  firstMoveOfPv,
} from "./analysis";
import type { AnalysisSearchState, AnalysisTarget } from "./analysis";
import { formatOptionalNumber, queryElement } from "./dom";
import { seatName, tr } from "./i18n";
import type { SearchDisplay } from "./search-display";
import type { Seat } from "./seat";

export interface AnalysisSeatOption {
  readonly seat: Seat;
  readonly label: string;
}

export type AnalysisRunState =
  | { readonly kind: "idle" }
  | { readonly kind: "preparing" }
  | { readonly kind: "running"; readonly search: AnalysisSearchState }
  | { readonly kind: "terminal"; readonly reason: string }
  | { readonly kind: "error"; readonly message: string };

export interface AnalysisPanelState {
  readonly active: boolean;
  readonly enabled: boolean;
  readonly controlsHidden?: boolean;
  readonly disabledReason?: string;
  readonly multiPv: number;
  readonly multiPvMax: number;
  readonly seatOptions?: readonly AnalysisSeatOption[];
  readonly selectedSeat?: Seat;
  readonly target?: AnalysisTarget;
  readonly run: AnalysisRunState;
}

export interface AnalysisPanelHandlers {
  onToggle(active: boolean): void;
  onMultiPvChange(multiPv: number): void;
  onSeatChange?(seat: Seat): void;
}

export interface AnalysisPanelView {
  render(state: AnalysisPanelState): void;
}

export function analysisPanelTemplate(options?: { readonly seatSelector?: boolean }): string {
  return `
    <div class="analysis-controls">
      <button class="secondary-button" type="button" id="analysis-toggle" aria-pressed="false" disabled>${tr({ ja: "局面解析", en: "Analyze position" })}</button>
      <label class="field analysis-multipv-field" for="analysis-multipv">
        <span>${tr({ ja: "MultiPV", en: "MultiPV" })}</span>
        <input id="analysis-multipv" type="number" min="1" step="1" inputmode="numeric"
          max="${MAX_ANALYSIS_MULTIPV}" value="${DEFAULT_ANALYSIS_MULTIPV}"
          aria-describedby="analysis-multipv-limit analysis-multipv-error" disabled>
        <small id="analysis-multipv-limit">${multiPvLimit(MAX_ANALYSIS_MULTIPV)}</small>
      </label>
      ${options?.seatSelector ? `
        <label class="field analysis-seat-field">
          <span>${tr({ ja: "解析エンジン", en: "Analysis engine" })}</span>
          <select id="analysis-seat" disabled></select>
        </label>` : ""}
      <small class="field-error" id="analysis-multipv-error" role="alert"></small>
      <p id="analysis-notice" role="status"></p>
    </div>
    <div class="analysis-body" id="analysis-body" hidden>
      <div class="analysis-header">
        <div>
          <h3 id="analysis-target-heading"></h3>
          <p id="analysis-perspective"></p>
        </div>
        <span class="pill" id="analysis-status"></span>
      </div>
      <p class="analysis-played-summary" id="analysis-played-summary"></p>
      <div id="analysis-results" hidden></div>
    </div>`;
}

function multiPvLimit(max: number): string {
  return tr({ ja: `上限 ${max}`, en: `Max ${max}` });
}

export function createAnalysisPanel(root: ParentNode, handlers: AnalysisPanelHandlers): AnalysisPanelView {
  const toggle = queryElement<HTMLButtonElement>("#analysis-toggle", root);
  const multiPvField = queryElement<HTMLElement>(".analysis-multipv-field", root);
  const multiPv = queryElement<HTMLInputElement>("#analysis-multipv", root);
  const limit = queryElement("#analysis-multipv-limit", root);
  const inputError = queryElement("#analysis-multipv-error", root);
  const seatField = root.querySelector<HTMLElement>(".analysis-seat-field");
  const seat = root.querySelector<HTMLSelectElement>("#analysis-seat");
  const notice = queryElement("#analysis-notice", root);
  const body = queryElement<HTMLElement>("#analysis-body", root);
  const heading = queryElement("#analysis-target-heading", root);
  const perspective = queryElement("#analysis-perspective", root);
  const status = queryElement("#analysis-status", root);
  const summary = queryElement("#analysis-played-summary", root);
  const results = queryElement<HTMLElement>("#analysis-results", root);
  let lastCommittedMultiPv: number | undefined;
  let hasInputError = false;
  let metricsList: HTMLDListElement | undefined;
  let pvList: HTMLOListElement | undefined;
  let lastRenderedSearch: SearchDisplay | undefined;
  let lastRenderedPlayedMove: string | undefined;

  function setInputError(message: string): void {
    hasInputError = message !== "";
    inputError.textContent = message;
    multiPv.setAttribute("aria-invalid", String(hasInputError));
  }

  function ensureResultsDom(): { readonly metrics: HTMLDListElement; readonly list: HTMLOListElement } {
    if (metricsList === undefined || pvList === undefined || !results.contains(pvList)) {
      metricsList = createSearchMetrics({ variations: [] });
      pvList = document.createElement("ol");
      pvList.className = "pv-list analysis-pv-list";
      pvList.tabIndex = 0;
      pvList.setAttribute("aria-label", tr({ ja: "読み筋", en: "Principal variations" }));
      results.replaceChildren(metricsList, pvList);
      lastRenderedSearch = undefined;
      lastRenderedPlayedMove = undefined;
    }
    return { metrics: metricsList, list: pvList };
  }

  toggle.addEventListener("click", () => {
    if (!toggle.disabled) handlers.onToggle(toggle.getAttribute("aria-pressed") !== "true");
  });
  multiPv.addEventListener("change", () => {
    if (multiPv.disabled) return;
    const value = multiPv.valueAsNumber;
    const max = Number(multiPv.max);
    if (!Number.isSafeInteger(value) || value < 1 || value > max) {
      setInputError(tr({
        ja: `MultiPV は 1〜${max} の整数で指定してください。`,
        en: `Enter an integer from 1 to ${max} for MultiPV.`,
      }));
      return;
    }
    setInputError("");
    handlers.onMultiPvChange(value);
  });
  seat?.addEventListener("change", () => {
    if (seat.disabled) return;
    const value = seat.value;
    if (value !== "black" && value !== "white") {
      throw new Error(tr({ ja: "解析エンジンの席が不正です。", en: "Invalid analysis engine seat." }));
    }
    handlers.onSeatChange?.(value);
  });

  return {
    render({
      active,
      enabled,
      controlsHidden,
      disabledReason,
      multiPv: value,
      multiPvMax,
      seatOptions,
      selectedSeat,
      target,
      run,
    }): void {
      if (!Number.isSafeInteger(multiPvMax) || multiPvMax < 1 || multiPvMax > MAX_ANALYSIS_MULTIPV) {
        throw new RangeError(tr({
          ja: `MultiPV の上限は 1〜${MAX_ANALYSIS_MULTIPV} の整数で指定してください。`,
          en: `The MultiPV maximum must be an integer from 1 to ${MAX_ANALYSIS_MULTIPV}.`,
        }));
      }
      const hideControls = controlsHidden === true;
      if (hideControls && (active || enabled)) {
        throw new Error(tr({
          ja: "局面解析が有効または実行中のまま操作欄を隠すことはできません。",
          en: "Analysis controls cannot be hidden while analysis is enabled or active.",
        }));
      }
      toggle.hidden = multiPvField.hidden = hideControls;
      if (seatField !== null) seatField.hidden = hideControls;
      toggle.disabled = multiPv.disabled = !enabled;
      toggle.setAttribute("aria-pressed", String(active));
      multiPv.max = String(multiPvMax);
      limit.textContent = multiPvLimit(multiPvMax);
      if (!enabled) {
        setInputError("");
        multiPv.value = String(value);
      } else if (multiPv.ownerDocument.activeElement !== multiPv) {
        if (!hasInputError || value !== lastCommittedMultiPv) {
          multiPv.value = String(value);
          setInputError("");
        }
      }
      lastCommittedMultiPv = value;
      if (seat !== null) {
        // Preserve the option elements when only the analysis result has changed.
        const options = seatOptions ?? [];
        if (seat.options.length !== options.length || options.some(({ seat: value, label }, index) =>
          seat.options[index]?.value !== value || seat.options[index]?.textContent !== label
        )) {
          seat.replaceChildren(...options.map(({ seat: value, label }) => new Option(label, value)));
        }
        if (selectedSeat === undefined) seat.selectedIndex = -1;
        else seat.value = selectedSeat;
        seat.disabled = !enabled || options.length === 0;
      }
      const offError = !active && run.kind === "error";
      notice.textContent = offError ? run.message : disabledReason ?? "";
      notice.classList.toggle("error", offError);
      body.hidden = !active;

      if (target === undefined) {
        heading.textContent = "";
        perspective.textContent = "";
      } else {
        const side = seatName(target.sideToMove);
        const { ply } = target;
        heading.textContent = ply === 0
          ? tr({ ja: `開始局面・${side}の1手目候補`, en: `Start position · Move 1 candidates (${side})` })
          : tr({ ja: `${ply}手目終了後・${side}の${ply + 1}手目候補`, en: `After move ${ply} · Move ${ply + 1} candidates (${side})` });
        perspective.textContent = tr({ ja: `手番側視点（${side}）`, en: `Side-to-move perspective (${side})` });
      }

      summary.classList.toggle("error", run.kind === "error");
      results.hidden = !active || run.kind !== "running";
      switch (run.kind) {
        case "idle":
          status.textContent = tr({ ja: "待機中", en: "Idle" });
          summary.textContent = "";
          break;
        case "preparing":
          status.textContent = tr({ ja: "準備中", en: "Preparing" });
          summary.textContent = tr({ ja: "解析を準備中…", en: "Preparing analysis…" });
          break;
        case "terminal":
          status.textContent = tr({ ja: "終局", en: "Terminal" });
          summary.textContent = tr({
            ja: `終局局面のため解析できません（${run.reason}）`,
            en: `Terminal position cannot be analyzed (${run.reason})`,
          });
          break;
        case "error":
          status.textContent = tr({ ja: "エラー", en: "Error" });
          summary.textContent = run.message;
          break;
        case "running": {
          const { search, updating } = displayedAnalysisSearch(run.search);
          status.textContent = updating
            ? tr({ ja: "更新中", en: "Updating" })
            : tr({ ja: "解析中", en: "Analyzing" });
          summary.textContent = playedMoveSummary(run.search, target);
          if (active) {
            const { metrics, list } = ensureResultsDom();
            if (lastRenderedSearch !== search || lastRenderedPlayedMove !== target?.canonicalPlayedMove) {
              updateSearchMetrics(metrics, search);
              updateVariationList(list, search, target?.canonicalPlayedMove);
              lastRenderedSearch = search;
              lastRenderedPlayedMove = target?.canonicalPlayedMove;
            }
            return;
          }
          break;
        }
      }
      if (pvList !== undefined) {
        pvList.replaceChildren();
        lastRenderedSearch = undefined;
        lastRenderedPlayedMove = undefined;
      }
    },
  };
}

function playedMoveSummary(search: AnalysisSearchState, target: AnalysisTarget | undefined): string {
  const ranking = evaluatePlayedMoveRanking(search, target?.canonicalPlayedMove);
  if (ranking.kind === "none") {
    return tr({ ja: "この局面からの実戦手はありません。", en: "No played move from this position." });
  }
  if (target?.playedMove === undefined) {
    throw new Error(tr({ ja: "実戦手の表示表記がありません。", en: "Missing the played move's display notation." }));
  }
  const move = target.playedMove;
  const nextPly = target.ply + 1;
  const prefix = tr({ ja: `実戦の${nextPly}手目 ${move}：`, en: `Played move ${nextPly} (${move}): ` });
  switch (ranking.kind) {
    case "ranked": {
      const { rank, score, provisional } = ranking;
      const scoreText = score === undefined ? "" : tr({ ja: `（${score}）`, en: ` (${score})` });
      const provisionalText = provisional ? tr({ ja: "（確認中）", en: " (checking)" }) : "";
      return prefix + tr({ ja: `${rank}位`, en: `#${rank}` }) + scoreText + provisionalText;
    }
    case "outside":
      return prefix + tr({
        ja: `今回の上位${ranking.topCount}候補に含まれず`,
        en: `outside top ${ranking.topCount}`,
      });
    case "checking":
      return prefix + tr({ ja: "順位を確認中…", en: "checking rank…" });
  }
}

/** @internal Shared with the per-seat search information card. */
export function createSearchMetrics(info: SearchDisplay): HTMLDListElement {
  const values: readonly [string, string][] = [
    [tr({ ja: "深さ", en: "Depth" }), formatOptionalNumber(info.depth)],
    [tr({ ja: "評価値", en: "Score" }), info.score ?? "—"],
    [tr({ ja: "局面数", en: "Nodes" }), formatOptionalNumber(info.nodes)],
    [tr({ ja: "速度", en: "NPS" }), formatOptionalNumber(info.nps)],
  ];
  const list = document.createElement("dl");
  list.className = "search-grid";
  for (const [label, value] of values) {
    const row = document.createElement("div");
    const term = document.createElement("dt");
    term.textContent = label;
    const description = document.createElement("dd");
    description.className = "numeric";
    description.textContent = value;
    row.append(term, description);
    list.append(row);
  }
  return list;
}

function updateSearchMetrics(list: HTMLDListElement, info: SearchDisplay): void {
  const values = [
    formatOptionalNumber(info.depth),
    info.score ?? "—",
    formatOptionalNumber(info.nodes),
    formatOptionalNumber(info.nps),
  ];
  const descriptions = list.querySelectorAll("dd");
  for (const [index, value] of values.entries()) {
    const cell = descriptions[index];
    if (cell !== undefined) cell.textContent = value;
  }
}

function updateVariationList(
  variations: HTMLOListElement,
  search: SearchDisplay,
  canonicalPlayedMove: string | undefined,
): void {
  const scrollTop = variations.scrollTop;
  const rows: HTMLLIElement[] = [];
  for (const { rank, score, pv } of search.variations) {
    const row = document.createElement("li");
    row.value = rank;
    row.textContent = tr({ ja: `${score ?? "—"}　${pv}`, en: `${score ?? "—"} ${pv}` });
    if (canonicalPlayedMove !== undefined && firstMoveOfPv(pv) === canonicalPlayedMove) {
      row.classList.add("played-move");
      const badge = document.createElement("span");
      badge.className = "played-move-badge";
      badge.textContent = tr({ ja: "実戦手", en: "Played" });
      row.append(badge);
    }
    rows.push(row);
  }
  variations.replaceChildren(...rows);
  variations.scrollTop = scrollTop;
}
