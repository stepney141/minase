import { tr } from "./i18n";
import {
  applyRulePreset, formatRulesExpression, GROUP_METADATA, groupStatus, matchingPreset,
  MODIFIER_METADATA, PRESET_METADATA, RULE_MODIFIERS,
  type RuleGroupKey, type RuleModifierOption, type RuleSelection,
} from "./rules";
import { createRuleSummary } from "./rule-summary";

export interface RuleEditorOptions {
  readonly initial: RuleSelection;
  readonly onChange?: (selection: RuleSelection) => void;
  readonly onCopy?: (expression: string) => void;
}

export interface RuleEditorView {
  read(): RuleSelection;
  set(selection: RuleSelection): void;
  setDisabled(disabled: boolean): void;
}

let nextEditorId = 0;

export function createRuleEditor(container: HTMLElement, options: RuleEditorOptions): RuleEditorView {
  const prefix = `rule-editor-${++nextEditorId}`;
  let draft = options.initial;

  // Preset cards.
  const presetGroup = document.createElement("div");
  presetGroup.className = "rule-presets";
  presetGroup.setAttribute("role", "group");
  presetGroup.setAttribute("aria-label", tr({ ja: "規則プリセット", en: "Rule presets" }));

  const presetButtons = PRESET_METADATA.map((meta) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "rule-preset";
    button.dataset.rulePreset = meta.id;
    button.setAttribute("aria-pressed", "false");
    const titleEl = document.createElement("strong");
    titleEl.textContent = tr(meta.label);
    const descEl = document.createElement("span");
    descEl.textContent = tr(meta.description);
    button.append(titleEl, descEl);
    button.addEventListener("click", () => {
      draft = applyRulePreset(meta.id);
      notifyChange();
    });
    presetGroup.append(button);
    return { id: meta.id, button };
  });

  // Preview bar inside dialog showing JCSA standard differences + collapsible canonical string.
  const previewBox = document.createElement("div");
  previewBox.className = "rules-preview";

  const previewRow = document.createElement("div");
  previewRow.className = "rules-preview-row";
  const previewLabel = document.createElement("span");
  previewLabel.className = "rules-preview-label";
  previewLabel.textContent = tr({ ja: "JCSA標準との差分", en: "Differences from JCSA" });
  const presetHost = document.createElement("span");
  presetHost.dataset.ruleDraftPreset = "";
  previewRow.append(previewLabel, presetHost);

  const previewChips = document.createElement("div");
  previewChips.dataset.ruleDraftChips = "";
  const preview = createRuleSummary(previewChips, { presetHost });

  const canonicalDetails = document.createElement("details");
  canonicalDetails.className = "rules-canonical";
  const canonicalSummary = document.createElement("summary");
  canonicalSummary.textContent = tr({ ja: "正準表記", en: "Canonical expression" });
  const canonicalRow = document.createElement("div");
  canonicalRow.className = "rules-canonical-row";
  const canonicalCode = document.createElement("code");
  canonicalCode.dataset.ruleCanonicalOutput = "";
  canonicalRow.append(canonicalCode);
  if (options.onCopy !== undefined) {
    const copyBtn = document.createElement("button");
    copyBtn.type = "button";
    copyBtn.className = "secondary-button";
    copyBtn.dataset.ruleCopyCanonical = "";
    copyBtn.textContent = tr({ ja: "コピー", en: "Copy" });
    copyBtn.addEventListener("click", () => options.onCopy?.(formatRulesExpression(draft)));
    canonicalRow.append(copyBtn);
  }
  canonicalDetails.append(canonicalSummary, canonicalRow);
  previewBox.append(previewRow, previewChips, canonicalDetails);

  // Category tabs.
  const tabList = document.createElement("div");
  tabList.className = "tab-list rule-tabs";
  tabList.setAttribute("role", "tablist");
  tabList.setAttribute("aria-label", tr({ ja: "規則のカテゴリ", en: "Rule categories" }));

  const panelsHost = document.createElement("div");
  panelsHost.className = "rules-panels";

  const radioControls = new Map<string, HTMLInputElement>();
  const modifierControls = new Map<RuleModifierOption, HTMLInputElement>();

  const tabEntries = GROUP_METADATA.map((group) => {
    const tab = document.createElement("button");
    tab.type = "button";
    tab.id = `${prefix}-tab-${group.key}`;
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", `${prefix}-panel-${group.key}`);
    tab.dataset.ruleTab = group.key;

    const tabLabel = document.createElement("span");
    tabLabel.textContent = tr(group.label);

    const tabStatus = document.createElement("span");
    tabStatus.className = "rule-tab-status";
    tabStatus.dataset.ruleTabStatus = group.key;

    tab.append(tabLabel, tabStatus);
    tabList.append(tab);

    const panel = document.createElement("section");
    panel.id = `${prefix}-panel-${group.key}`;
    panel.className = "rule-group";
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", tab.id);
    panel.dataset.rulePanel = group.key;

    if (group.note !== undefined) {
      const note = document.createElement("p");
      note.className = "rule-description";
      note.textContent = tr(group.note);
      panel.append(note);
    }

    const baseFieldset = document.createElement("fieldset");
    const baseLegend = document.createElement("legend");
    baseLegend.textContent = tr(group.baseLegend);
    baseFieldset.append(baseLegend);

    for (const option of group.options) {
      const isStandard = option.value === group.standard;
      const card = document.createElement("label");
      card.className = "rule-choice";

      const input = document.createElement("input");
      input.type = "radio";
      input.name = `${prefix}-${group.key}`;
      input.value = option.value;
      input.dataset.ruleOption = option.value;
      input.addEventListener("change", () => {
        if (!input.checked) return;
        draft = { ...draft, [group.field]: option.value };
        notifyChange();
      });

      const copy = document.createElement("span");
      copy.className = "rule-choice-copy";

      const titleRow = document.createElement("span");
      titleRow.className = "rule-choice-title";

      const strong = document.createElement("strong");
      strong.textContent = tr(option.label);
      titleRow.append(strong);

      if (isStandard) {
        const standardPill = document.createElement("span");
        standardPill.className = "pill";
        standardPill.textContent = tr({ ja: "標準", en: "Standard" });
        titleRow.append(standardPill);
      }

      const idChip = document.createElement("code");
      idChip.className = "rule-option-id";
      if (!isStandard) idChip.dataset.ruleDifference = "";
      idChip.textContent = option.value;
      titleRow.append(idChip);

      const desc = document.createElement("span");
      desc.className = "rule-description";
      desc.textContent = tr(option.description);

      copy.append(titleRow, desc);
      card.append(input, copy);
      baseFieldset.append(card);
      radioControls.set(option.value, input);
    }
    panel.append(baseFieldset);

    const groupModifiers = MODIFIER_METADATA.filter((item) => item.group === group.key);
    if (groupModifiers.length > 0) {
      const modFieldset = document.createElement("fieldset");
      const modLegend = document.createElement("legend");
      modLegend.textContent = tr(group.modifierLegend);
      modFieldset.append(modLegend);

      for (const modifier of groupModifiers) {
        const card = document.createElement("label");
        card.className = "rule-choice";

        const input = document.createElement("input");
        input.type = "checkbox";
        input.dataset.ruleModifier = modifier.value;
        input.addEventListener("change", () => {
          const next = new Set(draft.modifiers);
          if (input.checked) next.add(modifier.value);
          else next.delete(modifier.value);
          draft = { ...draft, modifiers: next };
          notifyChange();
        });

        const copy = document.createElement("span");
        copy.className = "rule-choice-copy";

        const titleRow = document.createElement("span");
        titleRow.className = "rule-choice-title";

        const strong = document.createElement("strong");
        strong.textContent = tr(modifier.label);
        const idChip = document.createElement("code");
        idChip.className = "rule-option-id";
        idChip.dataset.ruleDifference = "";
        idChip.textContent = modifier.value;
        titleRow.append(strong, idChip);

        const desc = document.createElement("span");
        desc.className = "rule-description";
        desc.textContent = tr(modifier.description);

        copy.append(titleRow, desc);
        card.append(input, copy);
        modFieldset.append(card);
        modifierControls.set(modifier.value, input);
      }
      panel.append(modFieldset);
    }

    panelsHost.append(panel);
    return { group, tab, tabStatus, panel };
  });

  function selectTab(key: RuleGroupKey): void {
    for (const entry of tabEntries) {
      const selected = entry.group.key === key;
      entry.tab.setAttribute("aria-selected", String(selected));
      entry.tab.tabIndex = selected ? 0 : -1;
      entry.panel.hidden = !selected;
    }
  }

  tabEntries.forEach((entry, index) => {
    entry.tab.addEventListener("click", () => selectTab(entry.group.key));
    entry.tab.addEventListener("keydown", (event) => {
      let next: number;
      switch (event.key) {
        case "ArrowLeft":
          next = (index + tabEntries.length - 1) % tabEntries.length;
          break;
        case "ArrowRight":
          next = (index + 1) % tabEntries.length;
          break;
        case "Home":
          next = 0;
          break;
        case "End":
          next = tabEntries.length - 1;
          break;
        default:
          return;
      }
      event.preventDefault();
      const target = tabEntries[next]!;
      selectTab(target.group.key);
      target.tab.focus();
    });
  });

  container.classList.add("rule-editor");
  container.replaceChildren(presetGroup, previewBox, tabList, panelsHost);

  function notifyChange(): void {
    renderDraft();
    options.onChange?.(draft);
  }

  function renderDraft(): void {
    const draftPreset = matchingPreset(draft);
    preview.render(draft);
    for (const { id, button } of presetButtons) {
      button.setAttribute("aria-pressed", String(draftPreset === id));
    }
    canonicalCode.textContent = formatRulesExpression(draft);

    for (const entry of tabEntries) {
      const status = groupStatus(draft, entry.group);
      entry.tabStatus.textContent = status.text;
      if (status.different) entry.tabStatus.dataset.ruleDifference = "";
      else delete entry.tabStatus.dataset.ruleDifference;

      const selectedValue = draft[entry.group.field];
      for (const option of entry.group.options) {
        const input = radioControls.get(option.value);
        const checked = option.value === selectedValue;
        if (input !== undefined) input.checked = checked;
      }
    }

    for (const modifier of RULE_MODIFIERS) {
      const input = modifierControls.get(modifier);
      const checked = draft.modifiers.has(modifier);
      if (input !== undefined) input.checked = checked;
    }
  }

  selectTab("lion-counter");
  renderDraft();

  return {
    read: () => draft,
    set(selection) {
      draft = selection;
      renderDraft();
    },
    setDisabled(disabled) {
      for (const { button } of presetButtons) button.disabled = disabled;
      for (const input of radioControls.values()) input.disabled = disabled;
      for (const input of modifierControls.values()) input.disabled = disabled;
    },
  };
}
