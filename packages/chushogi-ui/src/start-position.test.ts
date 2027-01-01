import { describe, expect, it, vi } from "vitest";
import { boardToSfen, sfenToBoard } from "shogiground/sfen";

import { INITIAL_BOARD_SFEN, chuRoleFromForsyth, chuRoleToForsyth } from "./board";
import {
  INITIAL_START_POSITION,
  formatStartPosition,
  isInitialStartPosition,
  mateDefenderRoyalError,
  missingRoyalSeats,
  normalizeExtendedSfen,
  parseStartPosition,
  replaceSfenBoard,
  replaceSfenTurn,
  royalCounts,
} from "./start-position";

const BOARD = "11k/12/12/12/12/12/12/12/12/12/12/K10G";
const SFEN = `${BOARD} w - 41`;
const EMPTY = "12/12/12/12/12/12/12/12/12/12/12/12";

describe("reading a start position", () => {
  it.each([
    [`  ${BOARD}   w - 0041  `, SFEN],
    [`${SFEN} -`, SFEN],
    [`${SFEN} 1a,12l`, `${SFEN} 1a,12l`],
    [`${BOARD} w 12l 0000`, `${BOARD} w 12l 0`],
    [`${INITIAL_BOARD_SFEN} -`, INITIAL_BOARD_SFEN],
    [INITIAL_BOARD_SFEN.replace(/ 1$/, " 0001"), INITIAL_BOARD_SFEN],
  ])("normalizes %s", (input, baseSfen) => {
    expect(parseStartPosition(input)).toEqual({ baseSfen, moves: [] });
    expect(normalizeExtendedSfen(input)).toBe(baseSfen);
  });

  it.each([
    ["position startpos", INITIAL_BOARD_SFEN, []],
    ["startpos", INITIAL_BOARD_SFEN, []],
    ["position startpos moves 7i7h 6d6e", INITIAL_BOARD_SFEN, ["7i7h", "6d6e"]],
    ["startpos moves", INITIAL_BOARD_SFEN, []],
    [`position sfen ${SFEN}`, SFEN, []],
    [`sfen ${SFEN} moves`, SFEN, []],
    [`sfen ${SFEN} moves 1a2a`, SFEN, ["1a2a"]],
    [`position sfen ${SFEN} 12l moves 1a2a`, `${SFEN} 12l`, ["1a2a"]],
    ["startpos moves 6i6h+ 12a10b= 1l2l? 8h9h8i", INITIAL_BOARD_SFEN,
      ["6i6h+", "12a10b=", "1l2l?", "8h9h8i"]],
  ] as const)("reads %s", (input, baseSfen, moves) => {
    expect(parseStartPosition(input)).toEqual({ baseSfen, moves });
  });

  it.each([
    [`${BOARD} w`, /4欄/],
    [`${BOARD} w -`, /4欄/],
    [`${SFEN} - extra`, /4欄/],
    [`${SFEN}\t`, /ASCII/],
    [`${SFEN}\n`, /ASCII/],
    [`${SFEN}\u00a0`, /ASCII/],
    ["startpos foo", /moves/],
    ["position", /startpos.*sfen/],
    [`position ${SFEN}`, /startpos.*sfen/],
    [`${SFEN} moves 1a2a`, /4欄/],
    [`${BOARD} x - 41`, /第2欄/],
    [`${BOARD} w 13a 41`, /第3欄/],
    [`${BOARD} w - +41`, /第4欄/],
    [`${SFEN} 1a,`, /第5欄/],
    [`${SFEN} 1a,1m`, /第5欄/],
    ["startpos moves 1a", /1a/],
    ["startpos moves 13a1a", /13a1a/],
    ["startpos moves 1m1a", /1m1a/],
    ["startpos moves 1a2b+=", /1a2b\+=/],
  ] as const)("rejects %s with a reason", (input, reason) => {
    expect(() => parseStartPosition(input)).toThrow(reason);
  });

  it.each([
    BOARD.replace("11k", "11z"),
    BOARD.replace("11k", "11+K"),
    BOARD.replace("11k", "11+N"),
    BOARD.replace("11k", "11+Q"),
    BOARD.replace("/12/", "/"),
    BOARD.replace("/12/", "/12/12/"),
    BOARD.replace("11k", "10k"),
    BOARD.replace("11k", "12k"),
    BOARD.replace("K10G", "K010G"),
  ])("rejects a noncanonical 12 by 12 board: %s", (board) => {
    expect(() => parseStartPosition(`${board} w - 41`)).toThrow(/第1欄/);
  });

  it("round trips all 39 piece types in both colors, retaining distinct promotions", () => {
    const dimensions = { files: 12, ranks: 12 };
    const ranks = ["LFCSGKEABTOX", "MVRHDNQPI+L+F+C", "+S+G+E+A+B+T+O+X+M+V+R+H", "+D+P+I9"];
    const board = [...ranks, ...ranks.map((rank) => rank.toLowerCase()), "12", "12", "12", "12"].join("/");
    const pieces = sfenToBoard(board, dimensions, chuRoleFromForsyth);
    expect(pieces.size).toBe(78);
    expect(new Set([...pieces.values()].map(({ role }) => role)).size).toBe(39);
    expect(boardToSfen(pieces, dimensions, chuRoleToForsyth)).toBe(board);
    expect(parseStartPosition(`${board} w - 41`)).toEqual({ baseSfen: `${board} w - 41`, moves: [] });
  });
});

describe("royals in a mate diagram", () => {
  it("counts only kings and crown princes in the board field", () => {
    const board = "k+e+ee8/12/12/12/12/12/12/12/12/12/12/K+EE+I8";
    expect(royalCounts(`${board} w - 41 1k,2e`)).toEqual({ black: 2, white: 3 });
  });

  it("scans an isolated board field without treating promoted king tokens as kings", () => {
    const board = "11+k/12/12/12/12/12/12/12/12/12/12/9+K+EK";
    expect(royalCounts(board)).toEqual({ black: 2, white: 0 });
  });

  const ranks = [
    { rank: "e11", reason: /王駒がありません/ },
    { rank: "k11", reason: undefined },
    { rank: "k+e10", reason: undefined },
    { rank: "kk+e9", reason: /王駒を1枚または2枚.*3枚/ },
  ];
  it.each(ranks.flatMap((sente, black) => ranks.map((gote, white) => ({ sente, black, gote, white }))))(
    "checks the defender for both turns with $black Black and $white White royals",
    ({ sente, gote }) => {
      const board = `${gote.rank}/12/12/12/12/12/12/12/12/12/12/${sente.rank.toUpperCase()}`;
      for (const [turn, seat, reason] of [["b", "後手", gote.reason], ["w", "先手", sente.reason]] as const) {
        const error = mateDefenderRoyalError(`${board} ${turn}`);
        if (reason === undefined) {
          expect(error).toBeUndefined();
        } else {
          expect(error).toContain(seat);
          expect(error).toMatch(reason);
        }
      }
    },
  );

  it.each([BOARD, `${BOARD} x - 41`])("rejects a missing or invalid turn in %s", (sfen) => {
    expect(() => mateDefenderRoyalError(sfen)).toThrow(/第2欄.*b または w/);
  });

  it.each([
    ["ja", /後手.*王駒がありません/, /手番または盤面/, /攻め方の王駒は不要/, /後手.*1枚または2枚.*現在4枚/],
    ["en", /White.*no royal pieces/, /side to move or the board/, /attacking side does not need/, /White.*1 or 2.*currently 4/],
  ] as const)("localizes defender errors in %s", async (language, absent, guidance, attackerOptional, excess) => {
    // Static imports would reuse the language already set by the test setup.
    vi.resetModules();
    const { mateDefenderRoyalError } = await import("./start-position");
    const { setLanguage } = await import("./i18n");
    setLanguage(language);

    const missing = mateDefenderRoyalError(`${EMPTY} b`);
    expect(missing).toMatch(absent);
    expect(missing).toMatch(guidance);
    expect(missing).toMatch(attackerOptional);
    expect(mateDefenderRoyalError(`${EMPTY.replace("12", "kkkk8")} b`)).toMatch(excess);
  });
});

describe("working with a start position", () => {
  it.each([
    [EMPTY, ["black", "white"]],
    [BOARD.replace("K10G", "11G"), ["black"]],
    [BOARD.replace("11k", "12"), ["white"]],
    [BOARD.replace("11k", "11+e").replace("K10G", "+E10G"), []],
    [BOARD.replace("K10G", "KK9G"), []],
    [BOARD.replace("K10G", "11E"), ["black"]],
  ])("checks royal pieces on %s", (board, missing) => {
    expect(missingRoyalSeats(`${board} w - 41`)).toEqual(missing);
  });

  it.each([
    [INITIAL_START_POSITION, INITIAL_BOARD_SFEN],
    [{ baseSfen: SFEN, moves: [] }, SFEN],
    [{ baseSfen: INITIAL_BOARD_SFEN, moves: ["7i7h"] }, "position startpos moves 7i7h"],
    [{ baseSfen: SFEN, moves: ["1a2a"] }, `position sfen ${SFEN} moves 1a2a`],
  ] as const)("writes %j as %s and reads it back", (startPosition, text) => {
    expect(formatStartPosition(startPosition)).toBe(text);
    expect(parseStartPosition(text)).toEqual(startPosition);
  });

  it("recognizes the standard position only without prior moves", () => {
    expect(isInitialStartPosition(INITIAL_START_POSITION)).toBe(true);
    expect(isInitialStartPosition({ baseSfen: INITIAL_BOARD_SFEN, moves: ["7i7h"] })).toBe(false);
    expect(isInitialStartPosition({ baseSfen: SFEN, moves: [] })).toBe(false);
  });

  it("replaces only the given board or turn field", () => {
    const sfen = `${BOARD} w 1a 41 12l,1a`;
    expect(replaceSfenBoard(sfen, EMPTY)).toBe(`${EMPTY} w 1a 41 12l,1a`);
    expect(replaceSfenTurn(sfen, "b")).toBe(`${BOARD} b 1a 41 12l,1a`);
  });
});
