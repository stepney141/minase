import { describe, expect, it } from "vitest";
import {
  HACHU_RULE_SET,
  RULE_PRESETS,
  matchingRulePreset,
  parseRuleSet,
  serializeRuleSet,
  type RuleExtra,
  type RuleSelection,
} from "./rules";

// Oracle: Minase RULES.md edition 14, articles 29–33. Each group is mandatory
// and exclusive; L4 requires L0; the other seven modifiers are independent.
describe("rule selections", () => {
  it.each([
    ["lishogi", "L1,L2,P0,P3,R1,E1,E3"],
    ["federation", "L0,P0,R1,E0"],
    ["hachu", "L1,L3,P0,P5,P6,R2,E1,E2"],
  ])("provides the article 33 %s preset", (id, code) => {
    expect(RULE_PRESETS.find((preset) => preset.id === id)?.code).toBe(code);
    expect(matchingRulePreset(parseRuleSet(code))?.id).toBe(id);
    expect(serializeRuleSet(parseRuleSet(code))).toBe(code);
  });

  it("identifies the HaChu default configuration", () => {
    expect(HACHU_RULE_SET).toBe("L1,L3,P0,P5,P6,R2,E1,E2");
  });

  it.each([
    ["LiShOgI", "L1,L2,P0,P3,R1,E1,E3"],
    ["JCSA", "L0,P0,R1,E0"],
    ["e0,r1,p0,l0", "L0,P0,R1,E0"],
    ["P2,L4,E1,R3,L0,E2", "L0,L4,P2,R3,E1,E2"],
  ])("normalizes the rule set %s", (input, code) => {
    expect(serializeRuleSet(parseRuleSet(input))).toBe(code);
  });

  it.each([
    "",
    "L0,P0,R1",
    "L0,P0,E0",
    "L0,R1,E0",
    "P0,R1,E0",
    "L0,L1,P0,R1,E0",
    "L0,P0,P1,R1,E0",
    "L0,P1,P2,R1,E0",
    "L0,P0,R1,R2,E0",
    "L0,P0,R2,R3,E0",
    "L0,P0,R1,E0,E2",
    "L0,P0,R1,E2,E3",
    "L0,P0,R1,E0,E3",
    "L1,L4,P0,R1,E0",
    "L4,P0,R1,E0",
    "L0,P0,R0,E0",
    "L0,P0,R1,E0,L0",
    "L0,P0,R1,E0,l0",
    "L0,P0,R1,E0,P3,P3",
    "L0,P0,R1,E0,X1",
    "L0,P0,R1,E0,",
    "L0,,P0,R1,E0",
    " L0,P0,R1,E0",
    "L0, P0,R1,E0",
    "L0,P0,R1,E0\n",
    "lishogi,R1",
    "engine-default",
    "JCSA,lishogi",
    " JCSA",
    "hachu",
  ])("rejects invalid or incomplete declaration %j", (input) => {
    expect(() => parseRuleSet(input)).toThrow();
  });

  it("marks a valid non-preset combination as custom", () => {
    expect(
      matchingRulePreset(parseRuleSet("L0,L4,P2,P5,R3,E1,E0")),
    ).toBeUndefined();
  });

  it("round-trips every combination allowed by articles 29–32", () => {
    const extras: RuleExtra[] = ["L2", "L3", "P3", "P4", "P5", "P6", "E1"];
    for (const lion of ["L0", "L0+L4", "L1"] as const) {
      for (const promotion of ["P0", "P1", "P2"] as const) {
        for (const repetition of ["R1", "R2", "R3"] as const) {
          for (const exhaustion of ["E0", "E2", "E3"] as const) {
            for (let mask = 0; mask < 128; mask += 1) {
              const selection: RuleSelection = {
                lion,
                promotion,
                repetition,
                exhaustion,
                extras: extras.filter(
                  (_, index) => (mask & (1 << index)) !== 0,
                ),
              };
              const code = serializeRuleSet(selection);
              expect(parseRuleSet(code)).toEqual(selection);
              expect(serializeRuleSet(parseRuleSet(code))).toBe(code);
            }
          }
        }
      }
    }
  });

  it("rejects invalid runtime selections instead of dropping entries", () => {
    const selection = parseRuleSet("L0,P0,R1,E0");
    for (const key of [
      "lion",
      "promotion",
      "repetition",
      "exhaustion",
    ] as const) {
      expect(() =>
        serializeRuleSet({ ...selection, [key]: "unknown" }),
      ).toThrow();
    }
    expect(() =>
      serializeRuleSet({ ...selection, extras: ["L2", "L2"] }),
    ).toThrow();
    expect(() =>
      serializeRuleSet({ ...selection, extras: ["L4" as RuleExtra] }),
    ).toThrow();
  });
});
