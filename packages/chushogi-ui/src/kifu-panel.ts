import { queryElement } from "./dom";
import { tr } from "./i18n";
import {
  getDisplayedPly,
  isViewingLivePosition,
  viewKifuPly,
  viewLivePosition,
  viewNextPosition,
  viewPreviousPosition,
  type KifuState,
} from "./kifu";

export interface KifuPanel {
  bindKifuControls(): void;
  render(kifu: KifuState, moves: readonly string[], resetScroll?: boolean): void;
  revealDisplayed(): void;
}

interface KifuElements {
  readonly moveCount: HTMLElement;
  readonly list: HTMLDivElement;
  readonly first: HTMLButtonElement;
  readonly previous: HTMLButtonElement;
  readonly next: HTMLButtonElement;
  readonly live: HTMLButtonElement;
}

export function kifuTemplate(): string {
  return `
        <section class="card kifu-card" aria-labelledby="kifu-heading">
          <div class="section-heading compact-heading">
            <div>
              <p class="section-kicker">${tr({ ja: "USI着手列", en: "USI move list" })}</p>
              <h2 id="kifu-heading">${tr({ ja: "棋譜", en: "Moves" })}</h2>
            </div>
            <span id="move-count" class="count-badge numeric">${tr({ ja: "0手", en: "0 moves" })}</span>
          </div>
          <div id="kifu-list" class="kifu-list"></div>
          <nav class="position-navigation" aria-label="${tr({ ja: "過去局面の移動", en: "Position navigation" })}">
            <button id="first-position" type="button">${tr({ ja: "最初の局面", en: "First position" })}</button>
            <button id="previous-position" type="button">${tr({ ja: "1手戻る", en: "Previous move" })}</button>
            <button id="next-position" type="button">${tr({ ja: "1手進む", en: "Next move" })}</button>
            <button id="live-position" type="button">${tr({ ja: "現在局面", en: "Current position" })}</button>
          </nav>
        </section>
  `;
}

export function createKifuPanel(
  root: ParentNode,
  getKifu: () => KifuState,
  navigateTo: (nextKifu: KifuState) => void,
): KifuPanel {
  const elements: KifuElements = {
    moveCount: queryElement<HTMLElement>("#move-count", root),
    list: queryElement<HTMLDivElement>("#kifu-list", root),
    first: queryElement<HTMLButtonElement>("#first-position", root),
    previous: queryElement<HTMLButtonElement>("#previous-position", root),
    next: queryElement<HTMLButtonElement>("#next-position", root),
    live: queryElement<HTMLButtonElement>("#live-position", root),
  };
  let previousDisplayedPly: number | undefined;
  let pendingReveal = false;
  return {
    bindKifuControls(): void {
      bindKifuControls(elements, getKifu, navigateTo);
    },
    render(kifu, moves, resetScroll = false): void {
      const displayedPly = getDisplayedPly(kifu);
      const shouldReveal = resetScroll || displayedPly !== previousDisplayedPly;
      renderKifu(elements, kifu, moves, navigateTo, displayedPly);
      if (shouldReveal) {
        if (elements.list.clientHeight === 0) {
          pendingReveal = true;
        } else {
          revealKifuPly(elements.list, displayedPly);
          pendingReveal = false;
        }
      }
      previousDisplayedPly = displayedPly;
    },
    revealDisplayed(): void {
      if (!pendingReveal || previousDisplayedPly === undefined || elements.list.clientHeight === 0) return;
      revealKifuPly(elements.list, previousDisplayedPly);
      pendingReveal = false;
    },
  };
}

export function bindKifuControls(
  elements: Pick<KifuElements, "first" | "previous" | "next" | "live">,
  getKifu: () => KifuState,
  navigateTo: (nextKifu: KifuState) => void,
): void {
  elements.first.addEventListener("click", () =>
    navigateTo(viewKifuPly(getKifu(), 0)),
  );
  elements.previous.addEventListener("click", () =>
    navigateTo(viewPreviousPosition(getKifu())),
  );
  elements.next.addEventListener("click", () =>
    navigateTo(viewNextPosition(getKifu())),
  );
  elements.live.addEventListener("click", () =>
    navigateTo(viewLivePosition(getKifu())),
  );
}

function renderKifu(
  elements: KifuElements,
  kifu: KifuState,
  moves: readonly string[],
  navigateTo: (nextKifu: KifuState) => void,
  displayedPly: number,
): void {
  const live = isViewingLivePosition(kifu);
  elements.moveCount.textContent = tr({
    ja: `${moves.length}手`,
    en: `${moves.length} ${moves.length === 1 ? "move" : "moves"}`,
  });
  const scrollTop = elements.list.scrollTop;
  elements.list.replaceChildren();
  if (moves.length === 0) {
    const empty = document.createElement("p");
    empty.className = "empty-state";
    empty.textContent = tr({
      ja: "対局開始前です。対局設定を確認してから開始してください。",
      en: "The game has not started. Check the game settings, then start a game.",
    });
    elements.list.append(empty);
  } else {
    for (const [index, move] of moves.entries()) {
      const ply = index + 1;
      const button = document.createElement("button");
      button.type = "button";
      button.className = ply === displayedPly && !live ? "selected" : "";
      button.innerHTML = `<span class="numeric">${ply}</span><code></code>` +
        (ply <= kifu.loadedPlyCount ? `<span class="kifu-loaded">${tr({ ja: "読込", en: "Loaded" })}</span>` : "");
      const code = button.querySelector("code");
      if (code === null) {
        throw new Error(tr({ ja: "棋譜ボタンのcode要素がありません。", en: "The move button has no code element." }));
      }
      code.textContent = move;
      if (ply <= kifu.entries.length) {
        button.addEventListener("click", () =>
          navigateTo(viewKifuPly(kifu, ply)),
        );
      } else {
        button.disabled = true;
        button.title = tr({
          ja: "この手の盤面はstate応答前のため未取得です。",
          en: "The position for this move has not yet been received in a state response.",
        });
      }
      elements.list.append(button);
    }
  }
  elements.list.scrollTop = scrollTop;
  elements.first.disabled = displayedPly === 0;
  elements.previous.disabled = displayedPly === 0;
  elements.next.disabled = live;
  elements.live.disabled = live;
}

function revealKifuPly(list: HTMLDivElement, ply: number): void {
  if (ply === 0) {
    list.scrollTop = 0;
    return;
  }
  const row = list.children[ply - 1];
  if (row === undefined) throw new Error(tr({
    ja: `棋譜${ply}手目の行がありません。`,
    en: `Missing game record row for move ${ply}.`,
  }));
  const bounds = row.getBoundingClientRect();
  const top = list.getBoundingClientRect().top + list.clientTop;
  const bottom = top + list.clientHeight;
  if (bounds.top < top) {
    list.scrollTop += bounds.top - top;
  } else if (bounds.bottom > bottom) {
    list.scrollTop += bounds.bottom - bottom;
  }
}
