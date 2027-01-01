import { queryElement } from "./dom";
import { tr } from "./i18n";
import { HACHU_RULE_SET, RULE_EXTRAS, RULE_GROUPS, RULE_PRESETS, parseRuleSet, serializeRuleSet } from "./rules";
import type { RuleSelection } from "./rules";

type RuleGroup = (typeof RULE_GROUPS)[number];

export interface RuleSettings {
  read(): string;
  initialize(value: string, emptyMessage: string): void;
  render(locked: boolean, hachuLocked: boolean): void;
}

const federation = RULE_PRESETS.find(({ id }) => id === "federation");
if (federation === undefined) throw new Error("The federation rule preset is missing.");
const standardCodes = federation.code.split(",");

function chipTemplate(code: string): string {
  return `<span class="rule-chip"${standardCodes.includes(code) ? "" : " data-rule-difference"}>${code}</span>`;
}

function groupNote(key: RuleGroup["key"]): string {
  switch (key) {
    case "lion": return tr({
      ja: "「足」は獅子を取った相手駒を取り返せる味方の利きです。",
      en: "A Lion is “protected” when a friendly piece could recapture the piece that captures it.",
    });
    case "promotion": return tr({
      ja: "「敵陣」は相手側の最奥4段です。",
      en: "The promotion zone is the four ranks farthest from the player.",
    });
    case "exhaustion": return tr({
      ja: "「王駒」は王将、玉将、太子を指します。",
      en: "“Royal piece” means a King or Crown Prince.",
    });
    case "repetition": return "";
  }
}

function groupTemplate({ key, options }: RuleGroup): string {
  const note = groupNote(key);
  const promotion = key === "promotion";
  const extras = RULE_EXTRAS.filter((extra) => extra.group === key);
  return `
    <section id="rule-panel-${key}" class="rule-group" role="tabpanel" aria-labelledby="rule-tab-${key}"${key === "lion" ? "" : " hidden"}>
      ${note === "" ? "" : `<p class="rule-description">${note}</p>`}
      <fieldset>
        <legend>${promotion ? tr({ ja: "基本の成り方", en: "Base promotion rule" }) : tr({ ja: "基本規則", en: "Base rule" })}</legend>
        ${options.map(({ value, label, description }) => `
          <label class="rule-choice">
            <input type="radio" name="rule-${key}" value="${value}" data-rule-option="${value}" aria-describedby="rule-option-${value}-description">
            <span class="rule-choice-copy">
              <span class="rule-choice-title">
                ${chipTemplate(value)} <strong>${label}</strong>
                ${standardCodes.includes(value) ? `<span class="pill">${tr({ ja: "標準", en: "Standard" })}</span>` : ""}
              </span>
              <span class="rule-description" id="rule-option-${value}-description">${description}</span>
            </span>
          </label>`).join("")}
      </fieldset>
      ${extras.length === 0 ? "" : `
        <fieldset>
          <legend>${promotion
            ? tr({ ja: "最奥段（歩兵・香車・仲人）の特例", en: "Last-rank exceptions (Pawn, Lance and Go-Between)" })
            : tr({ ja: "追加特例", en: "Additional exceptions" })}</legend>
          ${extras.map(({ code, label, description }) => `
            <label class="rule-choice rule-extra">
              <input id="rule-${code}" type="checkbox" aria-describedby="rule-${code}-description">
              <span class="rule-choice-copy">
                <span class="rule-choice-title">${chipTemplate(code)} <strong>${label}</strong></span>
                <span class="rule-description" id="rule-${code}-description">${description}</span>
              </span>
            </label>`).join("")}
        </fieldset>`}
    </section>`;
}

export function ruleSettingsTemplate(): string {
  return `
    <div class="rule-settings">
      <div class="rule-presets" role="group" aria-label="${tr({ ja: "規則プリセット", en: "Rule presets" })}" aria-describedby="rule-set-error">
        ${RULE_PRESETS.map(({ id, label, description }) => `
          <button type="button" class="rule-preset" data-rule-preset="${id}" aria-pressed="false">
            <strong>${label}</strong><span>${description}</span>
          </button>`).join("")}
      </div>
      <p id="rule-hachu-note" class="rule-description" hidden>${tr({
        ja: "HaChuとの対局では、HaChu既定設定に対応する規則に固定します。HaChu側の規則オプションは変更しません。反復の同一局面判定にはMinaseとの差があります。",
        en: "Games with HaChu are locked to the rules that correspond to its defaults. HaChu’s rule options are not changed. HaChu and Minase differ in how they identify repeated positions.",
      })}</p>
      <div class="rule-code">
        <span id="rule-code-label">${tr({ ja: "規則コード", en: "Rule code" })}</span>
        <output id="rule-set" class="rule-value" aria-labelledby="rule-code-label"></output>
        <span id="rule-chips" class="rule-chips" aria-hidden="true"></span>
        <span id="rule-match" class="pill" role="status">${tr({ ja: "未選択", en: "Not selected" })}</span>
      </div>
      <small id="rule-set-error" class="field-error" role="alert"></small>
      <details id="rule-details" hidden>
        <summary>
          ${tr({ ja: "個別設定", en: "Individual settings" })}
          <span id="rule-summary" class="rule-chips"></span>
        </summary>
        <div class="tab-list rule-tabs" role="tablist" aria-label="${tr({ ja: "規則のカテゴリ", en: "Rule categories" })}">
          ${RULE_GROUPS.map(({ key, label }) => `
            <button id="rule-tab-${key}" type="button" role="tab" aria-controls="rule-panel-${key}" aria-selected="${key === "lion"}" tabindex="${key === "lion" ? 0 : -1}">
              ${label} <span class="rule-tab-code"></span>
            </button>`).join("")}
        </div>
        <div id="rule-options">${RULE_GROUPS.map(groupTemplate).join("")}</div>
        <p class="rule-description">${tr({
          ja: '規則の参考資料：<a href="https://www.chushogi-renmei.com/kouza/rule2007.htm" target="_blank" rel="noreferrer">中将棋連盟の競技規則</a>、<a href="https://lishogi.org/variant/chushogi" target="_blank" rel="noreferrer">Lishogiの規則説明</a>。',
          en: 'References: <a href="https://www.chushogi-renmei.com/kouza/rule2007.htm" target="_blank" rel="noreferrer">Japan Chu Shogi Association competition rules</a> (Japanese), <a href="https://lishogi.org/variant/chushogi" target="_blank" rel="noreferrer">Lishogi’s rules</a>.',
        })}</p>
      </details>
    </div>`;
}

export function createRuleSettings(root: ParentNode, changed: () => void): RuleSettings {
  const output = queryElement<HTMLOutputElement>("#rule-set", root);
  const chips = queryElement("#rule-chips", root);
  const match = queryElement("#rule-match", root);
  const summary = queryElement("#rule-summary", root);
  const error = queryElement("#rule-set-error", root);
  const details = queryElement<HTMLDetailsElement>("#rule-details", root);
  const hachuNote = queryElement<HTMLElement>("#rule-hachu-note", root);
  const presets = RULE_PRESETS.map(({ id, code }) => ({ code, button: queryElement<HTMLButtonElement>(`[data-rule-preset="${id}"]`, root) }));
  const groups = RULE_GROUPS.map(({ key, options }) => {
    const panel = queryElement<HTMLElement>(`#rule-panel-${key}`, root);
    const tab = queryElement<HTMLButtonElement>(`#rule-tab-${key}`, root);
    return {
      key, tab, panel,
      tabCode: queryElement(".rule-tab-code", tab),
      radios: options.map(({ value }) => queryElement<HTMLInputElement>(`[data-rule-option="${value}"]`, panel)),
    };
  });
  const extras = RULE_EXTRAS.map(({ code }) => ({ code, input: queryElement<HTMLInputElement>(`#rule-${code}`, root) }));
  let selection: RuleSelection | undefined;
  let selectionCode = "";
  let disabled = false;

  function setSelection(next: RuleSelection | undefined, message = ""): void {
    selection = next;
    selectionCode = next === undefined ? "" : serializeRuleSet(next);
    output.value = selectionCode;
    chips.innerHTML = next === undefined ? "" : selectionCode.split(",").map(chipTemplate).join("");
    const presetMatch = presets.some((preset) => preset.code === selectionCode);
    match.textContent = next === undefined ? tr({ ja: "未選択", en: "Not selected" })
      : presetMatch ? tr({ ja: "プリセット一致", en: "Preset match" })
      : tr({ ja: "カスタム構成", en: "Custom configuration" });
    summary.innerHTML = next === undefined ? "" : groups.map(({ key }) => chipTemplate(next[key])).join("");
    details.hidden = next === undefined;
    error.textContent = message;
    for (const { button, code } of presets) button.setAttribute("aria-pressed", String(selectionCode === code));
    for (const { key, radios, tabCode } of groups) {
      const value = next?.[key];
      tabCode.textContent = value ?? "";
      for (const radio of radios) radio.checked = radio.value === value;
    }
    for (const { input, code: extra } of extras) input.checked = next?.extras.includes(extra) === true;
    changed();
  }

  function selectTab(tab: HTMLButtonElement): void {
    for (const group of groups) {
      const active = group.tab === tab;
      group.tab.setAttribute("aria-selected", String(active));
      group.tab.tabIndex = active ? 0 : -1;
      group.panel.hidden = !active;
    }
  }

  function changeOptions(): void {
    if (disabled || selection === undefined) return;
    const codes = groups.map(({ key, radios }) => {
      const checked = radios.find((radio) => radio.checked);
      if (checked === undefined) throw new Error(`No rule selected for ${key}.`);
      return checked.value.replace("+", ",");
    });
    for (const { input, code } of extras) if (input.checked) codes.push(code);
    setSelection(parseRuleSet(codes.join(",")));
  }

  for (const { button, code } of presets) {
    button.addEventListener("click", () => {
      if (!disabled) setSelection(parseRuleSet(code));
    });
  }
  groups.forEach(({ tab }, index) => {
    tab.addEventListener("click", () => selectTab(tab));
    tab.addEventListener("keydown", (event) => {
      let next: number;
      switch (event.key) {
        case "ArrowLeft": next = (index + groups.length - 1) % groups.length; break;
        case "ArrowRight": next = (index + 1) % groups.length; break;
        case "Home": next = 0; break;
        case "End": next = groups.length - 1; break;
        default: return;
      }
      const destination = groups[next];
      if (destination === undefined) throw new Error(`No rule tab at index ${next}.`);
      event.preventDefault();
      selectTab(destination.tab);
      destination.tab.focus();
    });
  });
  queryElement("#rule-options", root).addEventListener("change", changeOptions);

  return {
    read: () => selectionCode,
    initialize(value, emptyMessage): void {
      let next: RuleSelection | undefined;
      let message = emptyMessage;
      if (value !== "") {
        try {
          next = parseRuleSet(value);
        } catch (cause: unknown) {
          if (!(cause instanceof Error)) throw cause;
          message = cause.message;
        }
      }
      setSelection(next, next === undefined ? tr({
        ja: `${message} プリセットを選択してください。`,
        en: `${message} Select a preset.`,
      }) : "");
    },
    render(locked, hachuLocked): void {
      disabled = locked || hachuLocked;
      hachuNote.hidden = !hachuLocked;
      for (const { button } of presets) button.disabled = disabled;
      for (const { radios } of groups) for (const radio of radios) radio.disabled = disabled;
      for (const { input } of extras) input.disabled = disabled;
      if (hachuLocked && selectionCode !== HACHU_RULE_SET) setSelection(parseRuleSet(HACHU_RULE_SET));
    },
  };
}
