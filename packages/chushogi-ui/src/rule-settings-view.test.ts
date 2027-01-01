// @vitest-environment jsdom

import { afterEach, expect, it, vi } from "vitest";
import { createRuleEditor, type RuleEditorOptions } from "./rule-settings-view";
import { applyRulePreset, describeRuleDifferences, formatRulesExpression } from "./rules";

function mount(options: Partial<RuleEditorOptions> = {}) {
  const host = document.createElement("div");
  document.body.append(host);
  const editor = createRuleEditor(host, { initial: applyRulePreset("JCSA"), ...options });
  const select = <T extends HTMLElement = HTMLElement>(selector: string) => host.querySelector<T>(selector)!;
  const presets = () => Array.from(host.querySelectorAll<HTMLButtonElement>("[data-rule-preset]"));
  const pressed = () => Object.fromEntries(presets().map((button) => [button.dataset.rulePreset, button.getAttribute("aria-pressed")]));
  const tab = (group: string) => select<HTMLButtonElement>(`[data-rule-tab="${group}"]`);
  return { host, editor, select, presets, pressed, tab };
}

afterEach(() => document.body.replaceChildren());

it("describes all 19 choices and three presets", () => {
  const { host, presets } = mount();
  const descriptions = Array.from(host.querySelectorAll(".rule-choice"), (choice) => choice.querySelector(".rule-description")?.textContent?.trim());
  expect(descriptions).toEqual(Array.from({ length: 19 }, () => expect.stringMatching(/^[\s\S]{6,}$/u)));
  expect(new Set(descriptions).size).toBe(19);
  expect(host.querySelectorAll('.rule-choice input[type="radio"]')).toHaveLength(12);
  expect(host.querySelectorAll('.rule-choice input[type="checkbox"]')).toHaveLength(7);
  expect(presets().map((button) => button.querySelector("span")?.textContent?.trim())).toEqual([
    expect.stringMatching(/\S/), expect.stringMatching(/\S/), expect.stringMatching(/\S/),
  ]);
});

it("updates the pressed preset before notifying a user change once", () => {
  const onChange = vi.fn(() => pressed());
  const { editor, select, pressed } = mount({ onChange });
  select('[data-rule-preset="lishogi"]').click();
  const expected = { JCSA: "false", lishogi: "true", hachu: "false" };
  expect(editor.read()).toEqual(applyRulePreset("lishogi"));
  expect(pressed()).toEqual(expected);
  expect(onChange.mock.calls).toEqual([[applyRulePreset("lishogi")]]);
  expect(onChange.mock.results[0]?.value).toEqual(expected);
});

it("notifies each radio and checkbox edit and shows custom after leaving a preset", () => {
  const onChange = vi.fn();
  const { editor, select, pressed, tab } = mount({ onChange });
  select<HTMLInputElement>('[data-rule-option="lion-counter:protected-non-lion"]').click();
  const afterRadio = { ...applyRulePreset("JCSA"), lionCounter: "lion-counter:protected-non-lion" };
  expect(editor.read()).toEqual(afterRadio);
  tab("exhaustion").click();
  select<HTMLInputElement>('[data-rule-modifier="royal-capture-only"]').click();
  const afterCheckbox = { ...afterRadio, modifiers: new Set(["royal-capture-only"]) };
  expect(editor.read()).toEqual(afterCheckbox);
  expect(onChange.mock.calls).toEqual([[afterRadio], [afterCheckbox]]);
  expect(pressed()).toEqual({ JCSA: "false", lishogi: "false", hachu: "false" });
  expect(select("[data-rule-draft-preset]").textContent).toBe("カスタム");
});

it("sets the selection and updates category badges without notifying", () => {
  const onChange = vi.fn();
  const { host, editor, pressed } = mount({ onChange });
  const badges = () => Array.from(host.querySelectorAll<HTMLElement>("[data-rule-tab-status]"), (badge) =>
    [badge.dataset.ruleTabStatus, badge.textContent, badge.hasAttribute("data-rule-difference")]);
  const standard = [
    ["lion-counter", "標準", false], ["promotion", "標準", false],
    ["repetition", "標準", false], ["exhaustion", "標準", false],
  ];
  expect(badges()).toEqual(standard);
  const lishogi = applyRulePreset("lishogi");
  editor.set(lishogi);
  expect(editor.read()).toEqual(lishogi);
  expect(pressed()).toEqual({ JCSA: "false", lishogi: "true", hachu: "false" });
  expect(badges()).toEqual([
    ["lion-counter", "変更・+1", true], ["promotion", "特例 +1", true],
    ["repetition", "標準", false], ["exhaustion", "変更・+1", true],
  ]);
  editor.set(applyRulePreset("hachu"));
  expect(badges()).toEqual([
    ["lion-counter", "変更・+1", true], ["promotion", "特例 +2", true],
    ["repetition", "変更", true], ["exhaustion", "変更・+1", true],
  ]);
  editor.set(applyRulePreset("JCSA"));
  expect(badges()).toEqual(standard);
  expect(onChange).not.toHaveBeenCalled();
});

it("renders the current draft differences and copies its canonical expression only when requested", () => {
  const onCopy = vi.fn();
  const { editor, host, select } = mount({ onCopy });
  select('[data-rule-preset="lishogi"]').click();
  expect(Array.from(host.querySelectorAll<HTMLElement>("[data-rule-draft-chips] [data-rule-difference]"), (chip) => chip.dataset.ruleDifference))
    .toEqual(describeRuleDifferences(editor.read()).map((diff) => diff.id));
  const expression = formatRulesExpression(editor.read());
  expect(select("[data-rule-canonical-output]").textContent).toBe(expression);
  select("[data-rule-copy-canonical]").click();
  expect(onCopy.mock.calls).toEqual([[expression]]);
  expect(mount().host.querySelector("[data-rule-copy-canonical]")).toBeNull();
});

it("shows only the selected tab panel when navigating by click or keys", () => {
  const { host, tab } = mount();
  const active = () => Array.from(host.querySelectorAll<HTMLElement>("[data-rule-panel]:not([hidden])"), (panel) => panel.dataset.rulePanel);
  tab("promotion").click();
  expect(active()).toEqual(["promotion"]);
  for (const [from, key, to] of [
    ["promotion", "ArrowRight", "repetition"], ["repetition", "ArrowLeft", "promotion"],
    ["promotion", "Home", "lion-counter"], ["lion-counter", "End", "exhaustion"],
  ] as const) {
    tab(from).dispatchEvent(new KeyboardEvent("keydown", { key }));
    expect(active()).toEqual([to]);
    expect(tab(to).getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tab(to));
  }
});

it("isolates tab relationships and radio selection across editors", () => {
  const first = mount();
  const second = mount();
  const ids = Array.from(document.querySelectorAll("[id]"), (el) => el.id);
  expect(ids).toHaveLength(16);
  expect(new Set(ids).size).toBe(16);
  for (const { host } of [first, second]) {
    for (const attr of ["aria-controls", "aria-labelledby"]) {
      const controls = Array.from(host.querySelectorAll(`[${attr}]`));
      expect(controls.map((el) => host.contains(document.getElementById(el.getAttribute(attr)!)))).toEqual([true, true, true, true]);
    }
  }
  const radioNames = ({ host }: typeof first) => new Set(Array.from(host.querySelectorAll<HTMLInputElement>('input[type="radio"]'), (radio) => radio.name));
  const secondNames = radioNames(second);
  expect([...radioNames(first)].filter((name) => secondNames.has(name))).toEqual([]);
  first.select<HTMLInputElement>('[data-rule-option="lion-counter:protected-non-lion"]').click();
  expect(first.editor.read().lionCounter).toBe("lion-counter:protected-non-lion");
  expect(second.editor.read()).toEqual(applyRulePreset("JCSA"));
  expect(second.select<HTMLInputElement>('[data-rule-option="lion-counter:protected"]').checked).toBe(true);
});

it("disables only editing inputs and restores them on re-enable", () => {
  const { host, editor, select, tab } = mount();
  const disabled = () => host.querySelectorAll("[data-rule-preset]:disabled, input:disabled");
  editor.setDisabled(true);
  expect(disabled()).toHaveLength(22);
  tab("exhaustion").click();
  expect(select('[data-rule-panel="exhaustion"]').hidden).toBe(false);
  tab("exhaustion").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft" }));
  expect(select('[data-rule-panel="repetition"]').hidden).toBe(false);
  const details = select<HTMLDetailsElement>("details");
  details.querySelector("summary")!.click();
  expect(details.open).toBe(true);
  editor.setDisabled(false);
  expect(disabled()).toHaveLength(0);
});

it("loads before language selection and renders the summary and editor in English afterward", async () => {
  // Reload the module graph so the imports run before the language is configured.
  vi.resetModules();
  const { applyRulePreset } = await import("./rules");
  const { createRuleSummary } = await import("./rule-summary");
  const { createRuleEditor } = await import("./rule-settings-view");
  const { setLanguage } = await import("./i18n");
  setLanguage("en");

  const standard = applyRulePreset("JCSA");
  const summaryHost = document.createElement("div");
  const summary = createRuleSummary(summaryHost);
  summary.render({ ...standard, modifiers: new Set(["royal-capture-only"]) });
  expect(summaryHost.querySelector("[data-rule-current-preset]")?.textContent).toBe("Custom");
  summary.render(standard);
  expect(summaryHost.querySelector("[data-rule-current-preset]")?.textContent).toBe("JCSA standard");
  expect(summaryHost.querySelector("[data-rule-standard]")?.textContent).toBe("Standard (no changes)");

  const editorHost = document.createElement("div");
  const editor = createRuleEditor(editorHost, { initial: standard });
  const badges = () => Array.from(editorHost.querySelectorAll("[data-rule-tab-status]"), (badge) => badge.textContent);
  expect(badges()).toEqual(["Standard", "Standard", "Standard", "Standard"]);
  editor.set(applyRulePreset("hachu"));
  expect(badges()).toEqual(["Changed +1", "+2 extra", "Changed", "Changed +1"]);

  expect(editorHost.querySelector('[data-rule-preset="JCSA"] span')?.textContent)
    .toBe("Japan Chu Shogi Association standard rules, using Lishogi-style fourfold repetition.");
  expect(editorHost.querySelector(".rule-choice .rule-description")?.textContent)
    .toBe("Right after a non-Lion captures your Lion, you cannot capture a protected opponent Lion with any piece (except via a valuable double capture).");
});
