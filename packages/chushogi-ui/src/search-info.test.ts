// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { createSearchInfoBySeat } from "./search-display";

afterEach(() => document.body.replaceChildren());

it.each([
  ["ja", ["深さ", "評価値", "局面数", "速度"]],
  ["en", ["Depth", "Score", "Nodes", "NPS"]],
] as const)("labels search metrics in %s", async (lang, labels) => {
  // Reload the locale and component so each test can initialize a different display language.
  vi.resetModules();
  const { setLanguage } = await import("./i18n");
  const { createSearchInfo, searchInfoTemplate } = await import("./search-info");
  setLanguage(lang);
  document.body.innerHTML = searchInfoTemplate(["black"]);
  createSearchInfo(document.body, ["black"]).render(createSearchInfoBySeat());

  expect(document.querySelector(".analysis-controls")).toBeNull();
  expect(document.querySelector(".search-columns")?.classList.contains("single-seat")).toBe(true);
  expect(Array.from(document.querySelectorAll("#black-search dt"), (term) => term.textContent)).toEqual(labels);
});
