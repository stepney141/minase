import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import { seatName, tr } from "@stepney141/minase-chushogi-ui/i18n";
import { createRuleSettings, ruleSettingsTemplate } from "@stepney141/minase-chushogi-ui/rule-settings-view";
import { SEATS, type Seat } from "@stepney141/minase-chushogi-ui/seat";
import { formatStartPosition, isInitialStartPosition, type StartPosition } from "@stepney141/minase-chushogi-ui/start-position";
import { createTimeSettings, quickTimeTemplate, timeSettingsTemplate, type ClockDraft } from "@stepney141/minase-chushogi-ui/time-settings";
import { effectiveSeatLimits, LIMITED_SPIN_OPTIONS, validateGameSettings } from "./state";
import type { EngineAssignment } from "./engines";
import type { SeatInputs } from "./state";
import type { GameSnapshot } from "./game";
import type {
  GameSettings,
  SeatSettings,
  SeatSpinValues,
  SpinField,
  SettingsField,
} from "./types";

export interface SettingsPanelMode {
  readonly humanSeat: Seat;
  readonly engineNames: readonly string[];
  readonly assignment: EngineAssignment;
}

export interface SettingsDraft {
  readonly rules: string | undefined;
  readonly clock: ClockDraft;
  readonly open: boolean;
}

export interface SettingsPanel {
  bindEngineSelects(change: (seat: Seat, name: string) => void): void;
  readDraft(): SettingsDraft;
  readAnalysisConfig(): { readonly ruleSet: string; readonly usiHash?: number };
  bindAnalysisSettingsChange(changed: (kind: "rules" | "engine") => void): void;
  readSeatInputs(): Partial<Record<Seat, SeatInputs>>;
  bindSettingsForm(getStartPosition: () => StartPosition, start: (settings: GameSettings) => void): void;
  bindStartPositionEditor(edit: (rules: string) => void): void;
  setStartPosition(position: StartPosition): void;
  setEditingPosition(editing: boolean): void;
  bindHumanControls(controls: {
    resign: () => void;
    changeHumanSeat: (seat: Seat) => void;
  }): void;
  initializeDeclaredSettings(settings: GameSettings): void;
  render(settings: GameSettings, snapshot: GameSnapshot | undefined): void;
  setStatus(value: string, error: boolean): void;
}

function engineSeatFor(mode: SettingsPanelMode): Seat {
  return mode.humanSeat === "black" ? "white" : "black";
}

export function settingsFieldsTemplate(mode: SettingsPanelMode): string {
  const seat = engineSeatFor(mode);
  return `
    <section class="settings-panel" aria-labelledby="settings-heading">
      <h2 id="settings-heading">${tr({ ja: "対局操作", en: "Game controls" })}</h2>
      <form id="settings-form" class="settings-form" novalidate>
        <fieldset class="field seat-field">
          <legend>${tr({ ja: "あなたの手番", en: "Your side" })}</legend>
          <div class="segment-control input-segments">
            ${SEATS.map((seat) => `<label><input type="radio" name="human-seat" value="${seat}"${seat === mode.humanSeat ? " checked" : ""}><span>${seatName(seat)}</span></label>`).join("")}
          </div>
        </fieldset>
        ${quickTimeTemplate(tr({ ja: "AI思考時間", en: "AI thinking time" }))}
        <div class="settings-overview">
          <p id="settings-summary"></p>
          <button id="open-settings" class="secondary-button" type="button" aria-haspopup="dialog" aria-controls="settings-dialog">${tr({ ja: "詳細設定…", en: "Detailed settings…" })}</button>
        </div>
        <p id="settings-status" class="inline-status" role="status"></p>
        <div class="game-actions">
          <button id="start-game" class="primary-button" type="submit" disabled>${tr({ ja: "新規対局", en: "New game" })}</button>
          <button id="resign-game" class="secondary-button" type="button" disabled>${tr({ ja: "投了", en: "Resign" })}</button>
        </div>
      </form>
      <dialog id="settings-dialog" class="modal settings-dialog" aria-labelledby="settings-dialog-heading">
        <div class="settings-dialog-header">
          <h2 id="settings-dialog-heading">${tr({ ja: "詳細設定", en: "Detailed settings" })}</h2>
          <button id="close-settings" class="secondary-button" type="button" autofocus>${tr({ ja: "閉じる", en: "Close" })}</button>
        </div>
        ${timeSettingsTemplate([seat], () => tr({ ja: "思考時間", en: "Time per move" }))}
        <fieldset>
          <legend>${tr({ ja: "対局規則", en: "Game rules" })}</legend>
          ${ruleSettingsTemplate()}
        </fieldset>
        <fieldset class="field start-position-field">
          <legend>${tr({ ja: "開始局面", en: "Start position" })}</legend>
          <p id="start-position-summary"></p>
          <button id="edit-start-position" class="secondary-button" type="button"
            aria-describedby="start-position-history start-position-error">${tr({ ja: "盤面で編集する", en: "Edit on the board" })}</button>
          <small id="start-position-error" class="field-error" role="alert"></small>
          <small id="start-position-history">${tr({
            ja: "拡張SFENだけで開始局面を指定すると、それ以前の履歴は引き継がれず、千日手の判定はその局面から数え始めます。",
            en: "If you use only extended SFEN to specify the start position, earlier moves are not carried over. Repetition counts start from that position.",
          })}</small>
        </fieldset>
        <fieldset class="field seat-block">
          <legend>${tr({ ja: "AIエンジン詳細", en: "AI engine details" })}</legend>
          <label class="field engine-field">
            <span>${tr({ ja: "評価関数", en: "Evaluation function" })}</span>
            <select id="${seat}-engine" class="engine-select" aria-describedby="ai-seat"></select>
          </label>
          <small id="ai-seat">${tr({ ja: `${seatName(seat)} (AI)`, en: `${seatName(seat)} (AI)` })}</small>
          <div id="${seat}-seat-fields" class="seat-fields"></div>
        </fieldset>
      </dialog>
    </section>
  `;
}

export function createSettingsPanel(
  root: ParentNode,
  mode: SettingsPanelMode,
  draft?: SettingsDraft,
): SettingsPanel {
  const seat = engineSeatFor(mode);
  const engineSeats = [seat];
  const assignedEngine = mode.assignment[seat];
  if (assignedEngine === undefined) {
    throw new Error(tr({
      ja: `${seat}のエンジン割り当てがありません。`,
      en: `No engine is assigned to ${seatName(seat)}.`,
    }));
  }
  const select = queryElement<HTMLSelectElement>(`#${seat}-engine`, root);
  for (const name of mode.engineNames) {
    select.add(new Option(name, name, false, name === assignedEngine));
  }
  const form = queryElement<HTMLFormElement>("#settings-form", root);
  const dialog = queryElement<HTMLDialogElement>("#settings-dialog", root);
  const openButton = queryElement<HTMLButtonElement>("#open-settings", form);
  const closeButton = queryElement<HTMLButtonElement>("#close-settings", dialog);
  const summary = queryElement<HTMLElement>("#settings-summary", form);
  const status = queryElement<HTMLElement>("#settings-status", root);
  const startButton = queryElement<HTMLButtonElement>("#start-game", root);
  const resignButton = queryElement<HTMLButtonElement>("#resign-game", form);
  const editPositionButton = queryElement<HTMLButtonElement>("#edit-start-position", root);
  const positionSummary = queryElement<HTMLElement>("#start-position-summary", root);
  let limits: Partial<Record<Seat, SeatSpinValues>> = {};
  let canStart = false;
  let phase: GameSnapshot["phase"] | undefined;
  let editingPosition = false;
  let initialRuleValue: string | undefined;
  let positionLabel = "";
  let ruleChanged: (() => void) | undefined;
  const timeSettings = createTimeSettings(root, engineSeats, { onChange: () => renderSummary() });
  const rules = createRuleSettings(root, () => {
    updateStartButton();
    renderSummary();
    ruleChanged?.();
  });

  function openSettings(): void {
    if (!dialog.open) dialog.showModal();
  }

  function initializeRules(value: string): void {
    initialRuleValue = value;
    rules.initialize(value, tr({ ja: "規則の初期値が未設定です。", en: "The default rules are not set." }));
  }

  openButton.addEventListener("click", openSettings);
  closeButton.addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => {
    if (!dialog.open && !editingPosition) openButton.focus({ preventScroll: true });
  });
  if (draft !== undefined) {
    timeSettings.restoreClockDraft(draft.clock);
    if (draft.rules !== undefined) initializeRules(draft.rules);
    if (draft.open) openSettings();
  }
  renderSummary();

  function renderSummary(): void {
    const ruleSet = rules.read();
    const timeLabel = timeSettings.formatSummary();
    const value = ruleSet === ""
      ? `${tr({ ja: "規則未選択", en: "No rules selected" })} · ${timeLabel}`
      : [timeLabel, ruleSet, positionLabel].filter(Boolean).join(" · ");
    summary.textContent = value;
    summary.title = value;
    summary.classList.toggle("error", ruleSet === "");
  }

  function updateStartButton(): void {
    startButton.disabled = editingPosition || !canStart || rules.read() === "";
  }

  function updateControls(): void {
    const inGame = phase === "starting" || phase === "playing";
    const locked = inGame || editingPosition;
    editPositionButton.disabled = locked;
    resignButton.disabled = phase !== "playing" || editingPosition;
    timeSettings.setLocked(locked);
    select.disabled = locked;
    for (const input of root.querySelectorAll<HTMLInputElement>(
      `input[name="human-seat"], #${seat}-seat-fields input`,
    )) {
      input.disabled = locked;
    }
    rules.render(locked, false);
    updateStartButton();
  }

  return {
    bindEngineSelects(change): void {
      select.addEventListener("change", () => {
        if (!select.disabled) change(seat, select.value);
      });
    },
    readDraft(): SettingsDraft {
      const ruleSet = rules.read();
      return {
        rules: ruleSet === "" ? initialRuleValue : ruleSet,
        clock: timeSettings.readClockDraft(),
        open: dialog.open,
      };
    },
    readAnalysisConfig() {
      const usiHash = root.querySelector<HTMLInputElement>(`#${seat}-usi-hash`)?.valueAsNumber;
      return { ruleSet: rules.read(), usiHash };
    },
    bindAnalysisSettingsChange(changed): void {
      let previousRules = rules.read();
      ruleChanged = () => {
        const nextRules = rules.read();
        if (previousRules === nextRules) return;
        previousRules = nextRules;
        changed("rules");
      };
      dialog.addEventListener("change", (event) => {
        if (event.target instanceof HTMLInputElement && event.target.id === `${seat}-usi-hash`) {
          changed("engine");
        }
      });
    },
    readSeatInputs(): Partial<Record<Seat, SeatInputs>> {
      const drafts: Partial<Record<Seat, SeatInputs>> = {};
      for (const seat of engineSeats) {
        const inputs: { movetimeMs: number; ponder?: boolean } & Partial<Record<SpinField, number>> = {
          movetimeMs: queryElement<HTMLInputElement>(`#${seat}-movetime`, root).valueAsNumber,
        };
        for (const option of LIMITED_SPIN_OPTIONS) {
          const input = root.querySelector<HTMLInputElement>(`#${seat}-${option.id}`);
          if (input !== null) inputs[option.field] = input.valueAsNumber;
        }
        const ponder = root.querySelector<HTMLInputElement>(`#${seat}-ponder`);
        if (ponder !== null) inputs.ponder = ponder.checked;
        drafts[seat] = inputs;
      }
      return drafts;
    },
    bindSettingsForm(getStartPosition, start): void {
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        if (editingPosition || !canStart) return;
        const seats: Record<Seat, SeatSettings> = {
          black: { kind: "human" },
          white: { kind: "human" },
        };
        for (const seat of engineSeats) {
          seats[seat] = readSeatSettings(seat, root);
        }
        const nextSettings: GameSettings = {
          ruleSet: rules.read(),
          startPosition: getStartPosition(),
          seats,
          timeControl: timeSettings.read(),
        };

        clearSettingsErrors(root);
        const errors = validateGameSettings(nextSettings, limits);
        const first = errors[0];
        if (first !== undefined) {
          for (const error of errors) {
            const field = settingsErrorElement(error.field, root);
            if (error.field !== "ruleSet" || field.textContent === "") field.textContent = error.message;
          }
          const firstField = settingsErrorElement(first.field, root);
          status.textContent = firstField.textContent;
          status.classList.toggle("error", true);
          openSettings();
          firstField.tabIndex = -1;
          firstField.focus();
          return;
        }
        start(nextSettings);
      });
    },
    bindStartPositionEditor(edit): void {
      editPositionButton.addEventListener("click", () => {
        dialog.close();
        edit(rules.read());
      });
    },
    setStartPosition(position): void {
      const initial = isInitialStartPosition(position);
      positionLabel = initial
        ? tr({ ja: "初期局面", en: "Initial position" })
        : tr({ ja: "指定局面", en: "Custom position" });
      positionSummary.textContent = initial ? positionLabel : formatStartPosition(position);
      renderSummary();
      settingsErrorElement("startPosition", root).textContent = "";
    },
    setEditingPosition(editing): void {
      editingPosition = editing;
      updateControls();
      if (!editing) openButton.focus();
    },
    bindHumanControls({ resign, changeHumanSeat }): void {
      resignButton.addEventListener("click", resign);
      for (const radio of form.querySelectorAll<HTMLInputElement>('input[name="human-seat"]')) {
        radio.addEventListener("change", () => {
          if (radio.disabled || !radio.checked) return;
          const seat = radio.value;
          if (seat !== "black" && seat !== "white") {
            throw new Error(tr({ ja: `手番が不正です: ${seat}`, en: `Invalid side: ${seat}.` }));
          }
          changeHumanSeat(seat);
        });
      }
    },
    initializeDeclaredSettings(settings): void {
      if (draft?.rules === undefined) initializeRules(settings.ruleSet);
      timeSettings.initialize(settings.timeControl, true);
    },
    render(settings, snapshot): void {
      limits = Object.fromEntries(engineSeats.map((seat) => [
        seat, effectiveSeatLimits(snapshot?.engines[seat]),
      ]));
      renderOptionalSettings(root, settings, engineSeats, limits);
      canStart =
        snapshot !== undefined &&
        snapshot.engineUsable &&
        engineSeats.every((seat) => snapshot.engines[seat].handshakeComplete) &&
        (snapshot.phase === "ready" || snapshot.phase === "finished");
      phase = snapshot?.phase;
      updateControls();
    },
    setStatus(value, error): void {
      status.textContent = value;
      status.classList.toggle("error", error);
    },
  };
}

export function readSeatSettings(
  seat: Seat,
  root: ParentNode,
): Extract<SeatSettings, { readonly kind: "engine" }> {
  const seatSettings: { kind: "engine"; ponder?: boolean } & Partial<Record<SpinField, number>> = { kind: "engine" };
  for (const option of LIMITED_SPIN_OPTIONS) {
    const input = root.querySelector<HTMLInputElement>(`#${seat}-${option.id}`);
    if (input !== null) seatSettings[option.field] = input.valueAsNumber;
  }
  const ponder = root.querySelector<HTMLInputElement>(`#${seat}-ponder`);
  if (ponder !== null) seatSettings.ponder = ponder.checked;
  return seatSettings;
}

export function clearSettingsErrors(root: ParentNode): void {
  for (const selector of [
    "#start-position-error",
    "#black-movetime-error",
    "#white-movetime-error",
    "#main-time-error",
    "#byoyomi-error",
    "#black-usi-hash-error",
    "#white-usi-hash-error",
    "#black-multipv-error",
    "#white-multipv-error",
  ]) {
    const element = root.querySelector<HTMLElement>(selector);
    if (element !== null) {
      element.textContent = "";
    }
  }
}

export function settingsErrorElement(
  field: SettingsField,
  root: ParentNode,
): HTMLElement {
  const selectors: Partial<Record<SettingsField, string>> = {
    ruleSet: "#rule-set-error",
    startPosition: "#start-position-error",
    "black.movetimeMs": "#black-movetime-error",
    "white.movetimeMs": "#white-movetime-error",
    mainTimeMs: "#main-time-error",
    byoyomiMs: "#byoyomi-error",
    "black.usiHash": "#black-usi-hash-error",
    "white.usiHash": "#white-usi-hash-error",
    "black.multiPv": "#black-multipv-error",
    "white.multiPv": "#white-multipv-error",
  };
  const selector = selectors[field];
  if (selector === undefined) {
    throw new Error(tr({
      ja: `未配置の設定エラー欄です: ${field}`,
      en: `Missing settings error field: ${field}.`,
    }));
  }
  return queryElement<HTMLElement>(selector, root);
}

export function renderOptionalSettings(
  root: ParentNode,
  settings: GameSettings,
  engineSeats: readonly Seat[],
  limits: Readonly<Partial<Record<Seat, SeatSpinValues>>>,
): void {
  for (const seat of engineSeats) {
    const container = queryElement<HTMLElement>(`#${seat}-seat-fields`, root);
    const seatSettings = settings.seats[seat];
    if (seatSettings.kind !== "engine") {
      throw new Error(tr({
        ja: `${seat}のエンジン設定がありません。`,
        en: `Missing engine settings for ${seatName(seat)}.`,
      }));
    }
    for (const option of LIMITED_SPIN_OPTIONS) {
      const value = seatSettings[option.field];
      if (value === undefined) continue;
      const limit = limits[seat]?.[option.field];
      const id = `${seat}-${option.id}`;
      const caption = limit === undefined
        ? tr({ ja: "上限を取得中", en: "Fetching maximum…" })
        : `${tr({ ja: `上限 ${limit}`, en: `Max ${limit}` })}${option.unit === "" ? "" : ` ${option.unit}`}`;
      const existing = container.querySelector<HTMLInputElement>(`#${id}`);
      if (existing !== null) {
        if (limit === undefined) existing.removeAttribute("max");
        else existing.max = String(limit);
        queryElement<HTMLElement>(`#${id}-limit`, container).textContent = caption;
        continue;
      }
      const label = document.createElement("label");
      label.className = "field";
      const unit = option.unit === "" ? "" : ` <b>${option.unit}</b>`;
      label.innerHTML = `<span>${option.name}${unit}</span>`;
      const input = document.createElement("input");
      input.id = id;
      input.type = "number";
      input.min = "1";
      input.step = "1";
      if (limit !== undefined) input.max = String(limit);
      input.value = String(value);
      const error = document.createElement("small");
      error.id = `${id}-error`;
      error.className = "field-error";
      const limitText = document.createElement("small");
      limitText.id = `${id}-limit`;
      limitText.textContent = caption;
      label.append(input, limitText, error);
      if (option.field === "multiPv") {
        const hint = document.createElement("small");
        hint.textContent = tr({
          ja: "2以上にすると、同じ持ち時間で読める深さが浅くなります。",
          en: "Setting MultiPV to 2 or more reduces search depth for the same amount of time.",
        });
        label.append(hint);
      }
      container.append(label);
    }
    if (seatSettings.ponder !== undefined && container.querySelector(`#${seat}-ponder`) === null) {
      const group = document.createElement("div");
      group.className = "seat-options ponder-setting";
      const label = document.createElement("label");
      const input = document.createElement("input");
      input.id = `${seat}-ponder`;
      input.type = "checkbox";
      input.checked = seatSettings.ponder;
      label.append(input, tr({
        ja: "相手の手番中に思考する（ponder）",
        en: "Think on the opponent's turn (ponder)",
      }));
      group.append(label);
      container.append(group);
    }
  }
}
