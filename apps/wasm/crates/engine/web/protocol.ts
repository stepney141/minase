export type Evaluation = "nnue" | "pst";

export type EngineSettings = {
  hashDefaultMib: number;
  hashMaxMib: number;
  pollIntervalMs: number;
  byoyomiMarginMs: number;
};

export type EngineInitialization = {
  evaluation: { kind: "nnue"; bytes: Uint8Array; expectedSha256: string } | { kind: "pst" };
  settings: EngineSettings;
};

export type EngineTestOptions = {
  tuning?: boolean;
  pollIntervalMs?: number;
  byoyomiMarginMs?: number;
};

export type EngineInitRequest = { type: "initialize"; evaluation: Evaluation; test?: EngineTestOptions };

export type EngineRequest =
  | EngineInitRequest
  | { type: "line"; line: string }
  | { type: "memory"; requestId: number }
  | { type: "polls"; requestId: number; from: number };

export type Poll = { ply: number; timeMs: number };

export type EngineResponse =
  | { type: "initialized"; hashMaxMib: number; linearMemoryBytes: number }
  | { type: "line"; line: string }
  | { type: "error"; message: string }
  | { type: "quit" }
  | { type: "memory"; requestId: number; bytes: number }
  | { type: "polls"; requestId: number; entries: Poll[] };
