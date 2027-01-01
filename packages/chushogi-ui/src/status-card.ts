import { queryElement } from "./dom";
import { tr } from "./i18n";
import type { Seat } from "./seat";
import { describeClock } from "./clock";
import { activityLabel, describeGame } from "./game-summary";
import type { ClockSnapshot, GameView } from "./game-view";

export interface GameStatus {
  readonly engineNames: Readonly<Record<Seat, string>>;
  readonly snapshot: GameView | undefined;
}

export interface StatusCard {
  bindCopyButton(copyText: () => string): void;
  renderClocks(clock: ClockSnapshot | undefined, now: number): void;
  render(status: GameStatus): void;
}

interface StatusElements {
  readonly engineNames: Readonly<Record<Seat, HTMLElement>>;
  readonly heading: HTMLElement;
  readonly seats: Readonly<Record<Seat, HTMLElement>>;
  readonly activities: Readonly<Record<Seat, HTMLElement>>;
  readonly termination: HTMLElement;
  readonly clocks: Readonly<Record<Seat, HTMLElement>>;
  readonly result: HTMLElement;
  readonly terminationReason: HTMLElement;
  readonly copyButton: HTMLButtonElement;
  readonly copyStatus: HTMLElement;
}

export function createStatusCard(root: ParentNode): StatusCard {
  const elements: StatusElements = {
    engineNames: {
      black: queryElement<HTMLElement>("#black-engine-name", root),
      white: queryElement<HTMLElement>("#white-engine-name", root),
    },
    heading: queryElement<HTMLElement>("#status-heading", root),
    seats: {
      black: queryElement<HTMLElement>("#black-seat", root),
      white: queryElement<HTMLElement>("#white-seat", root),
    },
    activities: {
      black: queryElement<HTMLElement>("#black-activity", root),
      white: queryElement<HTMLElement>("#white-activity", root),
    },
    termination: queryElement<HTMLElement>("#game-termination", root),
    clocks: {
      black: queryElement<HTMLElement>("#black-clock", root),
      white: queryElement<HTMLElement>("#white-clock", root),
    },
    result: queryElement<HTMLElement>("#game-result", root),
    terminationReason: queryElement<HTMLElement>("#termination-reason", root),
    copyButton: queryElement<HTMLButtonElement>("#copy-game", root),
    copyStatus: queryElement<HTMLElement>("#copy-status", root),
  };
  return {
    bindCopyButton(copyText): void {
      bindCopyButton(elements, copyText);
    },
    renderClocks(clock, now): void {
      renderClocks(elements.clocks, clock, now);
    },
    render(status): void {
      renderGameStatus(elements, status);
    },
  };
}

export function renderClocks(
  elements: Readonly<Record<Seat, HTMLElement>>,
  clock: ClockSnapshot | undefined,
  now: number,
): void {
  if (clock === undefined) {
    for (const seat of ["black", "white"] as const) {
      elements[seat].textContent = "";
      elements[seat].classList.toggle("running", false);
    }
    return;
  }
  const descriptions = describeClock(clock, now);
  for (const seat of ["black", "white"] as const) {
    const description = descriptions[seat];
    elements[seat].textContent = tr({
      ja: `${description.main} / 秒読み ${description.byoyomi}`,
      en: `${description.main} / Byoyomi ${description.byoyomi}`,
    });
    elements[seat].classList.toggle("running", clock.running?.seat === seat);
  }
}

export function renderGameStatus(
  elements: StatusElements,
  status: GameStatus,
): void {
  const summary = describeGame(status.snapshot);
  elements.heading.textContent = summary.heading;
  elements.engineNames.black.textContent = status.engineNames.black;
  elements.engineNames.white.textContent = status.engineNames.white;
  elements.termination.hidden = summary.termination === undefined;
  elements.result.textContent = summary.termination?.result ?? "";
  elements.terminationReason.textContent = summary.termination?.reason ?? "";
  for (const seat of ["black", "white"] as const) {
    const snapshot = status.snapshot;
    const activity =
      snapshot?.phase === "playing" && snapshot.activeSeat === seat
        ? snapshot.turnActivity
        : undefined;
    const pondering = snapshot?.phase === "playing" && snapshot.ponderingSeats.includes(seat);
    elements.activities[seat].textContent =
      activity !== undefined
        ? tr({ ja: `手番 · ${activityLabel(activity)}`, en: `Turn · ${activityLabel(activity)}` })
        : pondering ? activityLabel("pondering") : "";
    elements.seats[seat].classList.toggle("active", activity !== undefined);
  }
}

export function bindCopyButton(
  elements: Pick<StatusElements, "copyButton" | "copyStatus">,
  copyText: () => string,
): void {
  elements.copyButton.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(copyText());
      elements.copyStatus.textContent = tr({
        ja: "対局情報をクリップボードへコピーしました。",
        en: "Game information copied to the clipboard.",
      });
      elements.copyStatus.classList.toggle("error", false);
    } catch (error: unknown) {
      const message = error instanceof Error ? error.message : String(error);
      elements.copyStatus.textContent = tr({
        ja: `コピーできませんでした: ${message}`,
        en: `Could not copy: ${message}`,
      });
      elements.copyStatus.classList.toggle("error", true);
    }
  });
}
