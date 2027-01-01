import { Shogiground } from "shogiground";
import type { Color, MouchEvent, Piece } from "shogiground/types";

import { chuRoleFromForsyth, chuRoleToForsyth } from "./board";
import { queryElement } from "./dom";
import { seatName, tr } from "./i18n";
import type { BoardOrientation } from "./seat";
import type { PositionPreviewQuery } from "./position-preview";
import {
  INITIAL_START_POSITION,
  formatStartPosition,
  mateDefenderRoyalError,
  missingRoyalSeats,
  normalizeExtendedSfen,
  parseStartPosition,
  replaceSfenBoard,
  replaceSfenTurn,
} from "./start-position";
import type { StartPosition } from "./start-position";

export interface PositionDraft {
  readonly startPosition: StartPosition;
  readonly boardSfen: string;
  readonly boards: readonly string[];
  readonly canonicalMoves: readonly string[];
}

export interface PositionEditorOptions {
  readonly initial: PositionDraft;
  readonly orientation: BoardOrientation;
  readonly rules: string;
  readonly preview: PositionPreviewQuery;
  readonly finish: (result?: PositionDraft) => void;
}

export interface PositionEditor {
  toggleOrientation(): void;
}

function pieceGroups() {
  return [
  { label: tr({ ja: "成っていない駒", en: "Unpromoted pieces" }), pieces: {
    l: tr({ ja: "香車", en: "Lance" }),
    f: tr({ ja: "猛豹", en: "Ferocious Leopard" }),
    c: tr({ ja: "銅将", en: "Copper General" }),
    s: tr({ ja: "銀将", en: "Silver General" }),
    g: tr({ ja: "金将", en: "Gold General" }),
    k: tr({ ja: "王将", en: "King" }),
    e: tr({ ja: "醉象", en: "Drunk Elephant" }),
    a: tr({ ja: "反車", en: "Reverse Chariot" }),
    b: tr({ ja: "角行", en: "Bishop" }),
    t: tr({ ja: "盲虎", en: "Blind Tiger" }),
    o: tr({ ja: "麒麟", en: "Kirin" }),
    x: tr({ ja: "鳳凰", en: "Phoenix" }),
    m: tr({ ja: "横行", en: "Side Mover" }),
    v: tr({ ja: "竪行", en: "Vertical Mover" }),
    r: tr({ ja: "飛車", en: "Rook" }),
    h: tr({ ja: "龍馬", en: "Dragon Horse" }),
    d: tr({ ja: "龍王", en: "Dragon King" }),
    n: tr({ ja: "獅子", en: "Lion" }),
    q: tr({ ja: "奔王", en: "Free King" }),
    p: tr({ ja: "歩兵", en: "Pawn" }),
    i: tr({ ja: "仲人", en: "Go-Between" }),
  } },
  { label: tr({ ja: "成った駒", en: "Promoted pieces" }), pieces: {
    "+l": tr({ ja: "白駒（成香）", en: "White Horse (promoted Lance)" }),
    "+f": tr({ ja: "角行（成猛豹）", en: "Bishop (promoted Ferocious Leopard)" }),
    "+c": tr({ ja: "横行（成銅）", en: "Side Mover (promoted Copper)" }),
    "+s": tr({ ja: "竪行（成銀）", en: "Vertical Mover (promoted Silver)" }),
    "+g": tr({ ja: "飛車（成金）", en: "Rook (promoted Gold)" }),
    "+e": tr({ ja: "太子", en: "Crown Prince" }),
    "+a": tr({ ja: "鯨鯢（成反車）", en: "Whale (promoted Reverse Chariot)" }),
    "+b": tr({ ja: "龍馬（成角）", en: "Dragon Horse (promoted Bishop)" }),
    "+t": tr({ ja: "飛鹿（成盲虎）", en: "Flying Stag (promoted Blind Tiger)" }),
    "+o": tr({ ja: "獅子（成麒麟）", en: "Lion (promoted Kirin)" }),
    "+x": tr({ ja: "奔王（成鳳凰）", en: "Free King (promoted Phoenix)" }),
    "+m": tr({ ja: "奔猪（成横行）", en: "Free Boar (promoted Side Mover)" }),
    "+v": tr({ ja: "飛牛（成竪行）", en: "Flying Ox (promoted Vertical Mover)" }),
    "+r": tr({ ja: "龍王（成飛）", en: "Dragon King (promoted Rook)" }),
    "+h": tr({ ja: "角鷹（成龍馬）", en: "Horned Falcon (promoted Dragon Horse)" }),
    "+d": tr({ ja: "飛鷲（成龍王）", en: "Soaring Eagle (promoted Dragon King)" }),
    "+p": tr({ ja: "金将（と金）", en: "Gold General (Tokin)" }),
    "+i": tr({ ja: "醉象（成仲人）", en: "Drunk Elephant (promoted Go-Between)" }),
  } },
  ];
}

const EMPTY_BOARD = Array(12).fill("12").join("/");

function pieceBoxTemplate(color: Color): string {
  const seat = seatName(color === "sente" ? "black" : "white");
  return `
    <div class="position-piece-box sg-wrap" role="group" aria-label="${tr({ ja: `${seat}の駒箱`, en: `${seat} piece box` })}" data-color="${color}">
      ${pieceGroups().map(({ label, pieces }) => `
        <div class="position-piece-group" role="group" aria-label="${label}">
          ${Object.entries(pieces).map(([letter, pieceName]) => {
            const name = letter === "k" && color === "gote" ? tr({ ja: "玉将", en: "King" }) : pieceName;
            return `
            <button type="button" data-piece="${letter}" aria-pressed="false"
              aria-label="${tr({ ja: `${seat}の${name}`, en: `${seat} ${name}` })}"
              title="${name}">
              <piece class="${chuRoleFromForsyth(letter)} ${color}" aria-hidden="true"></piece>
            </button>`;
          }).join("")}
        </div>`).join("")}
    </div>`;
}

function boardField(sfen: string): string {
  return sfen.slice(0, sfen.indexOf(" "));
}

export function createPositionEditor(container: HTMLElement, options: PositionEditorOptions): PositionEditor {
  return createEditor(container, options, (sfen) => {
    const missing = missingRoyalSeats(sfen);
    if (missing.length === 0) return undefined;
    const seats = missing.map(seatName);
    return tr({
      ja: `${seats.join("と")}の王駒がありません。`,
      en: `${seats.join(" and ")} ${seats.length === 1 ? "has" : "have"} no royal piece.`,
    });
  });
}

/** Opens a mate diagram editor that requires royals only on the defending side. */
export function createMatePositionEditor(container: HTMLElement, options: PositionEditorOptions): PositionEditor {
  return createEditor(container, options, mateDefenderRoyalError);
}

function createEditor(
  container: HTMLElement,
  { initial, orientation, rules, preview, finish }: PositionEditorOptions,
  royalError: (sfen: string) => string | undefined,
): PositionEditor {
  container.innerHTML = `
    <div class="position-editor">
      <div class="position-editor-actions">
        <div class="segment-control" role="group" aria-label="${tr({ ja: "盤面編集の道具", en: "Position editing tools" })}">
          <button type="button" id="position-editor-move" aria-pressed="true">${tr({ ja: "移動", en: "Move" })}</button>
          <button type="button" id="position-editor-erase" aria-pressed="false">${tr({ ja: "消去", en: "Erase" })}</button>
        </div>
        <button type="button" class="secondary-button" id="position-editor-initial">${tr({ ja: "初期局面", en: "Initial position" })}</button>
        <button type="button" class="secondary-button" id="position-editor-clear">${tr({ ja: "全消去", en: "Clear all" })}</button>
        <button type="button" class="primary-button" id="position-editor-apply">${tr({ ja: "適用", en: "Apply" })}</button>
        <button type="button" class="secondary-button" id="position-editor-cancel">${tr({ ja: "取消", en: "Cancel" })}</button>
      </div>
      ${pieceBoxTemplate("gote")}
      <div class="board-stage position-editor-stage">
        <div id="position-editor-board" aria-label="${tr({ ja: "編集用の盤面", en: "Position editor board" })}"></div>
      </div>
      ${pieceBoxTemplate("sente")}
      <label class="field position-editor-turn">
        <span>${tr({ ja: "手番", en: "Side to move" })}</span>
        <select id="position-editor-turn">
          <option value="b">${tr({ ja: "先手番", en: "Black to move" })}</option>
          <option value="w">${tr({ ja: "後手番", en: "White to move" })}</option>
        </select>
      </label>
      <label class="field">
        <span>${tr({ ja: "開始指定（拡張SFENまたはpositionコマンド）", en: "Start position (extended SFEN or position command)" })}</span>
        <textarea id="position-editor-source" rows="1" wrap="off" spellcheck="false"
          aria-describedby="position-editor-error"></textarea>
      </label>
      <small id="position-editor-error" class="field-error" role="alert"></small>
    </div>`;
  const board = queryElement<HTMLElement>("#position-editor-board", container);
  const boardStage = queryElement<HTMLElement>(".position-editor-stage", container);
  const senteBox = queryElement<HTMLElement>('[data-color="sente"]', container);
  const goteBox = queryElement<HTMLElement>('[data-color="gote"]', container);
  const source = queryElement<HTMLTextAreaElement>("#position-editor-source", container);
  const turn = queryElement<HTMLSelectElement>("#position-editor-turn", container);
  const move = queryElement<HTMLButtonElement>("#position-editor-move", container);
  const erase = queryElement<HTMLButtonElement>("#position-editor-erase", container);
  const apply = queryElement<HTMLButtonElement>("#position-editor-apply", container);
  const error = queryElement<HTMLElement>("#position-editor-error", container);
  let draft = initial;
  let confirmed = true;
  let inputError = "";
  let revision = 0;
  let closed = false;
  let selected = move;
  let selectedPiece: Piece | undefined;

  const api = Shogiground({
    sfen: { board: boardField(draft.boardSfen) },
    orientation: orientation === "black" ? "sente" : "gote",
    coordinates: { enabled: true, files: "numeric", ranks: "engine" },
    forsyth: { fromForsyth: chuRoleFromForsyth, toForsyth: chuRoleToForsyth },
    activeColor: "both",
    movable: { free: true, showDests: false },
    droppable: { free: true, showDests: false },
    draggable: { deleteOnDropOff: true },
    selectable: { enabled: true },
    premovable: { enabled: false },
    predroppable: { enabled: false },
    animation: { enabled: false },
    drawable: { enabled: false, visible: false },
    highlight: { lastDests: false },
    disableContextMenu: true,
    events: {
      change(): void {
        if (closed) return;
        syncBoard();
        restorePieceSelection();
      },
    },
  }, { board });

  function placePieceBoxes(): void {
    const senteBelow = api.state.orientation === "sente";
    boardStage.before(senteBelow ? goteBox : senteBox);
    boardStage.after(senteBelow ? senteBox : goteBox);
    for (const box of [senteBox, goteBox]) {
      box.classList.toggle("orientation-sente", senteBelow);
      box.classList.toggle("orientation-gote", !senteBelow);
    }
  }

  function restorePieceSelection(): void {
    // change is deferred by Shogiground; use the current tool, not the one at the time of the move.
    if (selectedPiece !== undefined && api.state.selectedPiece === undefined) {
      api.selectPiece(selectedPiece, true, true);
    }
  }

  function selectTool(button: HTMLButtonElement, piece?: Piece): void {
    if (selected !== button) {
      selected.setAttribute("aria-pressed", "false");
      selected = button;
      selected.setAttribute("aria-pressed", "true");
      selectedPiece = piece;
      api.cancelMoveOrDrop();
      api.set({
        draggable: { deleteOnDropOff: selected === move },
        selectable: { deleteOnTouch: selected === erase },
      });
    }
    restorePieceSelection();
  }

  function renderStatus(): void {
    const royalMessage = royalError(draft.boardSfen);
    apply.disabled = !confirmed || royalMessage !== undefined;
    error.textContent = inputError || royalMessage || "";
  }

  function setDraft(next: PositionDraft): void {
    draft = next;
    confirmed = true;
    inputError = "";
    turn.value = draft.boardSfen.split(" ", 2)[1]!;
    renderStatus();
  }

  function showBoard(sfen: string): void {
    api.cancelMoveOrDrop();
    api.set({ sfen: { board: boardField(sfen) } });
    restorePieceSelection();
  }

  function setPositionOnly(sfen: string): void {
    revision += 1;
    setDraft({ startPosition: { baseSfen: sfen, moves: [] }, boardSfen: sfen, boards: [], canonicalMoves: [] });
    source.value = sfen;
  }

  function syncBoard(): void {
    const boardSfen = api.getBoardSfen();
    if (boardSfen !== boardField(draft.boardSfen)) {
      setPositionOnly(replaceSfenBoard(draft.boardSfen, boardSfen));
    }
  }

  function isCurrent(request: number): boolean {
    if (closed) return false;
    // A board edit can precede the timer that delivers its change event.
    syncBoard();
    return request === revision;
  }

  async function readSource(): Promise<void> {
    const text = source.value;
    syncBoard();
    if (source.value !== text) source.value = text;
    const request = ++revision;
    confirmed = false;
    inputError = "";
    let startPosition: StartPosition;
    try {
      startPosition = parseStartPosition(text);
    } catch (cause: unknown) {
      inputError = cause instanceof Error ? cause.message : String(cause);
      renderStatus();
      return;
    }
    if (startPosition.moves.length === 0) {
      showBoard(startPosition.baseSfen);
      setDraft({ startPosition, boardSfen: startPosition.baseSfen, boards: [], canonicalMoves: [] });
      return;
    }
    if (rules === "") {
      inputError = tr({
        ja: "着手列つきの開始指定には規則の選択が必要です。",
        en: "Select rules to use a start position with a list of moves.",
      });
      renderStatus();
      return;
    }
    renderStatus();
    let next: PositionDraft;
    try {
      const { sfen, boards, canonicalMoves } = await preview(startPosition.baseSfen, startPosition.moves, rules);
      if (!Array.isArray(canonicalMoves) || canonicalMoves.length !== startPosition.moves.length) {
        throw new Error(tr({
          ja: "入力着手と正規化済み着手の数が一致しません。",
          en: "The numbers of input moves and canonical moves do not match.",
        }));
      }
      if (!Array.isArray(boards) || boards.length !== startPosition.moves.length) {
        throw new Error(tr({
          ja: "読み込んだ着手と盤面の数が一致しません。",
          en: "The numbers of loaded moves and board positions do not match.",
        }));
      }
      next = { startPosition, boardSfen: normalizeExtendedSfen(sfen), boards, canonicalMoves };
    } catch (cause: unknown) {
      if (isCurrent(request)) {
        inputError = cause instanceof Error ? cause.message : String(cause);
        renderStatus();
      }
      return;
    }
    if (!isCurrent(request)) return;
    showBoard(next.boardSfen);
    setDraft(next);
  }

  function end(result?: PositionDraft): void {
    closed = true;
    api.destroy();
    container.replaceChildren();
    if (result === undefined) finish();
    else finish(result);
  }

  for (const [color, box] of [["sente", senteBox], ["gote", goteBox]] as const) {
    for (const button of box.querySelectorAll<HTMLButtonElement>("button[data-piece]")) {
      const role = chuRoleFromForsyth(button.dataset.piece!);
      if (role === undefined) throw new Error(tr({
        ja: `駒箱に不明な駒があります: ${button.dataset.piece}`,
        en: `Unknown piece in the piece box: ${button.dataset.piece}.`,
      }));
      const piece: Piece = { role, color };
      button.addEventListener("click", () => selectTool(button, piece));
      function startDrag(event: MouchEvent): void {
        if ((event.button !== undefined && event.button !== 0) || (event.touches && event.touches.length !== 1)) return;
        if (event.touches && event.cancelable) event.preventDefault();
        selectTool(button, piece);
        api.dragNewPiece(piece, event, true);
      }
      button.addEventListener("mousedown", startDrag);
      button.addEventListener("touchstart", startDrag, { passive: false });
    }
  }
  move.addEventListener("click", () => selectTool(move));
  erase.addEventListener("click", () => selectTool(erase));
  source.addEventListener("input", () => void readSource());
  turn.addEventListener("change", () => {
    const value = turn.value;
    if (value !== "b" && value !== "w") throw new Error(tr({
      ja: `手番が不正です: ${value}`,
      en: `Invalid side to move: ${value}.`,
    }));
    setPositionOnly(replaceSfenTurn(replaceSfenBoard(draft.boardSfen, api.getBoardSfen()), value));
  });
  queryElement<HTMLButtonElement>("#position-editor-initial", container).addEventListener("click", () => {
    showBoard(INITIAL_START_POSITION.baseSfen);
    setPositionOnly(INITIAL_START_POSITION.baseSfen);
  });
  queryElement<HTMLButtonElement>("#position-editor-clear", container).addEventListener("click", () => {
    const sfen = replaceSfenBoard(draft.boardSfen, EMPTY_BOARD);
    showBoard(sfen);
    setPositionOnly(sfen);
  });
  apply.addEventListener("click", () => {
    syncBoard();
    if (!apply.disabled) end(draft);
  });
  queryElement<HTMLButtonElement>("#position-editor-cancel", container).addEventListener("click", () => end());

  placePieceBoxes();
  source.value = formatStartPosition(draft.startPosition);
  setDraft(draft);

  return {
    toggleOrientation(): void {
      api.toggleOrientation();
      placePieceBoxes();
      restorePieceSelection();
    },
  };
}
