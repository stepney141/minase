import type { Seat } from "./seat";

export const MAX_CONNECTION_LOG_LINES = 200;

export type LogDirection = "sent" | "received" | "system";

export interface ConnectionLogEntry {
  readonly direction: LogDirection;
  readonly line: string;
}

export type ConnectionLogs = Readonly<
  Record<Seat, readonly ConnectionLogEntry[]>
>;

export function createConnectionLogs(): ConnectionLogs {
  return { black: [], white: [] };
}

export function appendConnectionLog(
  current: ConnectionLogs,
  seat: Seat,
  entry: ConnectionLogEntry,
): ConnectionLogs {
  const updatedSeatLog = [...current[seat], entry];
  const retainedSeatLog = updatedSeatLog.slice(-MAX_CONNECTION_LOG_LINES);

  return {
    ...current,
    [seat]: retainedSeatLog,
  };
}
