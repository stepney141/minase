import { readFileSync } from "node:fs";
import { beforeAll, describe, expect, it } from "vitest";
import { destination_squares, initSync, position_preview } from "../wasm/rules.js";

const INITIAL_BOARD =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/" +
  "12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL";
const INITIAL_BASE = `${INITIAL_BOARD} b - 1`;
const FEDERATION_RULES = "L0,P0,R1,E0";
const LISHOGI_RULES = "L1,L2,P0,P3,R1,E1,E3";
const HACHU_RULES = "L1,L3,P0,P5,P6,R2,E1,E2";
const NO_EXHAUSTION_RULES = "L1,L2,P0,P3,R1,E1,E2";
const WHITE_KING_BASE = "11k/12/12/12/12/12/12/12/12/12/12/K10G w - 41";
const AFTER_FIRST_PAWN =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/" +
  "12/3I1P2I3/PPPPP1PPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w";

beforeAll(() => {
  const module = readFileSync(new URL("../wasm/rules_bg.wasm", import.meta.url));
  initSync({ module });
});

// The positions and expected replies match crates/rules/src/queries/tests.rs.
describe("destination_squares through wasm-bindgen", () => {
  it.each([
    ["7j", ["9k", "8h", "7h", "6h", "5h"]],
    ["6c", ["4b", "8e", "7e", "6e", "5e"]],
  ] as const)("finds the lion's destinations at %s", (origin, expected) => {
    expect(new Set(destination_squares(INITIAL_BOARD, origin))).toEqual(new Set(expected));
  });

  it("finds the rook's destinations with blockers and no kings", () => {
    const board = "12/12/12/6p5/12/3P2R1p3/12/6P5/12/12/12/12";
    expect(new Set(destination_squares(board, "6f"))).toEqual(new Set(["6e", "6d", "6g", "5f", "4f", "7f", "8f"]));
  });

  it("lets the horned falcon jump over an ally but not the dragon horse", () => {
    const promoted = destination_squares("12/12/12/12/6P5/6+H5/12/12/12/12/12/12", "6f");
    expect(promoted).toContain("6d");
    expect(promoted).not.toContain("6e");
    expect(destination_squares("12/12/12/12/6P5/6H5/12/12/12/12/12/12", "6f")).not.toContain("6d");
  });

  it("returns no destinations for an empty square", () => {
    expect(destination_squares(INITIAL_BOARD, "7h")).toEqual([]);
  });

  it.each(["", "12/12", "12/12 12", `${INITIAL_BOARD} w`])("rejects an invalid board %j", (board) => {
    expect(() => destination_squares(board, "7j")).toThrow(/invalid board field/);
  });

  it.each(["13a", "0a", "7m", ""])("rejects an invalid square %j", (square) => {
    expect(() => destination_squares(INITIAL_BOARD, square)).toThrow(/does not name a square/);
  });
});

describe("position_preview through wasm-bindgen", () => {
  it("replays two pawn moves from the initial position", () => {
    const afterSecondPawn =
      "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppp1ppppp/3i2p1i3/12/" +
      "12/3I1P2I3/PPPPP1PPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b";
    expect(position_preview(INITIAL_BASE, ["7i7h 6d6e"], FEDERATION_RULES)).toEqual({
      sfen: `${afterSecondPawn} - 3 -`, boards: [AFTER_FIRST_PAWN, afterSecondPawn],
      canonicalMoves: ["7i7h", "6d6e"],
    });
  });

  it("replays White's first move and increments the move number", () => {
    const board = "10k1/12/12/12/12/12/12/12/12/12/12/K10G b";
    expect(position_preview(WHITE_KING_BASE, ["1a2a"], NO_EXHAUSTION_RULES)).toEqual({
      sfen: `${board} - 42 -`, boards: [board],
      canonicalMoves: ["1a2a"],
    });
  });

  it.each([
    ["11k/12/12/12/6P5/12/12/4+H7/12/12/12/K11 b - 1", "6e6d=", "6e6d"],
    ["11k/12/12/12/12/6+H5/12/12/12/12/12/K11 b - 1", "6f6e6d", "6f6d"],
    ["11k/12/12/12/12/6+H5/12/12/12/12/12/K11 b - 1", "6f6g6f", "6f6e6f"],
  ])("normalizes %s / %s", (base, move, expected) => {
    expect(position_preview(base, [move], NO_EXHAUSTION_RULES).canonicalMoves).toEqual([expected]);
  });

  it("writes a promoted piece to the replayed board", () => {
    const base = "11k/12/12/12/6P5/12/12/4+H7/12/12/12/K11 b - 1";
    expect(position_preview(base, ["6e6d+"], "L0,P0,R1,E2").boards)
      .toEqual(["11k/12/12/6+P5/12/12/12/4+H7/12/12/12/K11 w"]);
  });

  it("records a non-lion's capture of a lion in the third SFEN field", () => {
    const base = "11k/12/12/12/6N5/6r5/5n6/5R6/12/12/12/K11 b - 1";
    expect(position_preview(base, ["7h7g"], NO_EXHAUSTION_RULES).sfen)
      .toBe("11k/12/12/12/6N5/6r5/5R6/12/12/12/12/K11 w 7g 2 -");
  });

  it("restores the lion capture field before checking a recapture", () => {
    const board = "11k/12/12/12/6N5/6r5/5R6/12/12/12/12/K11";
    expect(() => position_preview(`${board} w 7g 2`, ["6f6e"], NO_EXHAUSTION_RULES))
      .toThrow(/illegal move '6f6e'/);
    expect(position_preview(`${board} w - 2`, ["6f6e"], NO_EXHAUSTION_RULES).sfen)
      .toBe("11k/12/12/12/6r5/12/5R6/12/12/12/12/K11 b 6e 3 -");
  });

  it("records deferred promotion under P1", () => {
    const base = "11k/12/12/6P5/12/12/12/12/12/12/12/K11 b - 1";
    expect(position_preview(base, ["6d6c"], "L0,P1,R1,E2").sfen)
      .toBe("11k/12/6P5/12/12/12/12/12/12/12/12/K11 w - 2 6c");
  });

  it.each([LISHOGI_RULES, FEDERATION_RULES, HACHU_RULES])("accepts preset rules %s", (rules) => {
    expect(position_preview(INITIAL_BASE, ["7i7h"], rules).sfen).toBe(`${AFTER_FIRST_PAWN} - 2 -`);
  });

  it("adjudicates a bare king only under the selected exhaustion rule", () => {
    expect(() => position_preview(WHITE_KING_BASE, ["1a2a"], LISHOGI_RULES))
      .toThrow(/game ended after move '1a2a'.*BareKing/);
    expect(() => position_preview(WHITE_KING_BASE, ["1a2a"], NO_EXHAUSTION_RULES)).not.toThrow();
  });

  it.each(["not-a-rule", "L0,P0,R1"])("rejects invalid rules %s", (rules) => {
    expect(() => position_preview(WHITE_KING_BASE, [], rules)).toThrow(/invalid rule set/);
  });

  it("rejects an invalid preview base", () => {
    expect(() => position_preview("11k/12 b - 1", [], FEDERATION_RULES)).toThrow(/invalid base SFEN/);
  });

  it("identifies unreadable and illegal moves", () => {
    expect(() => position_preview(INITIAL_BASE, ["not-a-move"], LISHOGI_RULES)).toThrow(/invalid USI move 'not-a-move'/);
    expect(() => position_preview(INITIAL_BASE, ["7i7h", "7c7d"], LISHOGI_RULES)).toThrow(/illegal move '7c7d'/);
  });

  it.each(["12a1a", "12a1a not-a-move"])("rejects a terminal move, even at the end: %s", (moves) => {
    const base = "R10k/12/12/12/12/12/12/12/12/12/12/K11 b - 1";
    expect(() => position_preview(base, [moves], NO_EXHAUSTION_RULES)).toThrow(/game ended after move '12a1a'.*RoyalCapture/);
  });

  it("permits next move number 9,999 but rejects overflow before replay", () => {
    const base = "11k/12/12/12/12/12/12/12/12/12/12/K10G w -";
    expect(position_preview(`${base} 9998`, ["1a2a"], NO_EXHAUSTION_RULES).sfen)
      .toBe("10k1/12/12/12/12/12/12/12/12/12/12/K10G b - 9999 -");
    for (const move of ["1a2a", "not-a-move"]) {
      expect(() => position_preview(`${base} 9999`, [move], NO_EXHAUSTION_RULES)).toThrow(/next move number exceeds 9999/);
    }
  });

  it("writes the full five-field SFEN without replaying any moves", () => {
    expect(position_preview(WHITE_KING_BASE, [], LISHOGI_RULES)).toEqual({
      sfen: `${WHITE_KING_BASE} -`, boards: [], canonicalMoves: [],
    });
    const withMetadata = "11k/12/6P5/12/12/12/5R6/12/12/12/12/K11 w 7g 9999 6c";
    expect(position_preview(withMetadata, [], "L0,P1,R1,E2").sfen).toBe(withMetadata);
  });

  it("previews all 9,998 legal moves and rejects a 9,999th move", () => {
    const kifu = readFileSync(new URL("../preview/long-game-9998.txt", import.meta.url), "utf8").trim();
    const preview = position_preview(INITIAL_BASE, [kifu], FEDERATION_RULES);
    expect(preview.boards).toHaveLength(9_998);
    expect(preview.sfen.split(" ")[3]).toBe("9999");
    expect(() => position_preview(INITIAL_BASE, [kifu, "7i7h"], FEDERATION_RULES)).toThrow(/next move number exceeds 9999/);
  });
});
