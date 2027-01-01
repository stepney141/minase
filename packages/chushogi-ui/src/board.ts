import { Shogiground } from "shogiground";
import type { Config } from "shogiground/config";
import { sfenToBoard } from "shogiground/sfen";
import type { Key, Piece } from "shogiground/types";

import { tr } from "./i18n";
import type { BoardOrientation, Seat } from "./seat";

export const INITIAL_BOARD_SFEN =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1";

const CHU_ROLES: Readonly<Record<string, string>> = {
  l: "lance",
  "+l": "whitehorse",
  f: "leopard",
  "+f": "bishoppromoted",
  c: "copper",
  "+c": "sidemoverpromoted",
  s: "silver",
  "+s": "verticalmoverpromoted",
  g: "gold",
  "+g": "rookpromoted",
  k: "king",
  e: "elephant",
  "+e": "prince",
  a: "chariot",
  "+a": "whale",
  b: "bishop",
  "+b": "horsepromoted",
  t: "tiger",
  "+t": "stag",
  o: "kirin",
  "+o": "lionpromoted",
  x: "phoenix",
  "+x": "queenpromoted",
  m: "sidemover",
  "+m": "boar",
  v: "verticalmover",
  "+v": "ox",
  r: "rook",
  "+r": "dragonpromoted",
  h: "horse",
  "+h": "falcon",
  d: "dragon",
  "+d": "eagle",
  n: "lion",
  q: "queen",
  p: "pawn",
  "+p": "promotedpawn",
  i: "gobetween",
  "+i": "elephantpromoted",
};

const CHU_FORSYTH = new Map(Object.entries(CHU_ROLES).map(([forsyth, role]) => [role, forsyth]));

export interface BoardView {
  setPosition(sfen: string, lastMove?: string): void;
  setInput(
    input:
      | {
          readonly color: Seat;
          readonly dests: ReadonlyMap<Key, readonly Key[]>;
          readonly selected?: Key;
        }
      | undefined,
  ): void;
  toggleOrientation(): void;
  destroy(): void;
}

export interface BoardInputHandlers {
  readonly onMove: (orig: Key, dest: Key, promote: boolean) => void;
  readonly onSelect: (key: Key) => void;
  readonly onUnselect: (key: Key) => void;
  readonly movePromotionDialog: (orig: Key, dest: Key) => boolean;
  readonly forceMovePromotion: (orig: Key, dest: Key) => boolean;
}

/**
 * Looks up destinations for an SFEN board field and a square name.
 * Returns the list of destination square names.
 */
export type DestinationQuery = (board: string, square: string) => Promise<readonly string[]>;

export function createBoardView(
  element: HTMLElement,
  sfen: string,
  orientation: BoardOrientation,
  queryDestinations: DestinationQuery,
  input?: BoardInputHandlers,
): BoardView {
  const parsed = parseDisplaySfen(sfen);
  let renderedBoard = parsed.board;
  let destinationRequest: { key: Key } | undefined;
  const onSelect = input?.onSelect;
  const config: Config = {
    sfen: { board: parsed.board },
    orientation: toShogigroundColor(orientation),
    turnColor: parsed.turnColor,
    coordinates: { enabled: true, files: "numeric", ranks: "engine" },
    animation: { enabled: true },
    viewOnly: false,
    activeColor: undefined,
    selectable: { enabled: input !== undefined },
    draggable: { enabled: input !== undefined },
    disableContextMenu: input !== undefined,
    events: {
      select(key) {
        void selectDestinations(key);
        onSelect?.(key);
      },
      unselect: input?.onUnselect,
    },
    drawable: { enabled: false, visible: false },
    forsyth: { fromForsyth: chuRoleFromForsyth },
    ...(input === undefined ? {} : {
      movable: {
        free: false,
        showDests: true,
        dests: new Map(),
        events: {
          after(orig, dest, promote) {
            clearDestinations();
            input.onMove(orig, dest, promote);
          },
        },
      },
      premovable: { enabled: false },
      predroppable: { enabled: false },
      promotion: {
        promotesTo: promotedRole,
        movePromotionDialog: input.movePromotionDialog,
        forceMovePromotion: input.forceMovePromotion,
      },
    }),
  };
  const api = Shogiground(config, { board: element });
  let pending: {
    sfen: string;
    lastMove: string | undefined;
    timer: ReturnType<typeof setTimeout>;
    deferredInput: Parameters<BoardView["setInput"]>[0];
  } | undefined;

  function clearDestinations(): void {
    if (destinationRequest === undefined) return;
    destinationRequest = undefined;
    api.setSquareHighlights([]);
  }

  function matchesRenderedBoard(): boolean {
    return samePieces(api.state.pieces, boardToPieces(renderedBoard));
  }

  async function selectDestinations(key: Key): Promise<void> {
    if (api.state.dom.destroyed) return;
    if (destinationRequest !== undefined) {
      const previousKey = destinationRequest.key;
      clearDestinations();
      if (previousKey === key) return;
    }
    // Shogiground defers select callbacks, so a move may already have changed the pieces.
    if (!matchesRenderedBoard()) return;
    const piece = api.state.pieces.get(key);
    if (piece === undefined) return;
    if (api.state.activeColor === piece.color && api.state.turnColor === piece.color) {
      clearDestinations();
      return;
    }

    const request = { key };
    const destinationClass = `destination-${piece.color}`;
    destinationRequest = request;
    let squares: readonly string[];
    try {
      squares = await queryDestinations(renderedBoard, key);
    } catch (error) {
      console.error(tr({ ja: "移動先の取得に失敗しました。", en: "Could not load destination squares." }), error);
      if (destinationRequest === request) clearDestinations();
      return;
    }
    if (destinationRequest !== request || !matchesRenderedBoard()) return;
    api.setSquareHighlights([
      { key, className: "destination-origin" },
      ...squares.map((square) => ({ key: square as Key, className: destinationClass })),
    ]);
  }

  function cancelPending(): void {
    if (pending !== undefined) {
      clearTimeout(pending.timer);
      pending = undefined;
    }
  }

  function applyPosition(nextSfen: string, lastMove?: string): void {
    const next = parseDisplaySfen(nextSfen);
    const config: Config = {
      sfen: { board: next.board },
      lastDests: lastMove === undefined ? [] : usiMoveToKeys(lastMove),
    };
    if (next.turnColor !== undefined) {
      config.turnColor = next.turnColor;
    }
    if (next.board !== renderedBoard) clearDestinations();
    api.set(config);
    renderedBoard = next.board;
  }

  function applyInput(nextInput: Parameters<BoardView["setInput"]>[0]): void {
    if (nextInput === undefined) {
      api.set({
        activeColor: undefined,
        selected: undefined,
        movable: { dests: new Map() },
      });
      return;
    }

    const color = toShogigroundColor(nextInput.color);
    api.set({
      activeColor: color,
      turnColor: color,
      movable: { dests: mutableDests(nextInput.dests) },
      selected: nextInput.selected,
    });
  }

  return {
    setPosition(nextSfen: string, lastMove?: string): void {
      if (pending?.sfen === nextSfen && pending.lastMove === lastMove) {
        return;
      }
      cancelPending();

      const squares = lastMove === undefined ? [] : usiMoveToSquares(lastMove);
      if (shouldAnimateTwoStep(api.state.pieces, squares, nextSfen)) {
        clearDestinations();
        applyInput(undefined);
        api.move(squares[0]!, squares[1]!);
        pending = {
          sfen: nextSfen,
          lastMove,
          timer: setTimeout(() => {
            const deferredInput = pending?.deferredInput;
            pending = undefined;
            applyPosition(nextSfen, lastMove);
            if (deferredInput !== undefined) {
              applyInput(deferredInput);
            }
          }, api.state.animation.duration),
          deferredInput: undefined,
        };
      } else {
        applyPosition(nextSfen, lastMove);
      }
    },
    setInput(nextInput): void {
      if (pending !== undefined) {
        pending.deferredInput = nextInput;
        if (nextInput !== undefined) {
          return;
        }
      }
      applyInput(nextInput);
    },
    toggleOrientation(): void {
      api.toggleOrientation();
    },
    destroy(): void {
      cancelPending();
      clearDestinations();
      api.destroy();
    },
  };
}

export function chuRoleFromForsyth(value: string): string | undefined {
  return CHU_ROLES[value.toLowerCase()];
}

export function chuRoleToForsyth(role: string): string | undefined {
  return CHU_FORSYTH.get(role);
}

export function promotedRole(role: string): string | undefined {
  for (const [forsyth, candidate] of Object.entries(CHU_ROLES)) {
    if (!forsyth.startsWith("+") && candidate === role) {
      return CHU_ROLES[`+${forsyth}`];
    }
  }
  return undefined;
}

export function usiMoveToKeys(move: string): Key[] {
  return [...new Set(usiMoveToSquares(move))];
}

export function usiMoveToSquares(move: string): Key[] {
  const body = move.replace(/[+=?]$/, "");
  const squarePattern = /(1[0-2]|[1-9])[a-l]/gy;
  const keys: Key[] = [];
  let consumed = 0;
  let match: RegExpExecArray | null;
  while ((match = squarePattern.exec(body)) !== null) {
    keys.push(match[0] as Key);
    consumed = squarePattern.lastIndex;
  }

  if (consumed !== body.length || keys.length < 2 || keys.length > 3) {
    throw new Error(tr({ ja: `USI着手を解析できません: ${move}`, en: `Could not parse USI move: ${move}` }));
  }

  return keys;
}

export function shouldAnimateTwoStep(
  pieces: ReadonlyMap<Key, Piece>,
  squares: readonly Key[],
  targetSfen: string,
): boolean {
  const [orig, mid, dest] = squares;
  if (squares.length !== 3 || orig === undefined || mid === undefined || dest === undefined) {
    return false;
  }
  const piece = pieces.get(orig);
  if (piece === undefined) {
    return false;
  }

  const target = boardToPieces(targetSfen.trim().split(/\s+/)[0]!);
  if (samePieces(pieces, target)) {
    return false;
  }

  const result = new Map(pieces);
  result.delete(orig);
  result.set(mid, piece);
  result.delete(mid);
  result.set(dest, piece);
  return samePieces(result, target);
}

function boardToPieces(board: string): Map<Key, Piece> {
  return sfenToBoard(board, { files: 12, ranks: 12 }, chuRoleFromForsyth);
}

function samePieces(a: ReadonlyMap<Key, Piece>, b: ReadonlyMap<Key, Piece>): boolean {
  return a.size === b.size && [...a].every(([key, piece]) => {
    const other = b.get(key);
    return other?.role === piece.role && other.color === piece.color;
  });
}

function parseDisplaySfen(sfen: string): {
  board: string;
  turnColor: "sente" | "gote" | undefined;
} {
  const fields = sfen.trim().split(/\s+/);
  const board = fields[0];
  if (board === undefined || board.split("/").length !== 12) {
    throw new Error(tr({
      ja: "盤面表示には12段のSFEN盤面部が必要です。",
      en: "The SFEN board must have 12 ranks to display it.",
    }));
  }

  const sideToMove = fields[1];
  if (sideToMove !== undefined && sideToMove !== "b" && sideToMove !== "w") {
    throw new Error(tr({ ja: `SFENの手番が不正です: ${sideToMove}`, en: `Invalid side to move in SFEN: ${sideToMove}` }));
  }

  return {
    board,
    turnColor:
      sideToMove === undefined
        ? undefined
        : sideToMove === "b"
          ? "sente"
          : "gote",
  };
}

function toShogigroundColor(
  orientation: BoardOrientation,
): "sente" | "gote" {
  return orientation === "black" ? "sente" : "gote";
}

function mutableDests(
  dests: ReadonlyMap<Key, readonly Key[]>,
): Map<Key, Key[]> {
  return new Map(
    [...dests].map(([from, destinations]) => [from, [...destinations]]),
  );
}
