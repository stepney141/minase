import { tr } from "./i18n";
import { describeRuleDifferences, matchingPreset, PRESET_METADATA, type RulePresetName, type RuleSelection } from "./rules";

export interface RuleSummaryView {
  render(selection: RuleSelection): void;
}

export function createRuleSummary(
  host: HTMLElement,
  { presetHost = host }: { readonly presetHost?: HTMLElement } = {},
): RuleSummaryView {
  const pill = document.createElement("span");
  pill.className = "pill";
  pill.dataset.ruleCurrentPreset = "";
  const chips = document.createElement("div");
  chips.className = "rule-chips";
  chips.dataset.ruleSummaryChips = "";
  if (presetHost === host) {
    host.replaceChildren(pill, chips);
  } else {
    presetHost.append(pill);
    host.replaceChildren(chips);
  }
  return {
    render(selection) {
      renderPresetPill(pill, matchingPreset(selection));
      renderDifferenceChips(chips, selection);
    },
  };
}

function renderPresetPill(pill: HTMLElement, preset: RulePresetName | "custom"): void {
  pill.textContent = presetBadgeText(preset);
  pill.toggleAttribute("data-rule-difference", preset !== "JCSA");
}

export function presetBadgeText(preset: RulePresetName | "custom"): string {
  if (preset === "custom") return tr({ ja: "カスタム", en: "Custom" });
  const meta = PRESET_METADATA.find((item) => item.id === preset);
  if (meta === undefined) throw new Error(`Unknown rule preset: ${preset}`);
  return tr(meta.label);
}

function renderDifferenceChips(host: HTMLElement, selection: RuleSelection): void {
  const diffs = describeRuleDifferences(selection);
  host.replaceChildren();
  if (diffs.length === 0) {
    const chip = document.createElement("span");
    chip.className = "rule-chip";
    chip.dataset.ruleStandard = "";
    chip.textContent = tr({ ja: "標準（変更なし）", en: "Standard (no changes)" });
    host.append(chip);
    return;
  }
  for (const diff of diffs) {
    const chip = document.createElement("span");
    chip.className = "rule-chip";
    chip.dataset.ruleDifference = diff.id;
    chip.title = `${diff.id} — ${diff.description}`;
    chip.textContent = diff.label;
    host.append(chip);
  }
}

