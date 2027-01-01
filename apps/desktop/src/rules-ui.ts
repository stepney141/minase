import { tr } from "@stepney141/minase-chushogi-ui/i18n";
import { formatRulesExpression, parseCanonicalRules } from "@stepney141/minase-chushogi-ui/rules";
import { createRuleEditor } from "@stepney141/minase-chushogi-ui/rule-settings-view";
import { createRuleSummary } from "@stepney141/minase-chushogi-ui/rule-summary";

export interface RuleSelectorOptions {
  readonly onCopy?: (expression: string) => void;
}

export interface RuleSelectorView {
  setCanonicalRules(canonical: string): void;
  setDisabled(disabled: boolean): void;
  currentExpression(): string;
}

export function createRuleSelector(
  container: HTMLElement,
  initialCanonical: string,
  onChange: (expression: string) => void,
  options: RuleSelectorOptions = {},
): RuleSelectorView {
  let selection = parseCanonicalRules(initialCanonical);

  // Compact summary card inside the sidebar.
  const summarySection = document.createElement("div");
  summarySection.className = "desktop-rules-summary";

  const summaryHeader = document.createElement("div");
  summaryHeader.className = "desktop-rules-summary-header";

  const summaryTitleGroup = document.createElement("div");
  summaryTitleGroup.className = "desktop-rules-summary-title";

  const heading = document.createElement("strong");
  heading.textContent = tr({ ja: "規則", en: "Rules" });

  const editButton = document.createElement("button");
  editButton.type = "button";
  editButton.className = "secondary-button desktop-rules-edit-button";
  editButton.dataset.ruleEdit = "";
  editButton.setAttribute("aria-haspopup", "dialog");
  editButton.textContent = tr({ ja: "変更…", en: "Edit…" });

  summaryHeader.append(summaryTitleGroup, editButton);

  const summaryHost = document.createElement("div");
  summaryTitleGroup.append(heading);
  const summary = createRuleSummary(summaryHost, { presetHost: summaryTitleGroup });
  summarySection.append(summaryHeader, summaryHost);

  // Modal dialog for full rule editing with natural-language explanations.
  const dialog = document.createElement("dialog");
  dialog.className = "modal desktop-rules-dialog";
  dialog.dataset.ruleDialog = "";
  dialog.setAttribute("aria-labelledby", "desktop-rules-dialog-heading");

  const dialogHeader = document.createElement("div");
  dialogHeader.className = "settings-dialog-header";
  const dialogTitle = document.createElement("h2");
  dialogTitle.id = "desktop-rules-dialog-heading";
  dialogTitle.textContent = tr({ ja: "対局規則の設定", en: "Rule settings" });
  const headerCloseButton = document.createElement("button");
  headerCloseButton.type = "button";
  headerCloseButton.className = "secondary-button";
  headerCloseButton.textContent = tr({ ja: "閉じる", en: "Close" });
  dialogHeader.append(dialogTitle, headerCloseButton);
  // Footer actions.
  const actions = document.createElement("div");
  actions.className = "modal-actions desktop-rules-actions";

  const cancelButton = document.createElement("button");
  cancelButton.type = "button";
  cancelButton.className = "secondary-button";
  cancelButton.dataset.ruleCancel = "";
  cancelButton.textContent = tr({ ja: "取消", en: "Cancel" });

  const applyButton = document.createElement("button");
  applyButton.type = "button";
  applyButton.className = "primary-button";
  applyButton.dataset.ruleApply = "";
  applyButton.textContent = tr({ ja: "適用", en: "Apply" });

  actions.append(cancelButton, applyButton);

  const editorHost = document.createElement("div");
  const editor = createRuleEditor(editorHost, { initial: selection, ...options });
  dialog.append(dialogHeader, editorHost, actions);
  container.replaceChildren(summarySection, dialog);
  summary.render(selection);

  function closeDialog(): void {
    if (dialog.open) dialog.close();
  }

  editButton.addEventListener("click", () => {
    if (dialog.open) return;
    editor.set(selection);
    dialog.showModal();
  });

  headerCloseButton.addEventListener("click", closeDialog);
  cancelButton.addEventListener("click", closeDialog);
  applyButton.addEventListener("click", () => {
    const nextExpression = formatRulesExpression(editor.read());
    closeDialog();
    if (nextExpression !== formatRulesExpression(selection)) onChange(nextExpression);
  });

  return {
    setCanonicalRules(canonical) {
      selection = parseCanonicalRules(canonical);
      if (!dialog.open) editor.set(selection);
      summary.render(selection);
    },
    setDisabled(disabled) {
      if (disabled) closeDialog();
      editButton.disabled = disabled;
    },
    currentExpression: () => formatRulesExpression(selection),
  };
}
