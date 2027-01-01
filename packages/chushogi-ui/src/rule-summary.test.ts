// @vitest-environment jsdom

import { expect, it } from "vitest";
import { createRuleSummary } from "./rule-summary";
import { applyRulePreset, describeRuleDifferences } from "./rules";

it("replaces the ordered lishogi differences with one standard chip on rendering JCSA", () => {
  const host = document.createElement("div");
  const summary = createRuleSummary(host);
  const pill = host.querySelector("[data-rule-current-preset]")!;
  const differences = () => Array.from(host.querySelectorAll<HTMLElement>("[data-rule-summary-chips] [data-rule-difference]"));

  const lishogi = applyRulePreset("lishogi");
  summary.render(lishogi);
  expect(pill.textContent).toBe("Lishogi");
  expect(pill.hasAttribute("data-rule-difference")).toBe(true);
  expect(differences().map((chip) => chip.dataset.ruleDifference)).toEqual([
    "lion-counter:unconditional-non-lion", "kirin-promotion-recapture", "lance-last-rank-rescue",
    "exhaustion:immediate-bare-king", "royal-capture-only",
  ]);
  expect(differences().map((chip) => chip.textContent?.trim()))
    .toEqual(Array.from({ length: 5 }, () => expect.stringMatching(/\S/)));
  expect(differences().map((chip) => chip.title))
    .toEqual(describeRuleDifferences(lishogi).map(({ id, description }) => `${id} — ${description}`));

  summary.render(applyRulePreset("JCSA"));
  expect(pill.textContent).toBe("JCSA標準");
  expect(pill.hasAttribute("data-rule-difference")).toBe(false);
  expect(differences()).toEqual([]);
  expect(Array.from(host.querySelectorAll("[data-rule-standard]"), (chip) => chip.textContent)).toEqual(["標準（変更なし）"]);
});

it("labels a non-preset selection as custom", () => {
  const host = document.createElement("div");
  const summary = createRuleSummary(host);
  summary.render({ ...applyRulePreset("JCSA"), modifiers: new Set(["royal-capture-only"]) });
  expect(host.querySelector("[data-rule-current-preset][data-rule-difference]")?.textContent).toBe("カスタム");
});

it("puts the preset beside existing content and keeps the chips in the summary host", () => {
  const host = document.createElement("div");
  const presetHost = document.createElement("div");
  const heading = document.createElement("strong");
  heading.textContent = "規則";
  presetHost.append(heading);

  createRuleSummary(host, { presetHost }).render(applyRulePreset("JCSA"));

  expect(presetHost.textContent).toBe("規則JCSA標準");
  expect(host.textContent).toBe("標準（変更なし）");
});
