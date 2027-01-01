import { createBoardView, type BoardInputHandlers, type BoardView, type DestinationQuery } from "./board";
import { queryElement } from "./dom";
import { describeGame } from "./game-summary";
import { seatName, tr } from "./i18n";
import type { BoardOrientation, Seat } from "./seat";
import type { SecondStepState } from "./board-input";
import { createPositionEditor } from "./position-editor";
import type { PositionEditor, PositionEditorOptions } from "./position-editor";
import { flipBoardOrientation, getDisplayedPly, isViewingLivePosition, type KifuState } from "./kifu";

export interface BoardPanel {
  readonly boardView: BoardView;
  bindBoardControls(): void;
  setOrientation(orientation: BoardOrientation): void;
  editPosition(options: Omit<PositionEditorOptions, "orientation">): void;
  setPosition(sfen: string, lastMove?: string): void;
  renderSecondStep(state: SecondStepState): void;
  render(kifu: KifuState): void;
}

function seatBarTemplate(seat: Seat): string {
  const mark = seat === "black" ? tr({ ja: "先", en: "B" }) : tr({ ja: "後", en: "W" });
  return `
    <div id="${seat}-seat" class="status-seat">
      <span class="seat-mark ${seat}-mark" aria-label="${seatName(seat)}">${mark}</span>
      <span id="${seat}-engine-name" class="seat-name">${tr({ ja: "未取得", en: "Unknown" })}</span>
      <span id="${seat}-activity" class="seat-activity pill"></span>
      <span id="${seat}-clock" class="clock numeric"></span>
    </div>`;
}

export function boardPanelTemplate(): string {
  return `
      <section class="board-panel" aria-label="${tr({ ja: "盤面", en: "Board" })}">
        ${seatBarTemplate("white")}
        <div id="game-board-stage" class="board-stage">
          <div id="board" aria-label="${tr({ ja: "中将棋の盤面", en: "Chu shogi board" })}"></div>
        </div>
        ${seatBarTemplate("black")}
        <p id="board-second-step" class="board-banner" role="status" hidden></p>
        <div id="position-editor-slot" hidden></div>
        <div class="position-strip">
          <span id="position-label">${tr({ ja: "現在局面", en: "Current position" })}</span>
          <span id="position-ply" class="numeric">${tr({ ja: "0手目", en: "Move 0" })}</span>
        </div>
        <div id="board-history" class="board-banner board-history" hidden>
          <span>${tr({ ja: "過去局面を閲覧中です。", en: "Viewing a past position." })}</span>
          <button id="board-return-live" class="secondary-button" type="button">${tr({ ja: "現在局面へ戻る", en: "Return to current position" })}</button>
        </div>
        <dl id="game-termination" class="status-termination" hidden>
          <div><dt>${tr({ ja: "結果", en: "Result" })}</dt><dd id="game-result"></dd></div>
          <div><dt>${tr({ ja: "終局理由", en: "Reason" })}</dt><dd id="termination-reason"></dd></div>
        </dl>
        <footer class="board-footer">
          <h2 id="status-heading">${describeGame(undefined).heading}</h2>
          <div class="board-footer-actions">
            <button id="flip-board" class="secondary-button" type="button">${tr({ ja: "盤を反転", en: "Flip board" })}</button>
            <button id="copy-game" class="secondary-button" type="button">${tr({ ja: "対局記録をコピー", en: "Copy game record" })}</button>
          </div>
        </footer>
        <p id="copy-status" class="inline-status" role="status"></p>
      </section>
  `;
}

/** Mounts the game board panel; the board asks `queryDestinations` for the squares a clicked piece reaches. */
export function createBoardPanel(
  root: ParentNode,
  initialSfen: string,
  orientation: BoardOrientation,
  queryDestinations: DestinationQuery,
  input?: BoardInputHandlers,
  onReturnLive?: () => void,
): BoardPanel {
  const flipButton = queryElement<HTMLButtonElement>("#flip-board", root);
  const returnLiveButton = queryElement<HTMLButtonElement>("#board-return-live", root);
  const historyBanner = queryElement<HTMLElement>("#board-history", root);
  const secondStepBanner = queryElement<HTMLElement>("#board-second-step", root);
  const blackSeat = queryElement<HTMLElement>("#black-seat", root);
  const whiteSeat = queryElement<HTMLElement>("#white-seat", root);
  const positionLabel = queryElement<HTMLElement>("#position-label", root);
  const positionPly = queryElement<HTMLElement>("#position-ply", root);
  const gameStage = queryElement<HTMLElement>("#game-board-stage", root);
  const editorSlot = queryElement<HTMLElement>("#position-editor-slot", root);
  let editor: PositionEditor | undefined;
  let viewingPast = false;
  let currentOrientation = orientation;
  const boardView = createBoardView(
    queryElement<HTMLElement>("#board", root),
    initialSfen,
    orientation,
    queryDestinations,
    input,
  );

  function placeSeatBars(): void {
    const blackBelow = currentOrientation === "black";
    gameStage.before(blackBelow ? whiteSeat : blackSeat);
    gameStage.after(blackBelow ? blackSeat : whiteSeat);
  }

  function setOrientation(next: BoardOrientation): void {
    if (next === currentOrientation) return;
    currentOrientation = next;
    boardView.toggleOrientation();
    editor?.toggleOrientation();
    placeSeatBars();
  }

  placeSeatBars();
  returnLiveButton.disabled = onReturnLive === undefined;
  return {
    boardView,
    bindBoardControls(): void {
      flipButton.addEventListener("click", () => setOrientation(flipBoardOrientation(currentOrientation)));
      if (onReturnLive !== undefined) returnLiveButton.addEventListener("click", onReturnLive);
    },
    setOrientation,
    editPosition(options): void {
      gameStage.hidden = true;
      blackSeat.hidden = true;
      whiteSeat.hidden = true;
      historyBanner.hidden = true;
      secondStepBanner.hidden = true;
      editorSlot.hidden = false;
      editor = createPositionEditor(editorSlot, {
        ...options,
        orientation: currentOrientation,
        finish(result): void {
          editor = undefined;
          editorSlot.hidden = true;
          gameStage.hidden = false;
          blackSeat.hidden = false;
          whiteSeat.hidden = false;
          historyBanner.hidden = !viewingPast;
          options.finish(result);
        },
      });
    },
    setPosition(sfen, lastMove): void {
      boardView.setPosition(sfen, lastMove);
    },
    renderSecondStep({ active, canFinishSingleStep }): void {
      secondStepBanner.hidden = !active || editor !== undefined;
      secondStepBanner.textContent = !active ? "" : canFinishSingleStep
        ? tr({
          ja: "2段階目を選べます。同じ升を再クリックすると1段階で確定し、候補以外の升で取り消します。",
          en: "You can choose a second step. Click the same square again to finish in one step, or click outside the candidates to cancel.",
        })
        : tr({
          ja: "2段階目を選んでください。同じ升の再クリックまたは候補以外の升で取り消します。",
          en: "Choose a second step. Click the same square again or outside the candidates to cancel.",
        });
    },
    render(kifu): void {
      viewingPast = !isViewingLivePosition(kifu);
      historyBanner.hidden = editor !== undefined || !viewingPast;
      positionPly.hidden = editor !== undefined;
      if (editor !== undefined) {
        positionLabel.textContent = tr({ ja: "開始局面を編集中", en: "Editing the start position" });
        return;
      }
      const ply = getDisplayedPly(kifu);
      positionPly.textContent = tr({ ja: `${ply}手目`, en: `Move ${ply}` });
      positionLabel.textContent = viewingPast
        ? tr({ ja: "過去局面", en: "Past position" })
        : tr({ ja: "現在局面", en: "Current position" });
    },
  };
}
