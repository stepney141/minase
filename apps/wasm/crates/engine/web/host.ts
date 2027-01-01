import type { EngineInitialization, EngineInitRequest, EngineRequest, EngineResponse, Poll } from "./protocol.js";
import * as standardBindings from "./wasm/engine.js";
import * as tuningBindings from "./wasm/engine-tuning.js";

type InboxLine = { line: string; receivedMs: number };

// Install once in a dedicated Worker. The caller supplies prepared data for each initialization request.
export function installEngineHost(prepare: (request: EngineInitRequest) => Promise<EngineInitialization>) {
  const inbox: InboxLine[] = [];
  let inboxHead = 0;
  let state: "new" | "initializing" | "ready" | "closed" = "new";
  let engine: { drive(): Promise<boolean>; linearMemoryBytes(): number };
  let driving = false;
  const memoryRequests: number[] = [];
  let polls: Poll[] | undefined;

  const channel = new MessageChannel();
  let resume: () => void;
  channel.port1.onmessage = () => resume();

  function send(message: EngineResponse) {
    postMessage(message);
  }

  // wasm-bindgen's imports are scoped to this Worker's single engine instance.
  Object.assign(globalThis, {
    minaseEngineHost: {
      take_line(): InboxLine | undefined {
        if (inboxHead === inbox.length) return undefined;
        const input = inbox[inboxHead++];
        if (inboxHead === inbox.length) {
          inbox.length = 0;
          inboxHead = 0;
        }
        return input;
      },
      emit_line(line: string) {
        send({ type: "line", line });
      },
      now_ms() {
        return performance.now();
      },
      yield_to_host(ply: number): Promise<void> {
        if (polls) polls.push({ ply, timeMs: performance.now() });
        const { promise, resolve } = Promise.withResolvers<void>();
        resume = resolve;
        channel.port2.postMessage(null);
        return promise;
      },
    },
  });

  function fail(error: unknown) {
    state = "closed";
    let message = String(error);
    if (error instanceof Error && error.stack) {
      message = error.stack.startsWith(message) ? error.stack : `${message}\n${error.stack}`;
    }
    send({ type: "error", message });
    close();
  }

  async function initialize(request: EngineInitRequest) {
    try {
      const wasm: typeof WebAssembly & { Suspending?: unknown; promising?: unknown } = WebAssembly;
      if (typeof wasm.Suspending !== "function" || typeof wasm.promising !== "function") {
        throw new Error("This browser does not support WebAssembly JSPI");
      }
      const { evaluation, settings } = await prepare(request);

      const bindings = request.test?.tuning ? tuningBindings : standardBindings;
      await bindings.default();
      const args = [settings.hashDefaultMib, settings.hashMaxMib, settings.pollIntervalMs, settings.byoyomiMarginMs] as const;
      let session: standardBindings.Engine;
      switch (evaluation.kind) {
        case "nnue":
          session = bindings.initialize_nnue(evaluation.bytes, evaluation.expectedSha256, ...args);
          break;
        case "pst":
          session = bindings.initialize_pst_fm(...args);
          break;
      }
      polls = request.test ? [] : undefined;
      engine = { drive: () => bindings.drive(session), linearMemoryBytes: bindings.linear_memory_bytes };
      state = "ready";
      send({ type: "initialized", hashMaxMib: settings.hashMaxMib, linearMemoryBytes: engine.linearMemoryBytes() });
      void drain();
    } catch (error) {
      fail(error);
    }
  }

  async function drain() {
    if (state !== "ready" || driving) return;
    driving = true;
    try {
      while (inboxHead !== inbox.length) {
        if (await engine.drive()) {
          state = "closed";
          send({ type: "quit" });
          close();
          return;
        }
      }
      // Even the read-only wasm export must wait until the JSPI call has returned.
      if (memoryRequests.length !== 0) {
        const bytes = engine.linearMemoryBytes();
        for (const requestId of memoryRequests) send({ type: "memory", requestId, bytes });
        memoryRequests.length = 0;
      }
    } catch (error) {
      fail(error);
    } finally {
      driving = false;
    }
  }

  addEventListener("message", ({ data }: MessageEvent<EngineRequest>) => {
    switch (data.type) {
      case "initialize":
        if (state !== "new") {
          fail(new Error("The engine Worker can only be initialized once"));
          return;
        }
        state = "initializing";
        void initialize(data);
        break;
      case "line":
        inbox.push({ line: data.line, receivedMs: performance.now() });
        void drain();
        break;
      case "memory":
        memoryRequests.push(data.requestId);
        void drain();
        break;
      case "polls":
        if (!polls) {
          fail(new Error("Poll recording is not enabled"));
          return;
        }
        send({ type: "polls", requestId: data.requestId, entries: polls.slice(data.from) });
        break;
    }
  });
}
