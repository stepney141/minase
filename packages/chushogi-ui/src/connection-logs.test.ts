import { describe, expect, it } from "vitest";
import { MAX_CONNECTION_LOG_LINES, appendConnectionLog, createConnectionLogs } from "./connection-logs";

describe("connection logs", () => {
  it("retains the most recent 200 lines separately for each seat", () => {
    const whiteEntry = { direction: "received" as const, line: "usiok" };
    let logs = appendConnectionLog(createConnectionLogs(), "white", whiteEntry);

    for (let index = 0; index < MAX_CONNECTION_LOG_LINES + 5; index += 1) {
      logs = appendConnectionLog(logs, "black", {
        direction: "received",
        line: `line ${index}`,
      });
    }

    expect(logs.black).toHaveLength(MAX_CONNECTION_LOG_LINES);
    expect(logs.black[0]?.line).toBe("line 5");
    expect(logs.black.at(-1)?.line).toBe("line 204");
    expect(logs.white).toEqual([whiteEntry]);
  });
});
