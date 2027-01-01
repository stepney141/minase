// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { queryElement } from "./dom";
import { createRuleSettings, ruleSettingsTemplate } from "./rule-settings-view";

const EMPTY_WASM = "規則の初期値が未設定です。";
const EMPTY_GUI = "規則の初期値が未設定か、座席間で一致していません。";

function mount() {
  document.body.innerHTML = ruleSettingsTemplate();
  const changed = vi.fn();
  return { rules: createRuleSettings(document.body, changed), changed };
}

function activeChips(selector = "#rule-chips"): (string | null)[] {
  return Array.from(document.querySelectorAll(`${selector} .rule-chip`), (chip) => chip.textContent);
}

function preset(id: string): HTMLButtonElement {
  return queryElement(`[data-rule-preset="${id}"]`);
}

function showDetails(): void {
  queryElement<HTMLElement>("#rule-details > summary").click();
}

function expectRuleSet(code: string): void {
  const output = queryElement<HTMLOutputElement>("#rule-set");
  expect(output.value).toBe(code);
  expect(output.textContent).toBe(code);
  expect(activeChips()).toEqual(code === "" ? [] : code.split(","));
}

afterEach(() => document.body.replaceChildren());

it("compares the three presets in order and keeps preset, controls, code chips and custom status in sync", () => {
  const { rules, changed } = mount();
  const cards = Array.from(document.querySelectorAll("[data-rule-preset] strong"), (card) => card.textContent);
  expect(cards).toEqual(["中将棋連盟標準", "Lishogi", "HaChu既定"]);
  expect(preset("federation").textContent).toContain("Lishogi式の4回反復（R1）");
  preset("lishogi").click();
  expect(preset("lishogi").getAttribute("aria-pressed")).toBe("true");
  expectRuleSet("L1,L2,P0,P3,R1,E1,E3");
  expect(activeChips("#rule-summary")).toEqual(["L1", "P0", "R1", "E3"]);
  expect(Array.from(document.querySelectorAll("#rule-chips [data-rule-difference]"), (chip) => chip.textContent))
    .toEqual(["L1", "L2", "P3", "E1", "E3"]);
  expect(queryElement("#rule-match").textContent).toBe("プリセット一致");
  expect(queryElement<HTMLInputElement>("#rule-L2").checked).toBe(true);
  expect(queryElement<HTMLInputElement>('[data-rule-option="L1"]').checked).toBe(true);
  expect(rules.read()).toBe("L1,L2,P0,P3,R1,E1,E3");

  preset("federation").click();
  expectRuleSet("L0,P0,R1,E0");
  expect(document.querySelectorAll("#rule-chips [data-rule-difference]")).toHaveLength(0);
  expect(queryElement<HTMLInputElement>("#rule-L2").checked).toBe(false);
  showDetails();
  expect(queryElement<HTMLDetailsElement>("#rule-details").open).toBe(true);
  queryElement<HTMLInputElement>('[data-rule-option="L0+L4"]').click();
  expectRuleSet("L0,L4,P0,R1,E0");
  expect(rules.read()).toBe("L0,L4,P0,R1,E0");
  expect(queryElement("#rule-tab-lion").textContent).toContain("L0+L4");
  expect(queryElement("#rule-match").textContent).toBe("カスタム構成");
  expect(document.querySelector("[data-rule-preset][aria-pressed=true]")).toBeNull();

  queryElement<HTMLInputElement>("#rule-L2").click();
  expectRuleSet("L0,L2,L4,P0,R1,E0");
  queryElement<HTMLInputElement>("#rule-L2").click();
  queryElement<HTMLInputElement>('[data-rule-option="L0"]').click();
  expectRuleSet("L0,P0,R1,E0");
  expect(preset("federation").getAttribute("aria-pressed")).toBe("true");
  expect(queryElement("#rule-match").textContent).toBe("プリセット一致");
  expect(changed).toHaveBeenCalledTimes(6);
});

it.each([
  ["", EMPTY_WASM, EMPTY_WASM],
  ["", EMPTY_GUI, EMPTY_GUI],
  ["X1", EMPTY_GUI, "未対応または不正な規則コードです: X1"],
])("shows an unselected state and the appropriate error for %j (%s)", (value, emptyMessage, message) => {
  const { rules, changed } = mount();
  preset("federation").click();
  changed.mockClear();
  rules.initialize(value, emptyMessage);
  expectRuleSet("");
  expect(rules.read()).toBe("");
  expect(document.querySelector("[data-rule-preset][aria-pressed=true]")).toBeNull();
  expect(queryElement<HTMLElement>("#rule-details").hidden).toBe(true);
  expect(queryElement("#rule-match").textContent).toBe("未選択");
  expect(queryElement("#rule-set-error").textContent).toBe(`${message} プリセットを選択してください。`);
  expect(changed).toHaveBeenCalledOnce();
  preset("federation").click();
  expect(queryElement("#rule-set-error").textContent).toBe("");
});

it("forces HaChu once, clears the error, and allows viewing all categories under either lock", () => {
  const { rules, changed } = mount();
  rules.initialize("", EMPTY_GUI);
  changed.mockClear();
  rules.render(false, true);
  expectRuleSet("L1,L3,P0,P5,P6,R2,E1,E2");
  expect(rules.read()).toBe("L1,L3,P0,P5,P6,R2,E1,E2");
  expect(changed).toHaveBeenCalledOnce();
  expect(queryElement("#rule-set-error").textContent).toBe("");
  expect(queryElement<HTMLElement>("#rule-hachu-note").hidden).toBe(false);
  expect(queryElement("#rule-hachu-note").textContent).toContain("HaChu側の規則オプションは変更しません。");

  const inputs = Array.from(document.querySelectorAll<HTMLInputElement | HTMLButtonElement>("[data-rule-preset], #rule-options input"));
  expect(inputs).toHaveLength(22);
  expect(inputs.every(({ disabled }) => disabled)).toBe(true);
  expect(preset("hachu").getAttribute("aria-pressed")).toBe("true");
  preset("lishogi").click();
  const details = queryElement<HTMLDetailsElement>("#rule-details");
  showDetails();
  expect(details.open).toBe(true);
  for (const key of ["promotion", "repetition", "exhaustion", "lion"]) {
    const tab = queryElement<HTMLButtonElement>(`#rule-tab-${key}`);
    expect(tab.disabled).toBe(false);
    tab.click();
    expect(tab.getAttribute("aria-selected")).toBe("true");
    const shown = document.querySelectorAll('[role="tabpanel"]:not([hidden])');
    expect(Array.from(shown, ({ id }) => id)).toEqual([`rule-panel-${key}`]);
  }
  showDetails();
  expect(details.open).toBe(false);
  rules.render(true, true);
  expect(changed).toHaveBeenCalledOnce();

  rules.render(true, false);
  expect(queryElement<HTMLElement>("#rule-hachu-note").hidden).toBe(true);
  expect(inputs.every(({ disabled }) => disabled)).toBe(true);
  showDetails();
  const lion = queryElement<HTMLButtonElement>("#rule-tab-lion");
  lion.focus();
  lion.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  expect(document.activeElement?.id).toBe("rule-tab-promotion");
  expect(queryElement("#rule-tab-promotion").getAttribute("aria-selected")).toBe("true");
  expect(queryElement("#rule-panel-promotion").textContent).toContain("最奥段（歩兵・香車・仲人）の特例");
  rules.render(false, false);
  expect(inputs.every(({ disabled }) => !disabled)).toBe(true);
});

it("translates the English view at call time, including the model text and errors", async () => {
  // Reload a fresh module graph to test importing the view before setting the display language.
  vi.resetModules();
  const view = await import("./rule-settings-view");
  const { setLanguage } = await import("./i18n");
  setLanguage("en");
  document.body.innerHTML = view.ruleSettingsTemplate();
  const rules = view.createRuleSettings(document.body, vi.fn());
  expect(queryElement("#rule-match").textContent).toBe("Not selected");
  expect(preset("federation").textContent).toContain("JCSA standard");
  expect(preset("federation").textContent).toContain("Lishogi-style fourfold repetition (R1)");
  rules.initialize("L0,P0,R1", "The initial rules are not set.");
  expect(queryElement("#rule-set-error").textContent).toBe("Specify exactly one Game end rule. Select a preset.");
  rules.initialize("jcsa", "The initial rules are not set.");
  expect(queryElement("#rule-match").textContent).toBe("Preset match");
  expect(queryElement("#rule-tab-promotion").textContent).toContain("Promotion");
  expect(queryElement('[data-rule-option="L0"]').parentElement?.textContent).toContain("Standard");
  expect(document.body.textContent).toContain("Go-Betweens also get an extra chance to promote");
  showDetails();
  queryElement<HTMLInputElement>("#rule-L2").click();
  expect(queryElement("#rule-match").textContent).toBe("Custom configuration");
});
