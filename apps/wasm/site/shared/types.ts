import type { Seat } from "@stepney141/minase-chushogi-ui/seat";
import type { StartPosition } from "@stepney141/minase-chushogi-ui/start-position";
import type { TimeControl } from "@stepney141/minase-chushogi-ui/usi-commands";

export type SpinField = "usiHash" | "multiPv";
export type SeatSpinValues = Readonly<Partial<Record<SpinField, number>>>;

export type SeatSettings =
  | {
      readonly kind: "engine";
      readonly usiHash?: number;
      readonly multiPv?: number;
      readonly ponder?: boolean;
    }
  | { readonly kind: "human" };

export interface GameSettings {
  readonly ruleSet: string;
  readonly startPosition: StartPosition;
  readonly seats: Readonly<Record<Seat, SeatSettings>>;
  readonly timeControl: TimeControl;
}

export type SettingsField =
  | "ruleSet"
  | "startPosition"
  | "black.movetimeMs"
  | "black.usiHash"
  | "black.multiPv"
  | "white.movetimeMs"
  | "white.usiHash"
  | "white.multiPv"
  | "mainTimeMs"
  | "byoyomiMs";

export interface SettingsValidationError {
  readonly field: SettingsField;
  readonly message: string;
}
