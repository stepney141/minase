import type { EngineRequest, EngineResponse, Evaluation } from "../../crates/engine/web/protocol";
import type { SessionWorker } from "../shared/worker-session";

interface ScriptStep {
  readonly position: string;
  readonly state: string;
  readonly moves: string;
  readonly bestmove: string;
  readonly ponder?: string;
}

const RULES = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";

const SCRIPT: readonly ScriptStep[] = [
  {
    position: "position startpos",
    state:
      `state rules ${RULES} board lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b status ongoing`,
    moves: "moves 6i6h 7i7h",
    bestmove: "bestmove 6i6h",
    ponder: "6d6e",
  },
  {
    position: "position startpos moves 6i6h",
    state:
      `state rules ${RULES} board lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I2P1I3/PPPPPP1PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w status ongoing`,
    moves: "moves 6d6e 7d7e",
    bestmove: "bestmove 6d6e",
    ponder: "7i7h",
  },
  {
    position: "position startpos moves 6i6h 6d6e",
    state:
      `state rules ${RULES} board lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppp1ppppp/3i2p1i3/12/12/3I2P1I3/PPPPPP1PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b status ongoing`,
    moves: "moves 7i7h 8i8h",
    bestmove: "bestmove 7i7h",
    ponder: "7d7e",
  },
  {
    position: "position startpos moves 6i6h 6d6e 7i7h",
    state:
      `state rules ${RULES} board lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppp1ppppp/3i2p1i3/12/12/3I1PP1I3/PPPPP2PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w status ongoing`,
    moves: "moves 7d7e 8d8e",
    bestmove: "bestmove 7d7e",
  },
  {
    position: "position startpos moves 6i6h 6d6e 7i7h 7d7e",
    state:
      `state rules ${RULES} board lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/ppppp2ppppp/3i1pp1i3/12/12/3I1PP1I3/PPPPP2PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b status ongoing`,
    moves: "moves 8i8h 9i9h",
    bestmove: "bestmove resign",
  },
  {
    position: "position startpos moves 6i6h 6d6e 8i8h",
    state:
      `state rules ${RULES} board lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppp1ppppp/3i2p1i3/12/12/3IP1P1I3/PPPP1P1PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w status ongoing`,
    moves: "moves 7d7e 8d8e",
    bestmove: "bestmove 8d8e",
  },
  {
    position: "position startpos moves 6i6h 6d6e 8i8h 8d8e",
    state:
      `state rules ${RULES} board lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppp1p1ppppp/3ip1p1i3/12/12/3IP1P1I3/PPPP1P1PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b status ongoing`,
    moves: "moves 7i7h 9i9h",
    bestmove: "bestmove resign",
  },
];

const FIXED_GAMEOVER_COMMANDS = new Set([
  "gameover",
  "gameover win",
  "gameover lose",
  "gameover draw",
]);

export class FixedUsiWorker implements SessionWorker {
  onmessage: SessionWorker["onmessage"] = null;
  onerror: SessionWorker["onerror"] = null;
  onmessageerror: SessionWorker["onmessageerror"] = null;
  readonly requests: EngineRequest[] = [];
  terminated = false;
  #nextRequest = 0;
  #handleLine?: (line: string) => void;

  constructor(private readonly ponderEnabled: boolean) {}

  postMessage(message: EngineRequest): void {
    if (this.terminated) fail("request after termination");
    this.requests.push(message);
  }

  terminate(): void {
    this.terminated = true;
  }

  deliver(data: EngineResponse): void {
    this.onmessage?.(new MessageEvent("message", { data }));
  }

  // Test code drives the event loop explicitly so it can interleave old replies and restarts.
  flush(): void {
    while (!this.terminated && this.#nextRequest < this.requests.length) {
      const request = this.requests[this.#nextRequest++];
      switch (request.type) {
        case "initialize":
          if (this.#handleLine !== undefined) fail("duplicate initialization");
          this.#handleLine = createFixedUsiEngine(this.ponderEnabled, request.evaluation, (line) => {
            this.deliver({ type: "line", line });
          });
          this.deliver({ type: "initialized", hashMaxMib: 32, linearMemoryBytes: 0 });
          break;
        case "line":
          if (this.#handleLine === undefined) fail("USI received before initialization");
          this.#handleLine(request.line);
          break;
        default:
          fail(`unexpected message: ${request.type}`);
      }
    }
  }
}

function createFixedUsiEngine(
  ponderEnabled: boolean, evaluation: Evaluation, writeLine: (line: string) => void,
): (line: string) => void {
  let rulesSet = false;
  let multiPv = 1;
  let currentStep: ScriptStep | undefined;
  let pondering: ScriptStep | undefined;
  let deferred: string[] = [];
  return handleLine;

  function handleLine(line: string): void {
    if (pondering !== undefined) {
      if (line === "stop" || line === "ponderhit") {
        const result = pondering;
        pondering = undefined;
        writeBestmove(result);
        drainDeferred();
      } else if (FIXED_GAMEOVER_COMMANDS.has(line)) {
        // minase discards a ponder result on gameover, without bestmove.
        pondering = undefined;
        deferred.push(line);
        drainDeferred();
      } else if (line.startsWith("go ")) {
        fail("go received while a ponder search is active");
      } else {
        // minase defers position, state, moves and isready during search.
        deferred.push(line);
      }
      return;
    }

    if (line === "usi") {
      const declarations = [
        "id name minase fixed test engine",
        "option name RuleSet type string default <empty>",
        "option name USI_Hash type spin default 16 min 1 max 32",
        "option name USI_Variant type string default chushogi",
        "option name MultiPV type spin default 1 min 1 max 35856",
        "usiok",
      ];
      for (const line of declarations) writeLine(line);
      return;
    }

    if (line === `setoption name RuleSet value ${RULES}`) {
      rulesSet = true;
      return;
    }
    const variations = /^setoption name MultiPV value ([1-9]\d*)$/.exec(line);
    if (variations !== null) {
      multiPv = Number(variations[1]);
      if (multiPv > 35856) fail(`MultiPV exceeds its declared maximum: ${multiPv}`);
      return;
    }
    if (line === "setoption name USI_Variant value chushogi" || /^setoption name USI_Hash value [1-9]\d*$/.test(line)) {
      return;
    }

    if (line === "isready") {
      if (!rulesSet) fail("isready received before RuleSet");
      if (evaluation === "nnue") writeLine(`info string network_sha256 ${"a".repeat(64)}`);
      writeLine("readyok");
      return;
    }

    if (line === "usinewgame" || FIXED_GAMEOVER_COMMANDS.has(line)) {
      currentStep = undefined;
      return;
    }

    if (line.startsWith("position ")) {
      const step = SCRIPT.find((candidate) => candidate.position === line);
      if (step === undefined) {
        fail(`unexpected position command: ${line}`);
      }
      currentStep = step;
      return;
    }

    if (line === "state") {
      writeLine(requireCurrentStep().state);
      return;
    }

    if (line === "moves") {
      writeLine(requireCurrentStep().moves);
      return;
    }

    if (/^go (ponder )?(movetime [1-9]\d*|btime \d+ wtime \d+ byoyomi \d+)$/.test(line)) {
      const step = requireCurrentStep();
      if (multiPv > 1) {
        const moves = step.moves.slice("moves ".length).split(" ");
        const best = step.bestmove.slice("bestmove ".length);
        const candidates = best === "resign" ? moves : [best, ...moves.filter((move) => move !== best)];
        for (let rank = 1; rank <= multiPv; rank++) {
          const pv = candidates[(rank - 1) % candidates.length];
          writeLine(`info depth 1 multipv ${rank} score cp ${43 - rank} nodes 1 pv ${pv}`);
        }
      }
      if (line.startsWith("go ponder ")) {
        pondering = step;
        if (multiPv === 1) writeLine("info depth 1 score cp 42 nodes 1");
      } else {
        if (ponderEnabled && multiPv === 1 && step.bestmove !== "bestmove resign") {
          writeLine(`info depth 2 nodes 8 nps 80 pv ${step.bestmove.slice("bestmove ".length)}`);
        }
        writeBestmove(step);
      }
      return;
    }

    fail(`unexpected command: ${line}`);
  }

  function requireCurrentStep(): ScriptStep {
    if (currentStep === undefined) {
      fail("state, moves, or go received before a scripted position");
    }
    return currentStep;
  }

  function writeBestmove(step: ScriptStep): void {
    writeLine(ponderEnabled && step.ponder !== undefined
      ? `${step.bestmove} ponder ${step.ponder}`
      : step.bestmove);
  }

  function drainDeferred(): void {
    const lines = deferred;
    deferred = [];
    for (const line of lines) handleLine(line);
  }
}

function fail(message: string): never {
  throw new Error(`fixed-usi: ${message}`);
}
