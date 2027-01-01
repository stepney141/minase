import { queryElement } from "./dom";
import { seatName, tr } from "./i18n";
import type { Seat } from "./seat";
import type { TimeControl } from "./usi-commands";

export type ClockDraft = readonly [minutes: string, seconds: string, byoyomi: string];

export interface TimeSettingsView {
  read(): TimeControl;
  initialize(timeControl: TimeControl, preserveEdited?: boolean): void;
  setLocked(locked: boolean): void;
  readClockDraft(): ClockDraft;
  restoreClockDraft(draft: ClockDraft): void;
  formatSummary(): string;
}

const DEFAULT_MOVETIME_MS = 1_000;
const CLOCK_LABEL = { ja: "持ち時間制", en: "Clock" };
const QUICK_TIMES = [
  { value: 500, label: { ja: "0.5秒", en: "0.5 s" } },
  { value: 1000, label: { ja: "1秒", en: "1 s" } },
  { value: 3000, label: { ja: "3秒", en: "3 s" } },
  { value: "clock", label: CLOCK_LABEL },
] as const;

export function quickTimeTemplate(label: string): string {
  return `
    <div class="quick-settings">
      <span id="quick-time-label">${escapeHtml(label)}</span>
      <div class="segment-control" role="group" aria-labelledby="quick-time-label">
        ${QUICK_TIMES.map(({ value, label }) =>
          `<button type="button" data-quick-time="${value}" aria-pressed="false">${tr(label)}</button>`).join("\n        ")}
      </div>
    </div>
  `;
}

export function timeSettingsTemplate(engineSeats: readonly Seat[], movetimeLabel: (seat: Seat) => string): string {
  requireEngineSeats(engineSeats);
  const mainTimeLabel = tr({ ja: "持ち時間", en: "Main time" });
  const secondsLabel = tr({ ja: "秒", en: "seconds" });
  return `
    <fieldset class="field time-settings">
      <legend>${tr({ ja: "時間方式", en: "Time control" })}</legend>
      <div class="segment-control input-segments">
        <label><input type="radio" name="timeMode" value="movetime" checked><span>${tr({ ja: "固定思考時間", en: "Fixed time per move" })}</span></label>
        <label><input type="radio" name="timeMode" value="clock"><span>${tr(CLOCK_LABEL)}</span></label>
      </div>
      <div class="movetime-fields">
        ${engineSeats.map((seat) => `
          <label class="field movetime-field">
            <span>${escapeHtml(movetimeLabel(seat))} <b>ms</b></span>
            <input id="${seat}-movetime" name="${seat}Movetime" type="number" min="1" step="1" inputmode="numeric" value="${DEFAULT_MOVETIME_MS}" required>
            <small id="${seat}-movetime-error" class="field-error"></small>
          </label>
        `).join("")}
      </div>
      <div id="clock-fields" hidden>
        <label class="field">
          <span>${mainTimeLabel} <b>${tr({ ja: "分", en: "minutes" })}</b></span>
          <input id="main-minutes" name="mainMinutes" type="number" min="0" step="1" inputmode="numeric" value="5" required>
          <small id="main-time-error" class="field-error"></small>
        </label>
        <label class="field">
          <span>${mainTimeLabel} <b>${secondsLabel}</b></span>
          <input id="main-seconds" name="mainSeconds" type="number" min="0" step="1" inputmode="numeric" value="0" required>
          <small class="field-error"></small>
        </label>
        <label class="field">
          <span>${tr({ ja: "秒読み", en: "Byoyomi" })} <b>${secondsLabel}</b></span>
          <input id="byoyomi-seconds" name="byoyomiSeconds" type="number" min="0" step="1" inputmode="numeric" value="10" required>
          <small id="byoyomi-error" class="field-error"></small>
        </label>
      </div>
    </fieldset>
  `;
}

export function createTimeSettings(
  root: ParentNode,
  engineSeats: readonly Seat[],
  options: { readonly onChange: () => void },
): TimeSettingsView {
  requireEngineSeats(engineSeats);
  const quickTimes = QUICK_TIMES.map(({ value }) => ({
    value,
    button: queryElement<HTMLButtonElement>(`[data-quick-time="${value}"]`, root),
  }));
  const movetimeRadio = queryElement<HTMLInputElement>('input[name="timeMode"][value="movetime"]', root);
  const clockRadio = queryElement<HTMLInputElement>('input[name="timeMode"][value="clock"]', root);
  const modeRadios = [movetimeRadio, clockRadio];
  const movetimeFields = queryElement<HTMLElement>(".movetime-fields", root);
  const movetimeLabels = movetimeFields.querySelectorAll<HTMLElement>(".movetime-field");
  const movetimes = engineSeats.map((seat) => ({
    seat,
    input: queryElement<HTMLInputElement>(`#${seat}-movetime`, movetimeFields),
  }));
  const clockFields = queryElement<HTMLElement>("#clock-fields", root);
  const clockInputs = [
    queryElement<HTMLInputElement>("#main-minutes", clockFields),
    queryElement<HTMLInputElement>("#main-seconds", clockFields),
    queryElement<HTMLInputElement>("#byoyomi-seconds", clockFields),
  ] as const;
  const [mainMinutes, mainSeconds, byoyomiSeconds] = clockInputs;
  const editedSeats = new Set<Seat>();

  function read(): TimeControl {
    const mode = queryElement<HTMLInputElement>('input[name="timeMode"]:checked', root).value;
    if (mode === "movetime") {
      const movetimeMs: Record<Seat, number> = { black: DEFAULT_MOVETIME_MS, white: DEFAULT_MOVETIME_MS };
      for (const { seat, input } of movetimes) movetimeMs[seat] = input.valueAsNumber;
      return { kind: "movetime", movetimeMs };
    }
    if (mode === "clock") {
      const minutes = mainMinutes.valueAsNumber;
      const seconds = mainSeconds.valueAsNumber;
      const byoyomi = byoyomiSeconds.valueAsNumber;
      const mainTimeMs = isClockValue(minutes) && isClockValue(seconds)
        ? minutes * 60_000 + seconds * 1_000
        : Number.NaN;
      const byoyomiMs = isClockValue(byoyomi) ? byoyomi * 1_000 : Number.NaN;
      return { kind: "clock", mainTimeMs, byoyomiMs };
    }
    throw new Error(`Unknown time mode: ${mode}`);
  }

  function syncView(): void {
    const time = read();
    movetimeFields.hidden = time.kind === "clock";
    for (const label of movetimeLabels) label.hidden = time.kind === "clock";
    clockFields.hidden = time.kind !== "clock";
    for (const { value, button } of quickTimes) {
      const pressed = time.kind === "clock"
        ? value === "clock"
        : value !== "clock" && engineSeats.every((seat) => time.movetimeMs[seat] === value);
      button.setAttribute("aria-pressed", String(pressed));
    }
  }

  function update(): void {
    syncView();
    options.onChange();
  }

  syncView();
  for (const { value, button } of quickTimes) {
    button.addEventListener("click", () => {
      if (value === "clock") {
        clockRadio.checked = true;
      } else {
        movetimeRadio.checked = true;
        for (const { seat, input } of movetimes) {
          input.value = String(value);
          editedSeats.add(seat);
        }
      }
      update();
    });
  }
  for (const radio of modeRadios) radio.addEventListener("change", update);
  for (const { seat, input } of movetimes) {
    input.addEventListener("input", () => {
      editedSeats.add(seat);
      update();
    });
  }
  for (const input of clockInputs) input.addEventListener("input", update);

  return {
    read,
    initialize(timeControl, preserveEdited = false): void {
      if (timeControl.kind === "movetime") {
        if (!preserveEdited) movetimeRadio.checked = true;
        for (const { seat, input } of movetimes) {
          if (preserveEdited && editedSeats.has(seat)) continue;
          input.value = String(timeControl.movetimeMs[seat]);
        }
      } else {
        clockRadio.checked = true;
        mainMinutes.value = String(Math.floor(timeControl.mainTimeMs / 60_000));
        mainSeconds.value = String((timeControl.mainTimeMs % 60_000) / 1_000);
        byoyomiSeconds.value = String(timeControl.byoyomiMs / 1_000);
      }
      update();
    },
    setLocked(locked): void {
      for (const { button } of quickTimes) button.disabled = locked;
      for (const { input } of movetimes) input.disabled = locked;
      for (const input of [...modeRadios, ...clockInputs]) input.disabled = locked;
    },
    readClockDraft(): ClockDraft {
      return [mainMinutes.value, mainSeconds.value, byoyomiSeconds.value];
    },
    restoreClockDraft(draft): void {
      mainMinutes.value = draft[0];
      mainSeconds.value = draft[1];
      byoyomiSeconds.value = draft[2];
      update();
    },
    formatSummary(): string {
      const time = read();
      if (time.kind === "clock") {
        const { mainTimeMs, byoyomiMs } = time;
        if (Number.isFinite(mainTimeMs) && Number.isFinite(byoyomiMs)) {
          return tr({
            ja: `持ち時間制 ${mainTimeMs / 1_000}秒 / 秒読み ${byoyomiMs / 1_000}秒`,
            en: `Clock ${mainTimeMs / 1_000}s / byoyomi ${byoyomiMs / 1_000}s`,
          });
        }
        return tr({ ja: "持ち時間制（時間未入力）", en: "Clock (time not entered)" });
      }

      const { movetimeMs } = time;
      const first = movetimeMs[engineSeats[0]];
      if (Number.isFinite(first) && engineSeats.every((seat) => movetimeMs[seat] === first)) return `${first}ms`;
      if (engineSeats.every((seat) => !Number.isFinite(movetimeMs[seat]))) {
        return tr({ ja: "思考時間未入力", en: "Thinking time not entered" });
      }
      return engineSeats.map((seat) => {
        const value = movetimeMs[seat];
        const label = Number.isFinite(value) ? `${value}ms` : tr({ ja: "未入力", en: "not entered" });
        return `${seatName(seat)} ${label}`;
      }).join(" / ");
    },
  };
}

function requireEngineSeats(engineSeats: readonly Seat[]): asserts engineSeats is readonly [Seat, ...Seat[]] {
  if (engineSeats.length === 0) throw new Error("At least one engine seat is required.");
}

function isClockValue(value: number): boolean {
  return Number.isInteger(value) && value >= 0;
}

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}
