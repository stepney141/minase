import { queryElement } from "./dom";
import { evalCardTemplate } from "./eval-graph";
import { tr } from "./i18n";
import { kifuTemplate } from "./kifu-panel";

export type GameTabId = "settings" | "kifu" | "log";

export interface GameTabs {
  select(id: GameTabId): void;
  selectPlayTab(): void;
}

const GAME_TABS = [
  { id: "settings", label: { ja: "対局", en: "Game" } },
  { id: "kifu", label: { ja: "棋譜・解析", en: "Moves & Analysis" } },
  { id: "log", label: { ja: "ログ", en: "Log" } },
] as const;

export function gameTabsTemplate(): string {
  const label = tr({ ja: "対局情報", en: "Game information" });
  return `
    <section class="card game-tabs" aria-label="${label}">
      <div class="tab-list" role="tablist" aria-label="${label}">
        ${GAME_TABS.map(({ id, label }) => {
          const selected = id === "settings";
          return `<button id="tab-${id}" type="button" role="tab" aria-controls="${id}-slot" aria-selected="${selected}" tabindex="${selected ? 0 : -1}">${tr(label)}</button>`;
        }).join("\n        ")}
      </div>
      <div id="settings-slot" role="tabpanel" aria-labelledby="tab-settings" tabindex="0"></div>
      <div id="kifu-slot" role="tabpanel" aria-labelledby="tab-kifu" tabindex="0" hidden>
        ${kifuTemplate()}
        <div id="search-slot"></div>
        ${evalCardTemplate()}
      </div>
      <div id="log-slot" role="tabpanel" aria-labelledby="tab-log" tabindex="0" hidden></div>
    </section>
  `;
}

export function createGameTabs(root: ParentNode, onShowKifu: () => void): GameTabs {
  const tabs = GAME_TABS.map(({ id }) => ({
    id,
    button: queryElement<HTMLButtonElement>(`#tab-${id}`, root),
    panel: queryElement<HTMLElement>(`#${id}-slot`, root),
  }));
  let lastPlayTab: GameTabId = "kifu";

  function selectTab(next: (typeof tabs)[number]): void {
    if (next.id !== "settings") lastPlayTab = next.id;
    if (!next.panel.hidden) return;
    const ownerDoc = root instanceof Document ? root : root.ownerDocument;
    const active = ownerDoc?.activeElement ?? null;
    const outgoing = tabs.find((tab) => !tab.panel.hidden);
    const shouldMoveFocus = outgoing !== undefined && active !== null && (
      active === outgoing.button || outgoing.panel.contains(active)
    );
    for (const tab of tabs) {
      const selected = tab === next;
      tab.button.setAttribute("aria-selected", String(selected));
      tab.button.tabIndex = selected ? 0 : -1;
      tab.panel.hidden = !selected;
    }
    if (shouldMoveFocus) next.button.focus();
    if (next.id === "kifu") onShowKifu();
  }

  function select(id: GameTabId): void {
    const next = tabs.find((tab) => tab.id === id);
    if (next === undefined) throw new Error(`Unknown game tab: ${id}`);
    selectTab(next);
  }

  for (const [index, tab] of tabs.entries()) {
    tab.button.addEventListener("click", (event) => {
      event.preventDefault();
      selectTab(tab);
      tab.button.focus();
    });
    tab.button.addEventListener("keydown", (event) => {
      let nextIndex: number;
      switch (event.key) {
        case "ArrowRight": nextIndex = (index + 1) % tabs.length; break;
        case "ArrowLeft": nextIndex = (index + tabs.length - 1) % tabs.length; break;
        case "Home": nextIndex = 0; break;
        case "End": nextIndex = tabs.length - 1; break;
        default: return;
      }
      const next = tabs[nextIndex];
      if (next === undefined) throw new Error(`No game tab at index ${nextIndex}.`);
      event.preventDefault();
      selectTab(next);
      next.button.focus();
    });
  }

  return {
    select,
    selectPlayTab(): void {
      select(lastPlayTab);
    },
  };
}
