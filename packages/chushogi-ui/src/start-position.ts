import { boardToSfen, sfenToBoard } from "shogiground/sfen";

import { INITIAL_BOARD_SFEN, chuRoleFromForsyth, chuRoleToForsyth, usiMoveToSquares } from "./board";
import { seatName, tr } from "./i18n";
import type { Seat } from "./seat";

export interface StartPosition {
  readonly baseSfen: string;
  readonly moves: readonly string[];
}

export const INITIAL_START_POSITION: StartPosition = { baseSfen: INITIAL_BOARD_SFEN, moves: [] };

const BOARD_DIMENSIONS = { files: 12, ranks: 12 };
const SQUARE = "(?:1[0-2]|[1-9])[a-l]";
const LION_CAPTURE_FIELD = new RegExp(`^(?:-|${SQUARE})$`);
const DEFERRED_PROMOTION_FIELD = new RegExp(`^(?:-|${SQUARE}(?:,${SQUARE})*)$`);

function checkAscii(value: string): void {
  if (/[^\x20-\x7e]/.test(value)) {
    throw new Error(tr({
      ja: "開始指定には印字可能なASCII文字と半角空白だけを使ってください。",
      en: "Use only printable ASCII characters and spaces for the start position.",
    }));
  }
}

function words(value: string): string[] {
  return value.trim().split(/ +/);
}

function checkSfenFields(fields: readonly string[]): string {
  const [board, turn, lionCapture, moveNumber, deferredPromotion] = fields;
  if ((fields.length !== 4 && fields.length !== 5) || board === undefined) {
    throw new Error(tr({
      ja: "拡張SFENは4欄または5欄で指定してください。",
      en: "Extended SFEN must have four or five fields.",
    }));
  }
  const pieces = sfenToBoard(board, BOARD_DIMENSIONS, chuRoleFromForsyth);
  if (boardToSfen(pieces, BOARD_DIMENSIONS, chuRoleToForsyth) !== board) {
    throw new Error(tr({
      ja: "拡張SFENの第1欄は中将棋の12×12の盤面を指定してください。",
      en: "Field 1 of extended SFEN must specify a 12×12 Chu shogi board.",
    }));
  }
  if (turn !== "b" && turn !== "w") {
    throw new Error(tr({
      ja: "拡張SFENの第2欄は b または w を指定してください。",
      en: "Field 2 of extended SFEN must be b or w.",
    }));
  }
  if (lionCapture === undefined || !LION_CAPTURE_FIELD.test(lionCapture)) {
    throw new Error(tr({
      ja: "拡張SFENの第3欄は升名または - を指定してください。",
      en: "Field 3 of extended SFEN must be a square name or -.",
    }));
  }
  if (moveNumber === undefined || !/^\d+$/.test(moveNumber)) {
    throw new Error(tr({
      ja: "拡張SFENの第4欄は数字だけで指定してください。",
      en: "Field 4 of extended SFEN must contain only digits.",
    }));
  }
  if (deferredPromotion !== undefined && !DEFERRED_PROMOTION_FIELD.test(deferredPromotion)) {
    throw new Error(tr({
      ja: "拡張SFENの第5欄はコンマで区切った升名または - を指定してください。",
      en: "Field 5 of extended SFEN must be a comma-separated list of square names or -.",
    }));
  }
  return moveNumber;
}

function normalizeFields(fields: string[]): string {
  const moveNumber = checkSfenFields(fields);
  fields[3] = moveNumber.replace(/^0+(?=\d)/, "");
  if (fields[4] === "-") fields.pop();
  return fields.join(" ");
}

export function normalizeExtendedSfen(sfen: string): string {
  checkAscii(sfen);
  return normalizeFields(words(sfen));
}

export function parseStartPosition(input: string): StartPosition {
  checkAscii(input);
  const fields = words(input);
  let head = fields[0];
  if (head === "position") {
    fields.shift();
    head = fields[0];
    if (head !== "startpos" && head !== "sfen") {
      throw new Error(tr({
        ja: "position の後には startpos または sfen を指定してください。",
        en: "Use startpos or sfen after position.",
      }));
    }
  }
  if (head === "startpos") {
    if (fields.length > 1 && fields[1] !== "moves") {
      throw new Error(tr({ ja: "startpos の後には moves を指定してください。", en: "Use moves after startpos." }));
    }
    const moves = fields.slice(2);
    for (const move of moves) usiMoveToSquares(move);
    return { baseSfen: INITIAL_BOARD_SFEN, moves };
  }
  if (head === "sfen") {
    fields.shift();
    const separator = fields.indexOf("moves");
    if (separator !== -1) {
      const baseSfen = normalizeFields(fields.slice(0, separator));
      const moves = fields.slice(separator + 1);
      for (const move of moves) usiMoveToSquares(move);
      return { baseSfen, moves };
    }
  }
  return { baseSfen: normalizeFields(fields), moves: [] };
}

export function validateStartPosition({ baseSfen, moves }: StartPosition): void {
  checkAscii(baseSfen);
  for (const move of moves) checkAscii(move);
  checkSfenFields(words(baseSfen));
  for (const move of moves) usiMoveToSquares(move);
}

export function isInitialStartPosition({ baseSfen, moves }: StartPosition): boolean {
  return baseSfen === INITIAL_BOARD_SFEN && moves.length === 0;
}

export function formatPositionBase(baseSfen: string): string {
  return baseSfen === INITIAL_BOARD_SFEN ? "position startpos" : `position sfen ${baseSfen}`;
}

export function formatStartPosition({ baseSfen, moves }: StartPosition): string {
  return moves.length === 0 ? baseSfen : `${formatPositionBase(baseSfen)} moves ${moves.join(" ")}`;
}

/** Counts kings and crown princes in the SFEN board field. */
export function royalCounts(sfen: string): Readonly<Record<Seat, number>> {
  const separator = sfen.indexOf(" ");
  const end = separator === -1 ? sfen.length : separator;
  const counts = { black: 0, white: 0 };
  for (let i = 0; i < end; i++) {
    const piece = sfen[i];
    if (piece === "+") {
      const promoted = sfen[++i];
      if (promoted === "E") counts.black++;
      if (promoted === "e") counts.white++;
    } else if (piece === "K") {
      counts.black++;
    } else if (piece === "k") {
      counts.white++;
    }
  }
  return counts;
}

export function missingRoyalSeats(sfen: string): readonly Seat[] {
  const { black, white } = royalCounts(sfen);
  const missing: Seat[] = [];
  if (black === 0) missing.push("black");
  if (white === 0) missing.push("white");
  return missing;
}

/**
 * Requires one or two royals on the side opposite the SFEN side to move.
 * @throws {Error} If the second SFEN field is not "b" or "w".
 */
export function mateDefenderRoyalError(sfen: string): string | undefined {
  const turn = sfen.split(/ +/, 2)[1];
  if (turn !== "b" && turn !== "w") {
    throw new Error(tr({
      ja: "SFENの第2欄は b または w を指定してください。",
      en: "Field 2 of SFEN must be b or w.",
    }));
  }
  const defender: Seat = turn === "b" ? "white" : "black";
  const count = royalCounts(sfen)[defender];
  if (count === 1 || count === 2) return undefined;

  const seat = seatName(defender);
  if (count === 0) {
    return tr({
      ja: `受け方（${seat}）の王駒がありません。手番または盤面を確認してください。攻め方の王駒は不要です。`,
      en: `${seat} (the defending side) has no royal pieces. Check the side to move or the board. The attacking side does not need a royal piece.`,
    });
  }
  return tr({
    ja: `受け方（${seat}）の王駒を1枚または2枚にしてください（現在${count}枚）。`,
    en: `${seat} (the defending side) must have 1 or 2 royal pieces (currently ${count}).`,
  });
}

export function replaceSfenBoard(sfen: string, board: string): string {
  const fields = sfen.split(" ");
  fields[0] = board;
  return fields.join(" ");
}

export function replaceSfenTurn(sfen: string, turn: "b" | "w"): string {
  const fields = sfen.split(" ");
  fields[1] = turn;
  return fields.join(" ");
}
