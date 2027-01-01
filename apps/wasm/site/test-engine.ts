import type { EngineRequest, EngineResponse, EngineTestOptions, Evaluation } from "../crates/engine/web/protocol.js";

export type TimedLine = { line: string; timeMs: number };
type TimedResponse<R extends EngineResponse = EngineResponse> = { message: R; timeMs: number };
type Response<K extends EngineResponse["type"]> = Extract<EngineResponse, { type: K }>;
type Waiter = { receive(response: TimedResponse): void; reject(error: Error): void };

export class TestEngine {
  readonly sent: TimedLine[] = [];
  readonly received: TimedLine[] = [];
  private readonly worker = new Worker(new URL("./engine.worker.ts", import.meta.url), { type: "module" });
  private readonly waiters = new Set<Waiter>();
  private failure?: Error;
  private requestId = 0;

  constructor() {
    this.worker.onmessage = ({ data }: MessageEvent<EngineResponse>) => {
      const timeMs = performance.now();
      if (data.type === "error") {
        this.fail(new Error(data.message));
        return;
      }
      if (data.type === "line") this.received.push({ line: data.line, timeMs });
      for (const waiter of this.waiters) waiter.receive({ message: data, timeMs });
    };
    this.worker.onerror = (event) => {
      event.preventDefault();
      this.fail(new Error(`Worker: ${event.message} (${event.filename}:${event.lineno}:${event.colno})`));
    };
    this.worker.onmessageerror = () => this.fail(new Error("Could not read the engine Worker response"));
  }

  async initialize(evaluation: Evaluation, test: EngineTestOptions) {
    const ready = this.waitFor("initialized");
    this.post({ type: "initialize", evaluation, test });
    return await ready;
  }

  send(line: string): TimedLine {
    const sent = { line, timeMs: performance.now() };
    this.post({ type: "line", line });
    this.sent.push(sent);
    return sent;
  }

  async lineAfter(from: number, match: (line: string) => boolean, timeoutMs?: number): Promise<TimedLine> {
    for (let index = from; index < this.received.length; index++) {
      const entry = this.received[index];
      if (match(entry.line)) return entry;
    }
    const { message, timeMs } = await this.waitFor("line", (response) => match(response.line), timeoutMs);
    return { line: message.line, timeMs };
  }

  async memory() {
    const requestId = ++this.requestId;
    const reply = this.waitFor("memory", (message) => message.requestId === requestId);
    this.post({ type: "memory", requestId });
    return await reply;
  }

  async polls(from: number) {
    const requestId = ++this.requestId;
    const reply = this.waitFor("polls", (message) => message.requestId === requestId);
    this.post({ type: "polls", requestId, from });
    return (await reply).message.entries;
  }

  async quit() {
    const reply = this.waitFor("quit");
    this.send("quit");
    await reply;
  }

  close() {
    this.worker.terminate();
    this.fail(new Error("The engine Worker was closed"));
  }

  private post(request: EngineRequest) {
    this.worker.postMessage(request);
  }

  private fail(error: Error) {
    if (this.failure) return;
    this.failure = error;
    for (const waiter of this.waiters) waiter.reject(error);
  }

  private waitFor<K extends EngineResponse["type"]>(
    type: K,
    match: (message: Response<K>) => boolean = () => true,
    timeoutMs = 15_000,
  ): Promise<TimedResponse<Response<K>>> {
    if (this.failure) return Promise.reject(this.failure);
    const { promise, resolve, reject } = Promise.withResolvers<TimedResponse<Response<K>>>();
    const finish = () => {
      clearTimeout(timer);
      this.waiters.delete(waiter);
    };
    const waiter: Waiter = {
      receive: ({ message, timeMs }) => {
        if (message.type !== type) return;
        const response = message as Response<K>;
        if (!match(response)) return;
        finish();
        resolve({ message: response, timeMs });
      },
      reject: (error) => {
        finish();
        reject(error);
      },
    };
    const timer = setTimeout(() => waiter.reject(new Error(`Timed out waiting for Worker ${type}`)), timeoutMs);
    this.waiters.add(waiter);
    return promise;
  }
}

export function delay(ms: number): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  setTimeout(resolve, ms);
  return promise;
}

export function isBestmove(line: string) {
  return line.startsWith("bestmove ");
}

export function isUsiError(line: string) {
  return line.startsWith("info string error:");
}

export async function expectLine(engine: TestEngine, from: number, match: (line: string) => boolean) {
  const entry = await engine.lineAfter(from, (line) => match(line) || isUsiError(line));
  if (!match(entry.line)) throw new Error(entry.line);
  return entry;
}
