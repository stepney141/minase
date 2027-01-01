import { tr } from "./i18n";
import type { Seat } from "./seat";
import { formatPositionBase, type StartPosition } from "./start-position";

export type TimeControl =
  | {
      readonly kind: "movetime";
      readonly movetimeMs: Readonly<Record<Seat, number>>;
    }
  | {
      readonly kind: "clock";
      readonly mainTimeMs: number;
      readonly byoyomiMs: number;
    };

export function formatPositionCommand(startPosition: StartPosition, moves: readonly string[]): string {
  let command = formatPositionBase(startPosition.baseSfen);
  if (startPosition.moves.length > 0) {
    command += ` moves ${startPosition.moves.join(" ")}`;
  }
  if (moves.length > 0) {
    command += `${startPosition.moves.length > 0 ? " " : " moves "}${moves.join(" ")}`;
  }
  return command;
}

export function formatGoCommand(
  timeControl: TimeControl,
  seat: Seat,
  mainMs: Readonly<Record<Seat, number>> | undefined,
): string {
  if (timeControl.kind === "movetime") {
    return `go movetime ${timeControl.movetimeMs[seat]}`;
  }
  if (mainMs === undefined) {
    throw new Error(tr({ ja: "clock main time is required", en: "Main time is required for the clock." }));
  }
  return `go btime ${mainMs.black} wtime ${mainMs.white} byoyomi ${timeControl.byoyomiMs}`;
}
