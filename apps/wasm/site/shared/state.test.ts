import { describe, expect, it } from "vitest";

import { INITIAL_START_POSITION } from "@stepney141/minase-chushogi-ui/start-position";

import {
  applyEngineInputs,
  rememberEngineInputs,
  DEFAULT_MOVETIME_MS,
  createDefaultGameSettings,
  declaredSettingsDefaults,
  effectiveOptionLimit,
  effectiveSeatLimits,
  USI_HASH,
  validateGameSettings,
} from "./state";
import type { GameSettings } from "./types";

const RULES = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const LISHOGI = "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only";
const HASH_LIMITS = { white: { usiHash: 32 } };

describe("single-engine game settings", () => {
  it("creates engine defaults for one engine and marks the other seat human", () => {
    expect(createDefaultGameSettings(RULES, "black", { usiHash: 16 })).toEqual({
      ruleSet: RULES,
      startPosition: INITIAL_START_POSITION,
      seats: { black: { kind: "engine", usiHash: 16 }, white: { kind: "human" } },
      timeControl: {
        kind: "movetime",
        movetimeMs: { black: DEFAULT_MOVETIME_MS, white: DEFAULT_MOVETIME_MS },
      },
    });
  });

  it("takes the app's rules and the engine's declared hash default and initially disables ponder", () => {
    const settings = declaredSettingsDefaults({
      initialRules: RULES, maxHashMiB: 32, maxThreads: 1, handshakeComplete: true,
      options: [{ name: "USI_Hash", type: "spin", defaultValue: "16",
        declaration: "option name USI_Hash type spin default 16 min 1 max 32" }],
    }, "white");
    expect(settings.ruleSet).toBe(RULES);
    expect(settings.seats).toEqual({
      black: { kind: "human" }, white: { kind: "engine", usiHash: 16, ponder: false },
    });
  });

  it.each([
    "",
    "lion-counter:protected+promotion:standard+repetition:fourfold-draw",
    `lion-counter:unconditional-non-lion+${RULES}`,
    RULES.replace("fourfold-draw", "initiator-obligation"),
  ])("rejects invalid rules %j", (ruleSet) => {
    const settings = createDefaultGameSettings(ruleSet, "white");
    expect(validateGameSettings(settings, HASH_LIMITS).map(({ field }) => field)).toEqual(["ruleSet"]);
  });

  it("rejects a RuleSet containing whitespace", () => {
    const settings = createDefaultGameSettings(
      "lion-counter:protected+ promotion:standard+repetition:fourfold-draw+exhaustion:standard",
      "white",
    );

    expect(validateGameSettings(settings, HASH_LIMITS).map(({ field }) => field)).toEqual([
      "ruleSet",
    ]);
  });

  it("validates engine seats and skips human seats", () => {
    const settings: GameSettings = {
      ruleSet: "  ",
      startPosition: INITIAL_START_POSITION,
      seats: {
        black: { kind: "human" },
        white: { kind: "engine", usiHash: -1 },
      },
      timeControl: {
        kind: "movetime",
        movetimeMs: { black: Number.NaN, white: Number.NaN },
      },
    };

    expect(
      validateGameSettings(settings, HASH_LIMITS).map(({ field }) => field),
    ).toEqual(["ruleSet", "white.movetimeMs", "white.usiHash"]);
  });

  it("validates clock values as non-negative integers", () => {
    const settings: GameSettings = {
      ruleSet: LISHOGI,
      startPosition: INITIAL_START_POSITION,
      seats: { black: { kind: "human" }, white: { kind: "engine" } },
      timeControl: { kind: "clock", mainTimeMs: -1, byoyomiMs: 1.5 },
    };

    expect(validateGameSettings(settings, HASH_LIMITS)).toEqual([
      {
        field: "mainTimeMs",
        message: "持ち時間は0以上の整数で入力してください。",
      },
      {
        field: "byoyomiMs",
        message: "秒読みは0以上の整数で入力してください。",
      },
    ]);
  });

  it("rejects only the byoyomi field when both clock values are zero", () => {
    const settings: GameSettings = {
      ruleSet: LISHOGI,
      startPosition: INITIAL_START_POSITION,
      seats: { black: { kind: "human" }, white: { kind: "engine" } },
      timeControl: { kind: "clock", mainTimeMs: 0, byoyomiMs: 0 },
    };

    expect(validateGameSettings(settings, HASH_LIMITS)).toEqual([
      {
        field: "byoyomiMs",
        message: "持ち時間と秒読みの両方を0にすることはできません。",
      },
    ]);
  });

  it("accepts byoyomi-only and sudden-death clock settings", () => {
    const settings = createDefaultGameSettings(LISHOGI, "white");

    expect(
      validateGameSettings(
        {
          ...settings,
          timeControl: { kind: "clock", mainTimeMs: 0, byoyomiMs: 1_000 },
        },
        HASH_LIMITS,
      ),
    ).toEqual([]);
    expect(
      validateGameSettings(
        {
          ...settings,
          timeControl: { kind: "clock", mainTimeMs: 60_000, byoyomiMs: 0 },
        },
        HASH_LIMITS,
      ),
    ).toEqual([]);
  });
});

describe("declared spin options", () => {
  it.each([[32, 64, 32], [32, 24, 24]])("caps a hash default by the app (%d) and engine (%d)", (maxHashMiB, declaredMax, expected) => {
    const engine = {
      initialRules: RULES, maxHashMiB, handshakeComplete: true,
      options: [{ name: "USI_Hash", type: "spin", defaultValue: "64",
        declaration: `option name USI_Hash type spin default 64 min 1 max ${declaredMax}` }],
    };
    expect(declaredSettingsDefaults(engine, "white").seats.white).toMatchObject({ usiHash: expected });
    expect(effectiveSeatLimits(engine)).toEqual({ usiHash: expected });
  });

  it.each(["0", "-1", "1.5", "9007199254740992", "invalid"])("rejects invalid declared maxima %s", (maximum) => {
    const engine = {
      maxHashMiB: 32, handshakeComplete: true,
      options: [{ name: "usi_hash", type: "spin",
        declaration: `option name usi_hash type spin default 1 min 1 max ${maximum}` }],
    };
    expect(() => effectiveOptionLimit(engine, USI_HASH)).toThrow(/宣言上限が不正/);
  });

  it.each([0, -1, 1.5, Number.NaN, 9_007_199_254_740_992])("rejects invalid explicit hashes %s", (usiHash) => {
    const settings = createDefaultGameSettings(RULES, "white", { usiHash });
    expect(validateGameSettings(settings, HASH_LIMITS)).toEqual([
      { field: "white.usiHash", message: "後手のUSI_Hashは1以上の安全な整数で入力してください。" },
    ]);
  });

  it("requires an advertised cap to validate a hash", () => {
    const settings = createDefaultGameSettings(RULES, "white", { usiHash: 1 });
    expect(validateGameSettings(settings, {})).toEqual([
      { field: "white.usiHash", message: "後手のメモリ上限が未取得です。" },
    ]);
  });

  it("takes the MultiPV default and limit from its declaration, omitting it without a max", () => {
    const option = { name: "MultiPV", type: "spin", defaultValue: "3" };
    const declaration = "option name MultiPV type spin default 3 min 1";
    const engine = { initialRules: RULES, handshakeComplete: true, options: [{ ...option, declaration }] };
    const withMax = { ...engine, options: [{ ...option, declaration: `${declaration} max 35856` }] };
    expect(effectiveSeatLimits(withMax)).toEqual({ multiPv: 35856 });
    expect(effectiveSeatLimits(engine)).toEqual({});
    expect(declaredSettingsDefaults(withMax, "white").seats.white).toMatchObject({ multiPv: 3 });
    expect(declaredSettingsDefaults(engine, "white").seats.white).not.toHaveProperty("multiPv");
  });
});

describe("evaluation input drafts", () => {
  it("remembers the engine's inputs by name without modifying the previous drafts", () => {
    const stored = { "A型NNUE": { movetimeMs: 2400, usiHash: 16 }, "PST＋FM": { movetimeMs: 3200 } };
    const drafted = { movetimeMs: 4200, usiHash: 24, multiPv: 3, ponder: true };
    const result = rememberEngineInputs(stored, { white: "A型NNUE" }, { white: drafted }, ["white"]);
    expect(result).toEqual({ "A型NNUE": drafted, "PST＋FM": { movetimeMs: 3200 } });
    expect(stored["A型NNUE"]).toEqual({ movetimeMs: 2400, usiHash: 16 });
    expect(rememberEngineInputs(stored, { white: "A型NNUE" }, { white: drafted }, [])).toEqual(stored);
  });

  it.each([false, true])("restores the engine inputs and ponder=%s after moving the AI to the other seat", (ponder) => {
    const engine = {
      initialRules: RULES, maxHashMiB: 32, handshakeComplete: true,
      options: [{ name: "USI_Hash", type: "spin", defaultValue: "16",
        declaration: "option name USI_Hash type spin default 16 min 1 max 32" }],
    };
    const declared = declaredSettingsDefaults(engine, "black");
    const next = applyEngineInputs(declared, { black: "A型NNUE" }, {
      "A型NNUE": { movetimeMs: 2000, usiHash: 32, multiPv: 3, ponder },
    });
    expect(next).toEqual({
      ruleSet: RULES, startPosition: INITIAL_START_POSITION,
      seats: { black: { kind: "engine", usiHash: 32, ponder }, white: { kind: "human" } },
      timeControl: { kind: "movetime", movetimeMs: { black: 2000, white: 1000 } },
    });
    expect(declared.seats.black).toEqual({ kind: "engine", usiHash: 16, ponder: false });
    expect(applyEngineInputs(declared, { black: "PST＋FM" }, {})).toEqual(declared);
  });
});
