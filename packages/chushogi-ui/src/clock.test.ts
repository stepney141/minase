import { describe, expect, it } from "vitest";
import { describeClock, formatClockTime } from "./clock";

describe("time control", () => {
  it("rounds displayed milliseconds up to whole seconds and clamps at zero", () => {
    expect(formatClockTime(0)).toBe("00:00");
    expect(formatClockTime(999)).toBe("00:01");
    expect(formatClockTime(60_001)).toBe("01:01");
    expect(formatClockTime(-1)).toBe("00:00");
  });

  it("describes idle seats without consuming time", () => {
    expect(
      describeClock(
        { byoyomiMs: 10_000, mainMs: { black: 299_001, white: 120_000 } },
        50_000,
      ),
    ).toEqual({
      black: { main: "05:00", byoyomi: "10" },
      white: { main: "02:00", byoyomi: "10" },
    });
  });

  it("consumes main time, then byoyomi, and clamps an expired clock", () => {
    const clock = {
      byoyomiMs: 10_000,
      mainMs: { black: 5_000, white: 120_000 },
      running: { seat: "black" as const, startedAt: 1_000 },
    };

    expect(describeClock(clock, 5_001)).toEqual({
      black: { main: "00:01", byoyomi: "10" },
      white: { main: "02:00", byoyomi: "10" },
    });
    expect(describeClock(clock, 8_001).black).toEqual({
      main: "00:00",
      byoyomi: "8",
    });
    expect(describeClock(clock, 20_000).black).toEqual({
      main: "00:00",
      byoyomi: "0",
    });
  });
});
