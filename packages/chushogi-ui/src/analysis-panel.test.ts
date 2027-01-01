// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";

import { createAnalysisSearchState, updateAnalysisSearch } from "./analysis";
import type { AnalysisTarget } from "./analysis";
import type { AnalysisPanelState } from "./analysis-panel";
import { queryElement } from "./dom";
import type { Language } from "./i18n";

const BOARD = "11k/12/12/12/12/12/12/12/12/12/12/K10G";
const TARGET: AnalysisTarget = {
  ply: 0,
  baseSfen: `${BOARD} w - 1`,
  moves: [],
  expectedBoard: `${BOARD} w`,
  sideToMove: "white",
  playedMove: "1a2a=",
  canonicalPlayedMove: "1a2a",
};
const PLAYED_SEARCH = updateAnalysisSearch(
  createAnalysisSearchState(),
  { depth: 8, nodes: 12_345, nps: 4_567, score: "cp -120", pv: "1a2a 1l1k" },
  1,
);

async function setup(language: Language = "ja", seatSelector = false) {
  vi.resetModules();
  const { setLanguage } = await import("./i18n");
  const { analysisPanelTemplate, createAnalysisPanel } = await import("./analysis-panel");
  setLanguage(language);
  document.body.innerHTML = analysisPanelTemplate({ seatSelector });
  const handlers = { onToggle: vi.fn(), onMultiPvChange: vi.fn(), onSeatChange: vi.fn() };
  const panel = createAnalysisPanel(document.body, handlers);
  const state: AnalysisPanelState = {
    active: false, enabled: true, multiPv: 3, multiPvMax: 32, run: { kind: "idle" },
  };
  function render(update: Partial<AnalysisPanelState> = {}) {
    panel.render({ ...state, ...update });
  }
  render();
  return {
    handlers, render,
    toggle: queryElement<HTMLButtonElement>("#analysis-toggle"),
    multiPv: queryElement<HTMLInputElement>("#analysis-multipv"),
    body: queryElement<HTMLElement>("#analysis-body"),
    summary: queryElement("#analysis-played-summary"),
    notice: queryElement("#analysis-notice"),
    results: queryElement<HTMLElement>("#analysis-results"),
  };
}

function textOf(selector: string): string | undefined {
  return queryElement(selector).textContent?.trim();
}

function changeValue(field: HTMLInputElement | HTMLSelectElement, value: string): void {
  field.value = value;
  field.dispatchEvent(new Event("change", { bubbles: true }));
}

afterEach(() => document.body.replaceChildren());

it.each([
  {
    language: "ja", toggle: "局面解析", limit: "上限 32",
    start: "開始局面・後手の1手目候補", next: "12手目終了後・後手の13手目候補",
    perspective: "手番側視点（後手）", status: "解析中", summary: "実戦の1手目 1a2a=：1位（cp -120）",
    metrics: ["深さ", "評価値", "局面数", "速度"], badge: "実戦手",
  },
  {
    language: "en", toggle: "Analyze position", limit: "Max 32",
    start: "Start position · Move 1 candidates (White)", next: "After move 12 · Move 13 candidates (White)",
    perspective: "Side-to-move perspective (White)", status: "Analyzing",
    summary: "Played move 1 (1a2a=): #1 (cp -120)", metrics: ["Depth", "Score", "Nodes", "NPS"], badge: "Played",
  },
] as const)("renders position labels, metrics and the canonical played move in $language", async (labels) => {
  const { render, results } = await setup(labels.language);
  const run = { kind: "running", search: PLAYED_SEARCH } as const;
  render({ active: true, target: TARGET, run });
  expect(textOf("#analysis-toggle")).toBe(labels.toggle);
  expect(textOf("#analysis-multipv-limit")).toBe(labels.limit);
  expect(textOf("#analysis-target-heading")).toBe(labels.start);
  expect(textOf("#analysis-perspective")).toBe(labels.perspective);
  expect(textOf("#analysis-status")).toBe(labels.status);
  expect(textOf("#analysis-played-summary")).toBe(labels.summary);
  expect([...results.querySelectorAll("dt")].map((row) => row.textContent)).toEqual(labels.metrics);
  expect([...results.querySelectorAll("dd")].map((row) => row.textContent)).toEqual(["8", "cp -120", "12,345", "4,567"]);
  expect(queryElement<HTMLLIElement>(".analysis-pv-list li.played-move", results).value).toBe(1);
  expect(textOf(".played-move-badge")).toBe(labels.badge);

  render({ active: true, target: { ...TARGET, ply: 12 }, run });
  expect(textOf("#analysis-target-heading")).toBe(labels.next);
});

it("reports toggle requests and renders the enabled, pressed and visible states", async () => {
  const { render, handlers, toggle, multiPv, body, notice } = await setup();
  expect(toggle.getAttribute("aria-pressed")).toBe("false");
  expect(body.hidden).toBe(true);
  toggle.click();
  expect(handlers.onToggle).toHaveBeenLastCalledWith(true);
  render({ active: true });
  expect(toggle.getAttribute("aria-pressed")).toBe("true");
  expect(body.hidden).toBe(false);
  toggle.click();
  expect(handlers.onToggle).toHaveBeenLastCalledWith(false);
  render({ enabled: false, disabledReason: "対局中です。" });
  expect(toggle.getAttribute("aria-pressed")).toBe("false");
  expect(toggle.disabled).toBe(true);
  expect(multiPv.disabled).toBe(true);
  expect(body.hidden).toBe(true);
  expect(notice.textContent).toBe("対局中です。");
  toggle.click();
  changeValue(multiPv, "5");
  expect(handlers.onToggle).toHaveBeenCalledTimes(2);
  expect(handlers.onMultiPvChange).not.toHaveBeenCalled();
});

it("hides the analysis controls while keeping the notice visible when controlsHidden is true", async () => {
  const { render, toggle, multiPv, notice } = await setup("ja", true);
  const multiPvField = queryElement<HTMLElement>(".analysis-multipv-field");
  const seatField = queryElement<HTMLElement>(".analysis-seat-field");
  const seat = queryElement<HTMLSelectElement>("#analysis-seat");
  expect([toggle.hidden, multiPvField.hidden, seatField.hidden]).toEqual([false, false, false]);

  render({
    active: false,
    enabled: false,
    controlsHidden: true,
    disabledReason: "局面解析は対局終了後に利用できます。",
  });
  expect([toggle.hidden, multiPvField.hidden, seatField.hidden]).toEqual([true, true, true]);
  expect([toggle.disabled, multiPv.disabled, seat.disabled]).toEqual([true, true, true]);
  expect(notice.textContent).toBe("局面解析は対局終了後に利用できます。");

  expect(() => render({ active: false, enabled: true, controlsHidden: true })).toThrow();
  expect(() => render({ active: true, enabled: false, controlsHidden: true })).toThrow();

  render({ active: false, enabled: true, controlsHidden: false });
  expect([toggle.hidden, multiPvField.hidden, seatField.hidden]).toEqual([false, false, false]);
  expect(notice.textContent).toBe("");
});

it.each([
  ["ja", "MultiPV は 1〜8 の整数で指定してください。"],
  ["en", "Enter an integer from 1 to 8 for MultiPV."],
] as const)("validates MultiPV on change and reports errors in %s", async (language, message) => {
  const { render, handlers, multiPv } = await setup(language);
  render({ multiPvMax: 8 });
  expect(multiPv.type).toBe("number");
  expect(multiPv.min).toBe("1");
  expect(multiPv.max).toBe("8");
  expect(multiPv.step).toBe("1");
  expect(multiPv.inputMode).toBe("numeric");
  for (const value of ["0", "9", "1.5", "", "9007199254740992"]) {
    changeValue(multiPv, value);
    expect(textOf("#analysis-multipv-error")).toBe(message);
    expect(multiPv.getAttribute("aria-invalid")).toBe("true");
    expect(handlers.onMultiPvChange).not.toHaveBeenCalled();
  }
  render({ multiPvMax: 8 });
  expect(textOf("#analysis-multipv-error")).toBe(message);
  changeValue(multiPv, "1");
  changeValue(multiPv, "8");
  expect(handlers.onMultiPvChange.mock.calls).toEqual([[1], [8]]);
  expect(textOf("#analysis-multipv-error")).toBe("");
  expect(multiPv.getAttribute("aria-invalid")).toBe("false");
});

it("rejects a malformed MultiPV maximum from the caller", async () => {
  const { render } = await setup();
  expect(() => render({ multiPvMax: NaN })).toThrow(RangeError);
});

it("leaves an in-progress edit alone and synchronizes the value after blur", async () => {
  const { render, handlers, multiPv } = await setup();
  multiPv.focus();
  multiPv.value = "5";
  render({ multiPv: 4 });
  expect(document.activeElement).toBe(multiPv);
  expect(multiPv.value).toBe("5");
  expect(handlers.onMultiPvChange).not.toHaveBeenCalled();
  multiPv.blur();
  render({ multiPv: 4 });
  expect(multiPv.value).toBe("4");
});

it("provides the optional engine seat selector and reports a change of seat", async () => {
  const { render, handlers } = await setup("en", true);
  const seat = queryElement<HTMLSelectElement>("#analysis-seat");
  expect(seat.disabled).toBe(true);
  const seatOptions = [{ seat: "black", label: "Minase (Black)" }, { seat: "white", label: "Minase (White)" }] as const;
  render({ seatOptions });
  expect(seat.selectedIndex).toBe(-1);
  render({ seatOptions, selectedSeat: "white" });
  expect(seat.disabled).toBe(false);
  expect(seat.labels?.[0]?.firstElementChild?.textContent).toBe("Analysis engine");
  expect([...seat.options].map(({ value, text }) => [value, text])).toEqual([
    ["black", "Minase (Black)"], ["white", "Minase (White)"],
  ]);
  expect(seat.value).toBe("white");
  changeValue(seat, "black");
  expect(handlers.onSeatChange).toHaveBeenCalledExactlyOnceWith("black");
  render({ enabled: false, seatOptions, selectedSeat: "white" });
  changeValue(seat, "black");
  expect(seat.disabled).toBe(true);
  expect(handlers.onSeatChange).toHaveBeenCalledOnce();
});

it("preserves scroll position and the played move at rank 25 across result updates", async () => {
  const { render, summary } = await setup();
  let search = createAnalysisSearchState();
  for (let rank = 1; rank <= 25; rank += 1) {
    const pv = rank === 25 ? "1a2a 1l1k" : "1a1b 1a2a";
    search = updateAnalysisSearch(search, { multipv: rank, pv, score: "cp -120" }, 25);
  }
  const state = { active: true, multiPv: 25, target: TARGET, run: { kind: "running", search } } as const;
  render(state);
  const list = queryElement<HTMLOListElement>(".analysis-pv-list");
  expect(list.children).toHaveLength(25);
  expect(list.parentElement?.contains(summary)).toBe(false);
  expect(list.querySelectorAll(".played-move")).toHaveLength(1);
  expect(queryElement<HTMLLIElement>(".played-move", list).value).toBe(25);
  list.scrollTop = 115;
  list.focus();

  search = updateAnalysisSearch(search, { depth: 2, pv: "1a1b" }, 25);
  render({ ...state, run: { kind: "running", search } });
  const updatedList = queryElement<HTMLOListElement>(".analysis-pv-list");
  expect(updatedList).toBe(list);
  expect(document.activeElement).toBe(list);
  expect(updatedList.children).toHaveLength(25);
  expect(updatedList.scrollTop).toBe(115);
  expect(summary.textContent).toBe("実戦の1手目 1a2a=：25位（cp -120）");
  expect(textOf("#analysis-status")).toBe("更新中");
});

it("keeps a rejected MultiPV input and error intact across live re-renders and clears both when committed value changes or disabled", async () => {
  const { render, multiPv } = await setup("en");
  render({ multiPv: 3, multiPvMax: 8 });
  multiPv.focus();
  changeValue(multiPv, "9");
  multiPv.blur();
  expect(textOf("#analysis-multipv-error")).toContain("1 to 8");
  expect(multiPv.getAttribute("aria-invalid")).toBe("true");

  render({ multiPv: 3, multiPvMax: 8 });
  expect(multiPv.value).toBe("9");
  expect(textOf("#analysis-multipv-error")).toContain("1 to 8");
  expect(multiPv.getAttribute("aria-invalid")).toBe("true");

  render({ multiPv: 5, multiPvMax: 8 });
  expect(multiPv.value).toBe("5");
  expect(textOf("#analysis-multipv-error")).toBe("");
  expect(multiPv.getAttribute("aria-invalid")).toBe("false");

  changeValue(multiPv, "0");
  expect(multiPv.getAttribute("aria-invalid")).toBe("true");
  render({ enabled: false, multiPv: 5, multiPvMax: 8 });
  expect(multiPv.value).toBe("5");
  expect(textOf("#analysis-multipv-error")).toBe("");
  expect(multiPv.getAttribute("aria-invalid")).toBe("false");
});

it("distinguishes provisional, checking, outside and absent played moves", async () => {
  const { render, summary } = await setup("en");
  const partial = updateAnalysisSearch(createAnalysisSearchState(), { pv: "1a2a" }, 3);
  function renderSearch(search: typeof partial, target = TARGET): void {
    render({ active: true, target, run: { kind: "running", search } });
  }
  renderSearch(partial);
  expect(summary.textContent).toBe("Played move 1 (1a2a=): #1 (checking)");
  const other = updateAnalysisSearch(createAnalysisSearchState(), { pv: "1a1b" }, 3);
  renderSearch(other);
  expect(summary.textContent).toBe("Played move 1 (1a2a=): checking rank…");
  const next = updateAnalysisSearch(other, { pv: "1a2a" }, 3);
  renderSearch(next);
  expect(summary.textContent).toBe("Played move 1 (1a2a=): outside top 1");
  renderSearch(next, { ...TARGET, playedMove: undefined, canonicalPlayedMove: undefined });
  expect(summary.textContent).toBe("No played move from this position.");
});

it.each([
  ["ja", "解析を準備中…", "終局局面のため解析できません（repetition:fourfold-draw）"],
  ["en", "Preparing analysis…", "Terminal position cannot be analyzed (repetition:fourfold-draw)"],
] as const)("renders preparing, terminal and error messages in %s", async (language, preparing, terminal) => {
  const { render, body, notice, summary, results } = await setup(language);
  render({ active: true, target: TARGET, run: { kind: "running", search: PLAYED_SEARCH } });
  expect(results.hidden).toBe(false);
  render({ active: true, target: TARGET, run: { kind: "preparing" } });
  expect(summary.textContent).toBe(preparing);
  expect(results.hidden).toBe(true);
  render({ active: true, target: TARGET, run: { kind: "terminal", reason: "repetition:fourfold-draw" } });
  expect(summary.textContent).toBe(terminal);
  expect(summary.classList.contains("error")).toBe(false);
  render({ active: true, target: TARGET, run: { kind: "error", message: "Error 42" } });
  expect(summary.textContent).toBe("Error 42");
  expect(summary.classList.contains("error")).toBe(true);
  expect(notice.textContent).toBe("");
  render({ run: { kind: "error", message: "Error 42" } });
  expect(body.hidden).toBe(true);
  expect(notice.textContent).toBe("Error 42");
  expect(notice.classList.contains("error")).toBe(true);
});

it("embeds analysis in the search card and switches the existing columns and kicker together", async () => {
  vi.resetModules();
  const { setLanguage } = await import("./i18n");
  const { createSearchInfo, searchInfoTemplate } = await import("./search-info");
  setLanguage("ja");
  const options = { analysis: true, seatSelector: false };
  const seats = ["black", "white"] as const;
  document.body.innerHTML = searchInfoTemplate(seats, options);
  const card = queryElement(".card.search-card");
  expect(card.querySelector(".analysis-controls")).not.toBeNull();
  expect(card.querySelector("#analysis-seat")).toBeNull();
  expect(card.querySelectorAll(".search-columns > section")).toHaveLength(2);
  const columns = queryElement<HTMLElement>(".search-columns", card);
  const kicker = queryElement<HTMLElement>("#search-kicker", card);
  const view = createSearchInfo(card, seats, options);
  expect([columns.hidden, kicker.hidden]).toEqual([false, false]);
  view.setLiveAnalysisActive(true);
  expect([columns.hidden, kicker.hidden]).toEqual([true, true]);
  view.setLiveAnalysisActive(false);
  expect([columns.hidden, kicker.hidden]).toEqual([false, false]);
});
