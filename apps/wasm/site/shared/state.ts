import { seatName, tr } from "@stepney141/minase-chushogi-ui/i18n";
import { parseCanonicalRules } from "@stepney141/minase-chushogi-ui/rules";
import { SEATS, type Seat } from "@stepney141/minase-chushogi-ui/seat";
import { INITIAL_START_POSITION, validateStartPosition } from "@stepney141/minase-chushogi-ui/start-position";
import type { EngineAssignment } from "./engines";
import type {
  GameSettings,
  SeatSettings,
  SeatSpinValues,
  SpinField,
  SettingsField,
  SettingsValidationError,
} from "./types";
import type { EngineMetadata } from "./game";

export const DEFAULT_MOVETIME_MS = 1_000;

export interface LimitedSpinOption {
  readonly name: "USI_Hash" | "MultiPV";
  readonly field: SpinField;
  readonly id: "usi-hash" | "multipv";
  readonly engineLimitKey?: "maxHashMiB";
  readonly unit: string;
  readonly limitLabel: string;
}

export const USI_HASH: LimitedSpinOption = {
  name: "USI_Hash",
  field: "usiHash",
  id: "usi-hash",
  engineLimitKey: "maxHashMiB",
  unit: "MiB",
  limitLabel: tr({ ja: "メモリ上限", en: "memory limit" }),
};
export const LIMITED_SPIN_OPTIONS: readonly LimitedSpinOption[] = [
  USI_HASH,
  { name: "MultiPV", field: "multiPv", id: "multipv", unit: "", limitLabel: tr({ ja: "読み筋の本数の上限", en: "PV count limit" }) },
];

export interface SeatInputs {
  readonly movetimeMs?: number;
  readonly usiHash?: number;
  readonly multiPv?: number;
  readonly ponder?: boolean;
}

export type EngineInputs = Readonly<Record<string, SeatInputs>>;

export function rememberEngineInputs(
  store: EngineInputs,
  assignment: EngineAssignment,
  drafts: Partial<Record<Seat, SeatInputs>>,
  initializedSeats: readonly Seat[],
): EngineInputs {
  let result = { ...store };
  for (const seat of SEATS) {
    const name = assignment[seat];
    const draft = drafts[seat];
    if (initializedSeats.includes(seat) && name !== undefined && draft !== undefined) {
      result = { ...result, [name]: { ...draft } };
    }
  }
  return result;
}

export function applyEngineInputs(
  declared: GameSettings,
  assignment: EngineAssignment,
  store: EngineInputs,
): GameSettings {
  const seats = { ...declared.seats };
  let timeControl = declared.timeControl;
  for (const seat of SEATS) {
    const name = assignment[seat];
    const inputs = name === undefined || !Object.hasOwn(store, name) ? undefined : store[name];
    const seatSettings = seats[seat];
    if (inputs === undefined || seatSettings.kind !== "engine") continue;
    if (inputs.movetimeMs !== undefined && timeControl.kind === "movetime") {
      timeControl = {
        ...timeControl,
        movetimeMs: { ...timeControl.movetimeMs, [seat]: inputs.movetimeMs },
      };
    }
    const values: Partial<Record<SpinField, number>> = {};
    for (const { field } of LIMITED_SPIN_OPTIONS) {
      if (seatSettings[field] !== undefined && inputs[field] !== undefined) {
        values[field] = inputs[field];
      }
    }
    seats[seat] = {
      ...seatSettings,
      ...values,
      ...(seatSettings.ponder !== undefined && inputs.ponder !== undefined
        ? { ponder: inputs.ponder }
        : {}),
    };
  }
  return { ...declared, seats, timeControl };
}

export function createDefaultGameSettings(
  ruleSet: string,
  engineSeat: Seat,
  declaredDefaults: SeatSpinValues = {},
): GameSettings {
  return {
    ruleSet,
    startPosition: INITIAL_START_POSITION,
    seats: {
      black: engineSeat === "black" ? createDefaultSeatSettings(declaredDefaults) : { kind: "human" },
      white: engineSeat === "white" ? createDefaultSeatSettings(declaredDefaults) : { kind: "human" },
    },
    timeControl: {
      kind: "movetime",
      movetimeMs: {
        black: DEFAULT_MOVETIME_MS,
        white: DEFAULT_MOVETIME_MS,
      },
    },
  };
}

export function declaredSettingsDefaults(
  engine: EngineMetadata,
  seat: Seat,
): GameSettings {
  if (engine.initialRules === undefined) {
    throw new Error(tr({ ja: "規則の初期値が未設定です。", en: "The default rules are not set." }));
  }
  const defaults: Partial<Record<SpinField, number>> = {};
  for (const option of LIMITED_SPIN_OPTIONS) {
    const declared = declaredOptionDefault(engine, option.name);
    if (declared === undefined) continue;
    const parsed = Number(declared);
    if (Number.isSafeInteger(parsed) && parsed > 0) {
      const limit = effectiveOptionLimit(engine, option);
      if (limit === undefined) {
        if (option.engineLimitKey === undefined) continue;
        throw new Error(tr({
          ja: `${seat}の${option.limitLabel}がありません。`,
          en: `The ${option.limitLabel} for ${seatName(seat)} is missing.`,
        }));
      }
      defaults[option.field] = Math.min(parsed, limit);
    }
  }
  const settings = createDefaultGameSettings(engine.initialRules, seat, defaults);
  return { ...settings, seats: { ...settings.seats, [seat]: { ...settings.seats[seat], ponder: false } } };
}

function declaredOptionDefault(
  engine: EngineMetadata,
  name: string,
): string | undefined {
  return engine.options.find(
    (option) => option.name.toLowerCase() === name.toLowerCase(),
  )?.defaultValue;
}

function createDefaultSeatSettings(values: SeatSpinValues): SeatSettings {
  const definedValues: Partial<Record<SpinField, number>> = {};
  for (const { field } of LIMITED_SPIN_OPTIONS) {
    if (values[field] !== undefined) definedValues[field] = values[field];
  }
  return { kind: "engine", ...definedValues };
}

export function effectiveOptionLimit(
  engine: EngineMetadata,
  option: LimitedSpinOption,
): number | undefined {
  const engineLimit = option.engineLimitKey === undefined ? undefined : engine[option.engineLimitKey];
  if (option.engineLimitKey !== undefined && engineLimit === undefined) return undefined;
  const declaredOption = engine.options.find(
    (candidate) => candidate.name.toLowerCase() === option.name.toLowerCase(),
  );
  const declaredMax = declaredOption?.type === "spin"
    ? /(?:^| )max (\S+)(?: |$)/.exec(declaredOption.declaration)?.[1]
    : undefined;
  if (declaredMax === undefined) return engineLimit;
  const maximum = Number(declaredMax);
  if (!Number.isSafeInteger(maximum) || maximum < 1) {
    throw new Error(tr({
      ja: `${option.name}の宣言上限が不正です。`,
      en: `The declared maximum for ${option.name} is invalid.`,
    }));
  }
  return engineLimit === undefined ? maximum : Math.min(engineLimit, maximum);
}

export function effectiveSeatLimits(engine: EngineMetadata | undefined): SeatSpinValues {
  const limits: Partial<Record<SpinField, number>> = {};
  if (engine === undefined) return limits;
  for (const option of LIMITED_SPIN_OPTIONS) {
    const limit = effectiveOptionLimit(engine, option);
    if (limit !== undefined) limits[option.field] = limit;
  }
  return limits;
}

export function validateGameSettings(
  settings: GameSettings,
  limits: Readonly<Partial<Record<Seat, SeatSpinValues>>>,
): readonly SettingsValidationError[] {
  const errors: SettingsValidationError[] = [];

  try {
    parseCanonicalRules(settings.ruleSet);
  } catch (error) {
    if (!(error instanceof Error)) {
      throw error;
    }
    errors.push({ field: "ruleSet", message: error.message });
  }

  try {
    validateStartPosition(settings.startPosition);
  } catch (error) {
    if (!(error instanceof Error)) throw error;
    errors.push({ field: "startPosition", message: error.message });
  }

  for (const seat of ["black", "white"] as const) {
    const seatSettings = settings.seats[seat];
    if (seatSettings.kind === "human") {
      continue;
    }
    const label = seatName(seat);
    if (settings.timeControl.kind === "movetime") {
      validatePositiveInteger(
        settings.timeControl.movetimeMs[seat],
        `${seat}.movetimeMs`,
        tr({ ja: `${label}のmovetime`, en: `${label}'s movetime` }),
        errors,
      );
    }
    for (const option of LIMITED_SPIN_OPTIONS) {
      const value = seatSettings[option.field];
      if (value === undefined) continue;
      const limit = limits[seat]?.[option.field];
      const field = `${seat}.${option.field}` as const;
      if (!Number.isSafeInteger(value) || value < 1) {
        errors.push({ field, message: tr({
          ja: `${label}の${option.name}は1以上の安全な整数で入力してください。`,
          en: `${label}'s ${option.name} must be a safe integer of at least 1.`,
        }) });
      } else if (limit === undefined) {
        errors.push({ field, message: tr({
          ja: `${label}の${option.limitLabel}が未取得です。`,
          en: `The ${option.limitLabel} for ${label} has not yet been received.`,
        }) });
      } else if (value > limit) {
        const unit = option.unit === "" ? "" : ` ${option.unit}`;
        errors.push({ field, message: tr({
          ja: `${label}の${option.name}は${limit}${unit}以下で入力してください。`,
          en: `${label}'s ${option.name} must be at most ${limit}${unit}.`,
        }) });
      }
    }
  }

  if (settings.timeControl.kind === "clock") {
    validateNonNegativeInteger(
      settings.timeControl.mainTimeMs,
      "mainTimeMs",
      tr({ ja: "持ち時間", en: "Main time" }),
      errors,
    );
    validateNonNegativeInteger(
      settings.timeControl.byoyomiMs,
      "byoyomiMs",
      tr({ ja: "秒読み", en: "Byoyomi" }),
      errors,
    );
    if (
      settings.timeControl.mainTimeMs === 0 &&
      settings.timeControl.byoyomiMs === 0
    ) {
      errors.push({
        field: "byoyomiMs",
        message: tr({
          ja: "持ち時間と秒読みの両方を0にすることはできません。",
          en: "Main time and byoyomi cannot both be zero.",
        }),
      });
    }
  }

  return errors;
}

function validateNonNegativeInteger(
  value: number,
  field: SettingsField,
  label: string,
  errors: SettingsValidationError[],
): void {
  if (!Number.isInteger(value) || value < 0) {
    errors.push({
      field,
      message: tr({ ja: `${label}は0以上の整数で入力してください。`, en: `${label} must be a non-negative integer.` }),
    });
  }
}

function validatePositiveInteger(
  value: number,
  field: SettingsField,
  label: string,
  errors: SettingsValidationError[],
): void {
  if (!Number.isInteger(value) || value <= 0) {
    errors.push({
      field,
      message: tr({ ja: `${label}は正の整数で入力してください。`, en: `${label} must be a positive integer.` }),
    });
  }
}
