import config from "../../engine-config.json";
import type { EngineRequest, EngineResponse, Evaluation } from "../../crates/engine/web/protocol";
import { GameController } from "./game";
import type { AnalysisSnapshot, GameSnapshot } from "./game";
import { appendConnectionLog, createConnectionLogs, type ConnectionLogEntry, type ConnectionLogs } from "@stepney141/minase-chushogi-ui/connection-logs";
import { tr } from "@stepney141/minase-chushogi-ui/i18n";
import type { SearchInfo } from "@stepney141/minase-chushogi-ui/search-display";
import type { Seat } from "@stepney141/minase-chushogi-ui/seat";

export interface WorkerSessionHandlers {
  changed(snapshot: GameSnapshot): void;
  analysisChanged?(snapshot: AnalysisSnapshot): void;
  searchInfo(seat: Seat, update: SearchInfo): void;
  connectionLogsChanged(logs: ConnectionLogs): void;
  connectionStateChanged(text: string, error: boolean): void;
}

export interface WorkerSession {
  readonly controller: GameController;
  close(): void;
}

export interface SessionWorker {
  postMessage(message: EngineRequest): void;
  onmessage: ((event: MessageEvent<EngineResponse>) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
  onmessageerror: ((event: MessageEvent) => void) | null;
  terminate(): void;
}

function createEngineWorker(): SessionWorker {
  return new Worker(new URL("../engine.worker.ts", import.meta.url), { type: "module" });
}

export function createWorkerSession(
  seat: Seat,
  evaluation: Evaluation,
  initialRules: string,
  handlers: WorkerSessionHandlers,
  now: () => number,
  createWorker: () => SessionWorker = createEngineWorker,
): WorkerSession {
  const worker = createWorker();
  let logs = createConnectionLogs();
  let closed = false;

  function log(direction: ConnectionLogEntry["direction"], line: string): void {
    logs = appendConnectionLog(logs, seat, { direction, line });
    handlers.connectionLogsChanged(logs);
  }

  function closeWorker(): void {
    if (closed) return;
    closed = true;
    worker.onmessage = worker.onerror = worker.onmessageerror = null;
    worker.terminate();
  }

  const controller = new GameController({
    send(_seat, line): void {
      if (closed) throw new Error(tr({
        ja: "終了したWorkerにUSI行は送信できません。",
        en: "Cannot send a USI line to a closed Worker.",
      }));
      worker.postMessage({ type: "line", line });
      log("sent", line);
    },
    changed(snapshot, engineError): void {
      if (!snapshot.engineUsable) {
        closeWorker();
        if (engineError !== undefined) {
          handlers.connectionStateChanged(engineError.split("\n", 1)[0], true);
        }
      } else if (snapshot.phase === "ready") {
        handlers.connectionStateChanged(tr({ ja: "エンジン接続済み", en: "Engine connected" }), false);
      }
      handlers.changed(snapshot);
    },
    analysisChanged(snapshot): void {
      handlers.analysisChanged?.(snapshot);
    },
    searchInfo(seat, update): void {
      handlers.searchInfo(seat, update);
    },
    diagnostic(line): void {
      log("system", line);
    },
  }, seat, now);

  worker.onmessage = ({ data }): void => {
    if (closed) return;
    switch (data.type) {
      case "initialized":
        controller.engineStarted(seat, config.hashMaxMib, 1, initialRules);
        break;
      case "line":
        log("received", data.line);
        controller.receive(seat, data.line);
        break;
      case "error":
        controller.engineFailed(data.message);
        break;
      case "quit":
        controller.engineFailed(tr({ ja: "エンジンが終了しました。", en: "The engine stopped." }));
        break;
      case "memory":
      case "polls":
        controller.engineFailed(tr({
          ja: `Workerから予期しない通知を受信しました: ${data.type}`,
          en: `Unexpected message from the Worker: ${data.type}`,
        }));
        break;
    }
  };
  worker.onerror = (event): void => {
    if (closed) return;
    event.preventDefault();
    controller.engineFailed(tr({
      ja: `エンジンの実行に失敗しました: ${event.message}`,
      en: `The engine failed to run: ${event.message}`,
    }));
  };
  worker.onmessageerror = (): void => {
    if (!closed) controller.engineFailed(tr({
      ja: "エンジンの応答を読み取れませんでした。",
      en: "Could not read the engine response.",
    }));
  };
  handlers.connectionStateChanged(tr({ ja: "エンジンを読み込み中…", en: "Loading engine…" }), false);
  worker.postMessage({ type: "initialize", evaluation });
  return {
    controller,
    close(): void {
      if (!closed) controller.engineFailed(tr({ ja: "エンジンとの接続を閉じました。", en: "The engine connection closed." }));
    },
  };
}
