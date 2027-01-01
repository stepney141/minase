import type { ClockSnapshot } from "./game-view";
import type { Seat } from "./seat";

export function formatClockTime(ms: number): string {
  const totalSeconds = Math.ceil(Math.max(0, ms) / 1_000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

export function describeClock(
  clock: ClockSnapshot,
  now: number,
): Readonly<Record<Seat, { readonly main: string; readonly byoyomi: string }>> {
  const describeSeat = (seat: Seat) => {
    const running = clock.running?.seat === seat;
    const elapsed = running ? now - clock.running.startedAt : 0;
    const mainMs = Math.max(0, clock.mainMs[seat] - elapsed);
    const byoyomiMs =
      elapsed <= clock.mainMs[seat]
        ? clock.byoyomiMs
        : Math.max(0, clock.mainMs[seat] + clock.byoyomiMs - elapsed);
    return {
      main: formatClockTime(mainMs),
      byoyomi: String(Math.ceil(byoyomiMs / 1_000)),
    };
  };

  return { black: describeSeat("black"), white: describeSeat("white") };
}
