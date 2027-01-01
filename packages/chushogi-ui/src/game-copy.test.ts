import { describe, expect, it } from "vitest";
import { formatGameCopyText } from "./game-copy";
import { INITIAL_START_POSITION } from "./start-position";

const CUSTOM_SFEN = "11k/12/12/12/12/12/12/12/12/12/12/K10G w - 41 12l";

describe("copy text", () => {
  it("formats the documented game fields and the complete position command", () => {
    expect(
      formatGameCopyText({
        ruleSet: "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
        startPosition: INITIAL_START_POSITION,
        engineNames: { black: "Minase A", white: "Minase B" },
        summary: {
          heading: "対局終了",
          termination: { result: "先手勝ち", reason: "後手投了" },
        },
        moves: ["a1a2", "b1b2"],
      }),
    ).toBe(
      [
        "RuleSet: lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
        "先手: Minase A",
        "後手: Minase B",
        "結果: 先手勝ち",
        "終局理由: 後手投了",
        "position startpos moves a1a2 b1b2",
      ].join("\n"),
    );
  });

  it("copies the phase heading and an undecided reason during play", () => {
    expect(
      formatGameCopyText({
        ruleSet: "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
        startPosition: INITIAL_START_POSITION,
        engineNames: { black: "あなた", white: "Minase" },
        summary: { heading: "対局中" },
        moves: [],
      }),
    ).toBe(
      [
        "RuleSet: lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
        "先手: あなた",
        "後手: Minase",
        "結果: 対局中",
        "終局理由: 未確定",
        "position startpos",
      ].join("\n"),
    );
  });

  it("copies the custom SFEN with the prior moves before the game moves", () => {
    const startPosition = { baseSfen: CUSTOM_SFEN, moves: ["1a2a"] };
    expect(formatGameCopyText({
      ruleSet: "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
      startPosition,
      engineNames: { black: "あなた", white: "Minase" },
      summary: { heading: "対局中" },
      moves: ["12l11l"],
    }).split("\n").at(-1)).toBe(`position sfen ${CUSTOM_SFEN} moves 1a2a 12l11l`);
  });
});
