import { expect, it } from "vitest";
import {
  applyRulePreset, describeRuleDifferences, formatRulesExpression, matchingPreset, parseCanonicalRules,
  RULE_GROUP_OPTIONS, RULE_MODIFIERS, RULE_PRESETS,
} from "./rules";

// Competition rules, Article 33(5–7).
const canonical = {
  JCSA: "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
  lishogi: "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
  hachu: "lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only",
};

it.each(RULE_PRESETS)("formats and recognizes the %s preset", (preset) => {
  expect(formatRulesExpression(applyRulePreset(preset))).toBe(canonical[preset]);
  expect(matchingPreset(parseCanonicalRules(canonical[preset]))).toBe(preset);
});

it("recognizes a non-preset selection as custom", () => {
  expect(matchingPreset(parseCanonicalRules(`${canonical.JCSA}+royal-capture-only`))).toBe("custom");
});

it("round-trips all 10,368 selections without duplicate expressions", () => {
  const expressions = new Set<string>();
  const [lions, promotions, repetitions, exhaustions] = RULE_GROUP_OPTIONS;
  for (const lionCounter of lions) {
    for (const promotion of promotions) {
      for (const repetition of repetitions) {
        for (const exhaustion of exhaustions) {
          for (let mask = 0; mask < 2 ** RULE_MODIFIERS.length; mask++) {
            const modifiers = new Set(RULE_MODIFIERS.filter((_, bit) => mask & (1 << bit)));
            const selection = { lionCounter, promotion, repetition, exhaustion, modifiers };
            const expression = formatRulesExpression(selection);
            expressions.add(expression);
            expect(parseCanonicalRules(expression)).toEqual(selection);
          }
        }
      }
    }
  }
  expect(expressions.size).toBe(10_368);
});

it.each([
  ["empty", ""],
  ["preset name", "JCSA"],
  ["preset differences", "lishogi+exhaustion:none"],
  ["negation", `${canonical.JCSA}+no-royal-capture-only`],
  ["uppercase", canonical.JCSA.replace("protected", "Protected")],
  ["missing group", canonical.JCSA.replace("+promotion:standard", "")],
  ["conflicting group", `${canonical.JCSA}+exhaustion:none`],
  ["repeated group", `${canonical.JCSA}+exhaustion:standard`],
  ["unknown option", `${canonical.JCSA}+unknown`],
  ["out of order", canonical.JCSA.split("+").reverse().join("+")],
  ["duplicate modifier", `${canonical.lishogi}+royal-capture-only`],
])("rejects noncanonical input: %s", (_, input) => {
  expect(() => parseCanonicalRules(input)).toThrow();
});

const differences = {
  JCSA: [],
  lishogi: ["lion-counter:unconditional-non-lion", "kirin-promotion-recapture", "lance-last-rank-rescue", "exhaustion:immediate-bare-king", "royal-capture-only"],
  hachu: ["lion-counter:unconditional-non-lion", "per-step-protection", "deferred-pawn-last-rank-only", "forced-last-rank-promotion", "repetition:forbid-any", "exhaustion:none", "royal-capture-only"],
};

it.each(RULE_PRESETS)("describes the ordered differences for %s", (preset) => {
  const chips = describeRuleDifferences(applyRulePreset(preset));
  expect(chips.map((chip) => chip.id)).toEqual(differences[preset]);
  expect(chips.map(({ label, description }) => [label.trim(), description.trim()])).toEqual(
    differences[preset].map(() => [expect.stringMatching(/\S/), expect.stringMatching(/\S/)]),
  );
});
