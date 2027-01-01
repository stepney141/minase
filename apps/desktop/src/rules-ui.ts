export const RULE_PRESETS = ["JCSA", "lishogi", "hachu"] as const;
export type RulePresetName = (typeof RULE_PRESETS)[number];

export type LionCounterOption =
  | "lion-counter:protected"
  | "lion-counter:protected-non-lion"
  | "lion-counter:unconditional-non-lion";

export type PromotionOption =
  | "promotion:standard"
  | "promotion:one-move-recovery"
  | "promotion:zone-with-entry-delay";

export type RepetitionOption =
  | "repetition:fourfold-draw"
  | "repetition:forbid-any"
  | "repetition:forbid-fourth";

export type ExhaustionOption =
  | "exhaustion:standard"
  | "exhaustion:none"
  | "exhaustion:immediate-bare-king";

export const RULE_MODIFIERS = [
  "kirin-promotion-recapture",
  "per-step-protection",
  "lance-last-rank-rescue",
  "go-between-last-rank-rescue",
  "deferred-pawn-last-rank-only",
  "forced-last-rank-promotion",
  "royal-capture-only",
] as const;
export type RuleModifierOption = (typeof RULE_MODIFIERS)[number];

export interface RuleSelection {
  readonly lionCounter: LionCounterOption;
  readonly promotion: PromotionOption;
  readonly repetition: RepetitionOption;
  readonly exhaustion: ExhaustionOption;
  readonly modifiers: ReadonlySet<RuleModifierOption>;
}

export interface RuleSelectorView {
  setCanonicalRules(canonical: string): void;
  setDisabled(disabled: boolean): void;
  currentExpression(): string;
}

const groups = [
  ["lion-counter:protected", "lion-counter:protected-non-lion", "lion-counter:unconditional-non-lion"],
  ["promotion:standard", "promotion:one-move-recovery", "promotion:zone-with-entry-delay"],
  ["repetition:fourfold-draw", "repetition:forbid-any", "repetition:forbid-fourth"],
  ["exhaustion:standard", "exhaustion:none", "exhaustion:immediate-bare-king"],
] as const;

export function applyRulePreset(preset: RulePresetName): RuleSelection {
  switch (preset) {
    case "JCSA": return { lionCounter: groups[0][0], promotion: groups[1][0], repetition: groups[2][0], exhaustion: groups[3][0], modifiers: new Set() };
    case "lishogi": return { lionCounter: groups[0][2], promotion: groups[1][0], repetition: groups[2][0], exhaustion: groups[3][2], modifiers: new Set(["kirin-promotion-recapture", "lance-last-rank-rescue", "royal-capture-only"]) };
    case "hachu": return { lionCounter: groups[0][2], promotion: groups[1][0], repetition: groups[2][1], exhaustion: groups[3][1], modifiers: new Set(["per-step-protection", "deferred-pawn-last-rank-only", "forced-last-rank-promotion", "royal-capture-only"]) };
  }
}

export function parseCanonicalRules(canonical: string): RuleSelection {
  const tokens = canonical.split("+");
  function group<T extends string>(options: readonly T[]): T {
    const matched = options.filter(option => tokens.includes(option));
    if (matched.length !== 1) throw new Error(`Invalid rule group: ${options[0]}`);
    return matched[0];
  }
  const selection = { lionCounter: group(groups[0]), promotion: group(groups[1]), repetition: group(groups[2]), exhaustion: group(groups[3]), modifiers: new Set(RULE_MODIFIERS.filter(option => tokens.includes(option))) };
  if (formatRulesExpression(selection) !== canonical) throw new Error(`Noncanonical rules: ${canonical}`);
  return selection;
}

export function formatRulesExpression(selection: RuleSelection): string {
  const modifiers = RULE_MODIFIERS.filter(option => selection.modifiers.has(option));
  return [
    selection.lionCounter, ...modifiers.filter(option => RULE_MODIFIERS.indexOf(option) < 2),
    selection.promotion, ...modifiers.filter(option => RULE_MODIFIERS.indexOf(option) >= 2 && RULE_MODIFIERS.indexOf(option) < 6),
    selection.repetition, selection.exhaustion, ...modifiers.filter(option => option === "royal-capture-only"),
  ].join("+");
}

export function matchingPreset(selection: RuleSelection): RulePresetName | "custom" {
  return RULE_PRESETS.find(preset => formatRulesExpression(applyRulePreset(preset)) === formatRulesExpression(selection)) ?? "custom";
}

export function createRuleSelector(container: HTMLElement, initialCanonical: string, onChange: (expression: string) => void): RuleSelectorView {
  let selection = parseCanonicalRules(initialCanonical);
  function select(options: readonly string[], label: string): HTMLSelectElement {
    const control = document.createElement("select");
    control.setAttribute("aria-label", label);
    for (const value of options) control.add(new Option(value, value));
    const wrapper = document.createElement("label");
    wrapper.append(label, control);
    container.append(wrapper);
    return control;
  }
  const preset = select([...RULE_PRESETS, "custom"], "Preset");
  preset.dataset.rulePreset = "";
  const fields = groups.map(group => {
    const name = group[0].split(":")[0];
    const control = select(group, name);
    control.dataset.ruleGroup = name;
    return control;
  });
  const checks = RULE_MODIFIERS.map(name => {
    const input = document.createElement("input");
    input.type = "checkbox";
    input.dataset.ruleModifier = name;
    const label = document.createElement("label");
    label.append(input, name);
    container.append(label);
    return input;
  });
  function render(): void {
    preset.value = matchingPreset(selection);
    [selection.lionCounter, selection.promotion, selection.repetition, selection.exhaustion].forEach((value, index) => fields[index].value = value);
    checks.forEach((input, index) => input.checked = selection.modifiers.has(RULE_MODIFIERS[index]));
  }
  function changed(): void {
    selection = {
      lionCounter: fields[0].value as LionCounterOption,
      promotion: fields[1].value as PromotionOption,
      repetition: fields[2].value as RepetitionOption,
      exhaustion: fields[3].value as ExhaustionOption,
      modifiers: new Set(RULE_MODIFIERS.filter((_, i) => checks[i].checked)),
    };
    render();
    onChange(formatRulesExpression(selection));
  }
  preset.addEventListener("change", () => {
    const next = RULE_PRESETS.find(value => value === preset.value);
    if (next === undefined) { render(); return; }
    selection = applyRulePreset(next);
    render();
    onChange(formatRulesExpression(selection));
  });
  for (const control of [...fields, ...checks]) control.addEventListener("change", changed);
  render();
  return {
    setCanonicalRules(canonical) { selection = parseCanonicalRules(canonical); render(); },
    setDisabled(disabled) { for (const control of [preset, ...fields, ...checks]) control.disabled = disabled; },
    currentExpression() { return formatRulesExpression(selection); },
  };
}
