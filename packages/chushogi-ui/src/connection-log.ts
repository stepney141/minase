import { queryElement } from "./dom";
import { seatName, tr } from "./i18n";
import type { Seat } from "./seat";
import type { ConnectionLogEntry, ConnectionLogs } from "./connection-logs";

export interface ConnectionLogView {
  render(logs: ConnectionLogs): void;
}

export function logPanelTemplate(seats: readonly Seat[]): string {
  return `
    <details class="log-panel">
      <summary>
        <span><small>${tr({ ja: "通信記録", en: "Engine communication" })}</small>${tr({ ja: "接続ログ", en: "Connection log" })}</span>
        <span id="log-count" class="numeric">${seats.map((seat) => `${seatName(seat)} ${tr({ ja: "0行", en: "0 lines" })}`).join(" / ")}</span>
      </summary>
      <div class="log-columns${seats.length === 1 ? " single-seat" : ""}">
        ${seats.map((seat) => logSeatTemplate(seat)).join("")}
      </div>
    </details>
  `;
}

function logSeatTemplate(seat: Seat): string {
  return `
        <section aria-labelledby="${seat}-log-heading">
          <h2 id="${seat}-log-heading">${tr({ ja: `${seatName(seat)}エンジン`, en: `${seatName(seat)} engine` })}</h2>
          <div id="${seat}-log" class="log-lines"></div>
        </section>`;
}

export function createConnectionLog(
  root: ParentNode,
  seats: readonly Seat[],
): ConnectionLogView {
  const count = queryElement<HTMLElement>("#log-count", root);
  const containers = new Map(
    seats.map((seat) => [
      seat,
      queryElement<HTMLDivElement>(`#${seat}-log`, root),
    ]),
  );
  return {
    render(logs): void {
      renderConnectionLogs(seats, containers, count, logs);
    },
  };
}

export function renderConnectionLogs(
  seats: readonly Seat[],
  containers: ReadonlyMap<Seat, HTMLDivElement>,
  count: HTMLElement,
  logs: ConnectionLogs,
): void {
  for (const seat of seats) {
    const container = containers.get(seat);
    if (container === undefined) {
      throw new Error(tr({ ja: `${seat}の接続ログ欄がありません。`, en: `Missing connection log for ${seatName(seat)}.` }));
    }
    renderSeatLog(container, logs[seat]);
  }
  count.textContent = seats
    .map((seat) => {
      const lines = logs[seat].length;
      return `${seatName(seat)} ${tr({ ja: `${lines}行`, en: `${lines} ${lines === 1 ? "line" : "lines"}` })}`;
    })
    .join(" / ");
}

export function renderSeatLog(
  container: HTMLDivElement,
  entries: readonly ConnectionLogEntry[],
): void {
  container.replaceChildren();
  if (entries.length === 0) {
    const empty = document.createElement("p");
    empty.className = "empty-state";
    empty.textContent = tr({
      ja: "接続後のエンジン通信を直近200行まで表示します。",
      en: "Shows up to the last 200 lines of engine communication once connected.",
    });
    container.append(empty);
    return;
  }
  for (const entry of entries) {
    const line = document.createElement("code");
    line.className = entry.direction;
    const prefix =
      entry.direction === "sent"
        ? "→"
        : entry.direction === "received"
          ? "←"
          : "!";
    line.textContent = `${prefix} ${entry.line}`;
    container.append(line);
  }
}
