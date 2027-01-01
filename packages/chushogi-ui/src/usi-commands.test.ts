import { describe, expect, it } from "vitest";
import { INITIAL_START_POSITION } from "./start-position";
import { formatGoCommand, formatPositionCommand } from "./usi-commands";

const CUSTOM_SFEN = "11k/12/12/12/12/12/12/12/12/12/12/K10G w - 41 12l";

describe("USI commands", () => {
  it("formats movetime and clock go commands", () => {
    expect(
      formatGoCommand(
        { kind: "movetime", movetimeMs: { black: 100, white: 200 } },
        "white",
        undefined,
      ),
    ).toBe("go movetime 200");
    expect(
      formatGoCommand(
        { kind: "clock", mainTimeMs: 60_000, byoyomiMs: 10_000 },
        "black",
        { black: 59_123, white: 58_456 },
      ),
    ).toBe("go btime 59123 wtime 58456 byoyomi 10000");
  });

  it("omits the moves clause when the kifu is empty", () => {
    expect(formatPositionCommand(INITIAL_START_POSITION, [])).toBe("position startpos");
  });

  it("retains the custom SFEN and puts the prior moves before the game moves", () => {
    const startPosition = { baseSfen: CUSTOM_SFEN, moves: ["1a2a"] };
    expect(formatPositionCommand({ ...startPosition, moves: [] }, [])).toBe(`position sfen ${CUSTOM_SFEN}`);
    expect(formatPositionCommand(startPosition, [])).toBe(`position sfen ${CUSTOM_SFEN} moves 1a2a`);
    expect(formatPositionCommand(startPosition, ["12l11l"])).toBe(`position sfen ${CUSTOM_SFEN} moves 1a2a 12l11l`);
  });
});
