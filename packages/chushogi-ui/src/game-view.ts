import type { Seat } from "./seat";

export type GamePhase =
  | "idle"
  | "handshake"
  | "ready"
  | "starting"
  | "playing"
  | "finished"
  | "stopped";

export type GameOutcome =
  | { readonly kind: "win"; readonly winner: Seat; readonly reason: string }
  | { readonly kind: "draw"; readonly reason: string }
  | { readonly kind: "cancelled"; readonly reason: string };

export interface ClockSnapshot {
  readonly byoyomiMs: number;
  readonly mainMs: Readonly<Record<Seat, number>>;
  readonly running?: {
    readonly seat: Seat;
    readonly startedAt: number;
  };
}

export interface GameSummary {
  readonly heading: string;
  readonly termination?: { readonly result: string; readonly reason: string };
}

export interface GameView {
  readonly phase: GamePhase;
  readonly activeSeat?: Seat;
  readonly turnActivity?: "checking-position" | "awaiting-human-move" | "searching";
  readonly ponderingSeats: readonly Seat[];
  readonly outcome?: GameOutcome;
  readonly terminationReason?: string;
}
