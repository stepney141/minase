import {
  createAnalysisSearchState,
  effectiveAnalysisMultiPvMax,
  updateAnalysisSearch,
  type AnalysisSearchState,
  type AnalysisTarget,
} from "@stepney141/minase-chushogi-ui/analysis";
import type { AnalysisRunState } from "@stepney141/minase-chushogi-ui/analysis-panel";
import type { ClockSnapshot, GameOutcome, GamePhase } from "@stepney141/minase-chushogi-ui/game-view";
import { seatName, tr } from "@stepney141/minase-chushogi-ui/i18n";
import { formatRulesExpression, parseCanonicalRules } from "@stepney141/minase-chushogi-ui/rules";
import { createSearchDisplay, updateSearchDisplay, type SearchDisplay, type SearchInfo } from "@stepney141/minase-chushogi-ui/search-display";
import type { Seat } from "@stepney141/minase-chushogi-ui/seat";
import { formatGoCommand, formatPositionCommand } from "@stepney141/minase-chushogi-ui/usi-commands";
import {
  effectiveSeatLimits,
  LIMITED_SPIN_OPTIONS,
  USI_HASH,
  validateGameSettings,
} from "./state";
import type { GameSettings } from "./types";

const WIN_REASONS = new Set([
  "royal-capture",
  "repetition",
  "piece-exhaustion",
  "bare-king",
  "stalemate",
  "mate",
]);
const DRAW_REASONS = new Set([
  "repetition",
  "piece-exhaustion",
  "bare-king",
]);

export interface EngineOption {
  readonly name: string;
  readonly type: string;
  readonly defaultValue?: string;
  readonly declaration: string;
}

export interface EngineMetadata {
  readonly maxHashMiB?: number;
  readonly maxThreads?: number;
  readonly initialRules?: string;
  readonly name?: string;
  readonly options: readonly EngineOption[];
  readonly handshakeComplete: boolean;
}

export interface GameSnapshot {
  readonly phase: GamePhase;
  readonly engineUsable: boolean;
  readonly engines: Readonly<Record<Seat, EngineMetadata>>;
  readonly moves: readonly string[];
  readonly searches: readonly SearchDisplay[];
  readonly evals: readonly (string | undefined)[];
  readonly boardSnapshots: readonly string[];
  readonly currentBoard?: string;
  readonly activeSeat?: Seat;
  readonly turnActivity?: "checking-position" | "awaiting-human-move" | "searching";
  readonly ponderingSeats: readonly Seat[];
  readonly legalMoves?: readonly string[];
  readonly outcome?: GameOutcome;
  readonly terminationReason?: string;
  readonly clock?: ClockSnapshot;
}

export interface GameControllerObserver {
  send(seat: Seat, line: string): void;
  changed(snapshot: GameSnapshot, engineError?: string): void;
  analysisChanged?(snapshot: AnalysisSnapshot): void;
  searchInfo(seat: Seat, update: SearchInfo): void;
  diagnostic(message: string): void;
}

export interface AnalysisSnapshot {
  readonly active: boolean;
  readonly target?: AnalysisTarget;
  readonly run: AnalysisRunState;
}

export interface AnalysisRequest {
  readonly ruleSet: string;
  readonly usiHash?: number;
  readonly multiPv: number;
  readonly target: AnalysisTarget;
}

type AnalysisConfig = Pick<AnalysisRequest, "ruleSet" | "usiHash" | "multiPv">;

interface PendingAnalysis {
  readonly id: number;
  readonly config: AnalysisConfig;
  readonly target: AnalysisTarget;
  readonly position: string;
}

type AnalysisWork =
  | { readonly kind: "checking-state"; readonly request: PendingAnalysis }
  | { readonly kind: "searching"; readonly request: PendingAnalysis; search: AnalysisSearchState };

type ReadyBarrier =
  | { readonly kind: "drain" }
  | { readonly kind: "analysis-configure"; readonly requestId: number; readonly config: AnalysisConfig; failed: boolean }
  | { readonly kind: "game-ready" };

interface MutableEngineMetadata {
  initialRules?: string;
  maxHashMiB?: number;
  maxThreads?: number;
  name?: string;
  options: EngineOption[];
  handshakeComplete: boolean;
}

interface MutableClock {
  readonly byoyomiMs: number;
  readonly mainMs: Record<Seat, number>;
  running?: {
    readonly seat: Seat;
    readonly startedAt: number;
  };
}

interface ParsedState {
  readonly rules: string;
  readonly board: string;
  readonly side: Seat;
  readonly status:
    | { readonly kind: "ongoing" }
    | { readonly kind: "win"; readonly winner: Seat; readonly reason: string }
    | { readonly kind: "draw"; readonly reason: string };
}

interface PonderSearch {
  readonly move: string;
  readonly state: ParsedState;
  readonly legalMoves: readonly string[];
  search: SearchDisplay;
}

type InternalPhase =
  | GamePhase
  | "awaiting-analysis-drain"
  | "awaiting-ready"
  | "awaiting-start-state"
  | "awaiting-turn-state"
  | "awaiting-moves"
  | "awaiting-ponder-state"
  | "awaiting-ponder-moves"
  | "awaiting-ponder-stop"
  | "awaiting-human-move"
  | "searching";

export class GameController {
  readonly #observer: GameControllerObserver;
  readonly #engineSeat: Seat;
  readonly #now: () => number;
  readonly #engines: Record<Seat, MutableEngineMetadata> = {
    black: { options: [], handshakeComplete: false },
    white: { options: [], handshakeComplete: false },
  };
  #phase: InternalPhase = "idle";
  #engineUsable = true;
  #settings?: GameSettings;
  #firstSeat?: Seat;
  #expectedStartBoard?: string;
  #moves: string[] = [];
  #searches: SearchDisplay[] = [];
  #boardSnapshots: string[] = [];
  #currentBoard?: string;
  #activeSeat?: Seat;
  #legalMoves?: Set<string>;
  #latestSearch = createSearchDisplay();
  #pendingPonder?: { readonly move: string; state?: ParsedState };
  #ponder?: PonderSearch;
  readonly #readyQueue: ReadyBarrier[] = [];
  #analysisSnapshot: AnalysisSnapshot = { active: false, run: { kind: "idle" } };
  #analysisRequestId = 0;
  #activeAnalysisRequestId?: number;
  #pendingAnalysis?: PendingAnalysis;
  #analysisWork?: AnalysisWork;
  #appliedAnalysisConfig?: AnalysisConfig;
  #lastTerminal?: { readonly key: string; readonly reason: string };
  #outcome?: GameOutcome;
  #terminationReason?: string;
  #clock?: MutableClock;
  #deadlineTimer?: ReturnType<typeof setTimeout>;

  constructor(
    observer: GameControllerObserver,
    engineSeat: Seat,
    now: () => number,
  ) {
    this.#observer = observer;
    this.#engineSeat = engineSeat;
    this.#now = now;
  }

  get snapshot(): GameSnapshot {
    const turnActivity = publicTurnActivity(this.#phase);
    const snapshot: GameSnapshot = {
      phase: publicPhase(this.#phase),
      engineUsable: this.#engineUsable,
      engines: {
        black: copyEngineMetadata(this.#engines.black),
        white: copyEngineMetadata(this.#engines.white),
      },
      moves: [...this.#moves],
      searches: [...this.#searches],
      evals: this.#searches.map((search) => search.score),
      boardSnapshots: [...this.#boardSnapshots],
      ponderingSeats: this.#ponder === undefined ? [] : [this.#engineSeat],
    };
    return {
      ...snapshot,
      ...(this.#currentBoard === undefined
        ? {}
        : { currentBoard: this.#currentBoard }),
      ...(this.#activeSeat === undefined ? {} : { activeSeat: this.#activeSeat }),
      ...(turnActivity === undefined ? {} : { turnActivity }),
      ...(this.#phase !== "awaiting-human-move" || this.#legalMoves === undefined
        ? {}
        : { legalMoves: [...this.#legalMoves] }),
      ...(this.#outcome === undefined ? {} : { outcome: this.#outcome }),
      ...(this.#terminationReason === undefined
        ? {}
        : { terminationReason: this.#terminationReason }),
      ...(this.#clock === undefined
        ? {}
        : {
            clock: {
              byoyomiMs: this.#clock.byoyomiMs,
              mainMs: { ...this.#clock.mainMs },
              ...(this.#clock.running === undefined
                ? {}
                : { running: { ...this.#clock.running } }),
            },
          }),
    };
  }

  engineStarted(
    seat: Seat,
    maxHashMiB: number,
    maxThreads: number,
    initialRules: string,
  ): void {
    if (this.#phase === "stopped" || this.#phase === "finished") {
      return;
    }
    if (seat !== this.#engineSeat) {
      this.#fail(tr({
        ja: `${seat}の未割り当てのエンジンが起動しました。`,
        en: `An engine started for the unassigned seat ${seat}.`,
      }));
      return;
    }
    if (this.#phase !== "idle") {
      this.#fail(tr({
        ja: `${seat}のWorkerが起動完了を重複して通知しました。`,
        en: `The Worker for ${seat} reported that it was ready more than once.`,
      }));
      return;
    }
    const engine = this.#engines[seat];
    if (!Number.isSafeInteger(maxHashMiB) || maxHashMiB < 1) {
      this.#fail(tr({ ja: `${seat}のメモリ上限が不正です。`, en: `Invalid memory limit for ${seat}.` }));
      return;
    }
    if (!Number.isSafeInteger(maxThreads) || maxThreads < 1) {
      this.#fail(tr({ ja: `${seat}のスレッド上限が不正です。`, en: `Invalid thread limit for ${seat}.` }));
      return;
    }
    engine.maxHashMiB = maxHashMiB;
    engine.maxThreads = maxThreads;
    engine.initialRules = initialRules;
    this.#phase = "handshake";
    this.#observer.send(seat, "usi");
    this.#emit();
  }

  startGame(settings: GameSettings, expectedStartBoard: string): void {
    if (!this.#engineUsable) throw new Error(engineUnavailable());
    if (!this.#canStart()) {
      throw new Error(tr({ ja: "エンジンの初期化が完了していません。", en: "The engine has not finished initializing." }));
    }
    const seat = this.#engineSeat;
    const seatSettings = settings.seats[seat];
    if (seatSettings.kind !== "engine" || settings.seats[opposite(seat)].kind !== "human") {
      throw new Error(tr({
        ja: "対局設定の座席が現在の割り当てと一致しません。",
        en: "The seats in the game settings do not match the current assignment.",
      }));
    }
    const errors = validateGameSettings(settings, {
      [seat]: effectiveSeatLimits(this.#engines[seat]),
    });
    if (errors.length > 0) {
      throw new Error(errors.map((error) => error.message).join(" "));
    }

    const ruleSet = formatRulesExpression(parseCanonicalRules(settings.ruleSet));
    this.#pendingAnalysis = undefined;
    this.#appliedAnalysisConfig = undefined;
    this.#lastTerminal = undefined;
    this.#stopAnalysisWork();
    this.#clearDeadline();
    this.#settings = { ...settings, ruleSet };
    this.#firstSeat = undefined;
    this.#expectedStartBoard = expectedStartBoard;
    this.#moves = [];
    this.#searches = [];
    this.#boardSnapshots = [];
    this.#currentBoard = undefined;
    this.#activeSeat = undefined;
    this.#legalMoves = undefined;
    this.#latestSearch = createSearchDisplay();
    this.#clearPonder();
    this.#outcome = undefined;
    this.#terminationReason = undefined;
    this.#clock =
      settings.timeControl.kind === "clock"
        ? {
            byoyomiMs: settings.timeControl.byoyomiMs,
            mainMs: {
              black: settings.timeControl.mainTimeMs,
              white: settings.timeControl.mainTimeMs,
            },
          }
        : undefined;
    this.#phase = "awaiting-analysis-drain";
    this.#emitAnalysis({ active: false, run: { kind: "idle" } });
    if (this.#readyQueue.length === 0) this.#prepareGame();
    this.#emit();
  }

  #prepareGame(): void {
    const seat = this.#engineSeat;
    const settings = this.#settings;
    const seatSettings = settings?.seats[seat];
    if (settings === undefined || seatSettings?.kind !== "engine") {
      throw new Error("Engine settings are missing for the requested game.");
    }
    this.#phase = "awaiting-ready";
    if (this.#declaresOption(seat, "USI_Variant")) {
      this.#observer.send(seat, "setoption name USI_Variant value chushogi");
    }
    this.#observer.send(seat, `setoption name RuleSet value ${settings.ruleSet}`);
    for (const option of LIMITED_SPIN_OPTIONS) {
      const value = seatSettings[option.field];
      if (value !== undefined && this.#declaresOption(seat, option.name)) {
        this.#observer.send(seat, `setoption name ${option.name} value ${value}`);
      }
    }
    this.#sendIsReady({ kind: "game-ready" });
  }

  receive(seat: Seat, line: string): void {
    if (!this.#engineUsable) return;
    if (seat !== this.#engineSeat) {
      this.#fail(tr({
        ja: `${seat}から未割り当てのエンジン応答を受信しました。`,
        en: `Received an engine response from the unassigned seat ${seat}.`,
      }));
      return;
    }
    const barrier = this.#readyQueue[0];
    if (barrier !== undefined && barrier.kind !== "game-ready") {
      this.#receiveAnalysisBarrier(barrier, line);
      return;
    }
    if (this.#analysisWork !== undefined) {
      this.#receiveAnalysis(this.#analysisWork, line);
      return;
    }
    if (this.#phase === "idle" || this.#phase === "stopped" || this.#phase === "finished") {
      return;
    }
    if (line.length === 0 || line.includes("\r") || line.includes("\n")) {
      this.#fail(tr({
        ja: `${seat}から不正なエンジン行を受信しました。`,
        en: `Received an invalid engine line from ${seat}.`,
      }));
      return;
    }
    if (line.startsWith("info string error:")) {
      if (this.#phase === "awaiting-start-state") {
        this.#rejectStart(seat, line);
      } else {
        this.#fail(`${seat}: ${line}`);
      }
      return;
    }

    if (this.#ponder !== undefined) {
      this.#receivePonder(seat, line, this.#ponder);
      return;
    }

    switch (this.#phase) {
      case "handshake":
        this.#receiveHandshake(seat, line);
        break;
      case "awaiting-ready":
        this.#receiveReady(seat, line);
        break;
      case "awaiting-start-state":
        this.#receiveStartState(seat, line);
        break;
      case "awaiting-turn-state":
        this.#receiveTurnState(seat, line);
        break;
      case "awaiting-moves":
        this.#receiveMoves(seat, line);
        break;
      case "awaiting-ponder-state":
        this.#receivePonderState(seat, line);
        break;
      case "awaiting-ponder-moves":
        this.#receivePonderMoves(seat, line);
        break;
      case "awaiting-ponder-stop":
        this.#fail(tr({
          ja: `${seat}から先読み停止中に予期しない行を受信しました: ${line}`,
          en: `Unexpected line from ${seat} while stopping pondering: ${line}`,
        }));
        break;
      case "searching":
        this.#receiveSearch(seat, line);
        break;
      case "awaiting-human-move":
      case "awaiting-analysis-drain":
      case "ready":
      case "starting":
      case "playing":
        this.#fail(tr({
          ja: `${seat}から予期しないUSI行を受信しました: ${line}`,
          en: `Unexpected USI line from ${seat}: ${line}`,
        }));
        break;
      default:
        assertNever(this.#phase);
    }
  }

  #rejectStart(seat: Seat, reason: string): void {
    const message = tr({
      ja: `開始局面が拒否されました: ${seat}: ${reason}`,
      en: `Start position rejected by ${seat}: ${reason}`,
    });
    this.#observer.diagnostic(message);
    this.#clearPonder();
    this.#sendGameover("gameover");
    this.#clearDeadline();
    if (this.#clock !== undefined) {
      this.#clock.running = undefined;
    }
    this.#phase = "finished";
    this.#activeSeat = undefined;
    this.#legalMoves = undefined;
    this.#outcome = { kind: "cancelled", reason: message };
    this.#terminationReason = message;
    this.#emit();
  }

  submitHumanMove(move: string): void {
    if (
      this.#phase !== "awaiting-human-move" ||
      this.#legalMoves === undefined ||
      !this.#legalMoves.has(move)
    ) {
      throw new Error(tr({
        ja: "現在の局面で受理できる人間の着手ではありません。",
        en: "The human player cannot make that move in the current position.",
      }));
    }
    const humanSeat = this.#activeSeat;
    if (humanSeat === undefined || humanSeat === this.#engineSeat) {
      throw new Error(tr({ ja: "人間の手番がありません。", en: "It is not the human player's turn." }));
    }
    if (this.#stopClock(humanSeat)) {
      return;
    }
    this.#moves.push(move);
    this.#searches.push(createSearchDisplay());
    this.#legalMoves = undefined;
    this.#beginTurn();
    this.#emit();
  }

  resign(): void {
    if (
      this.#phase !== "awaiting-turn-state" &&
      this.#phase !== "awaiting-moves" &&
      this.#phase !== "awaiting-ponder-state" &&
      this.#phase !== "awaiting-ponder-moves" &&
      this.#phase !== "awaiting-ponder-stop" &&
      this.#phase !== "searching" &&
      this.#phase !== "awaiting-human-move"
    ) {
      throw new Error(tr({ ja: "対局中でないため投了できません。", en: "You cannot resign when no game is in progress." }));
    }
    this.#resignBy(opposite(this.#engineSeat));
  }

  engineFailed(reason: string): void {
    this.#fail(reason);
  }

  startAnalysis(request: AnalysisRequest): void {
    if (!this.#engineUsable || !this.#engines[this.#engineSeat].handshakeComplete) {
      this.#emitAnalysis({ active: false, run: { kind: "error", message: engineUnavailable() } });
      return;
    }
    if (this.#phase !== "finished") {
      this.#emitAnalysis({
        active: false,
        run: {
          kind: "error",
          message: tr({
            ja: "局面解析は対局終了後に利用できます。",
            en: "Position analysis is available after the game.",
          }),
        },
      });
      return;
    }
    const { target } = request;
    let config: AnalysisConfig;
    let position: string;
    try {
      const ruleSet = formatRulesExpression(parseCanonicalRules(request.ruleSet));
      const limits = effectiveSeatLimits(this.#engines[this.#engineSeat]);
      const usiHash = this.#declaresOption(this.#engineSeat, USI_HASH.name) ? request.usiHash : undefined;
      if (usiHash !== undefined &&
          (limits.usiHash === undefined || !Number.isSafeInteger(usiHash) || usiHash < 1 || usiHash > limits.usiHash)) {
        throw new Error(tr({
          ja: `USI_Hash は 1〜${limits.usiHash} MiB の整数で指定してください。`,
          en: `USI_Hash must be an integer from 1 to ${limits.usiHash} MiB.`,
        }));
      }
      const { multiPv } = request;
      const max = effectiveAnalysisMultiPvMax(limits.multiPv);
      if (!Number.isSafeInteger(multiPv) || multiPv < 1 || multiPv > max) {
        throw new Error(tr({
          ja: `MultiPV は 1〜${max} の整数で指定してください。`,
          en: `MultiPV must be an integer from 1 to ${max}.`,
        }));
      }
      config = { ruleSet, usiHash, multiPv };
      position = formatPositionCommand({ baseSfen: target.baseSfen, moves: [] }, target.moves);
    } catch (error: unknown) {
      this.#pendingAnalysis = undefined;
      this.#stopAnalysisWork();
      this.#emitAnalysis({ active: true, target, run: {
        kind: "error", message: error instanceof Error ? error.message : String(error),
      } });
      return;
    }

    const active = this.#pendingAnalysis ?? this.#analysisWork?.request;
    if (
      this.#analysisSnapshot.active &&
      active !== undefined &&
      sameAnalysisRequest(active, config, position, target) &&
      (this.#pendingAnalysis !== undefined || this.#readyQueue.length === 0)
    ) {
      return;
    }

    const pending = { id: ++this.#analysisRequestId, config, target, position };
    this.#pendingAnalysis = pending;
    this.#stopAnalysisWork();
    if (this.#showCachedTerminal(pending)) return;
    this.#emitAnalysis({ active: true, target, run: { kind: "preparing" } });
    if (this.#readyQueue.length === 0) this.#beginPendingAnalysis();
  }

  stopAnalysis(): void {
    this.#pendingAnalysis = undefined;
    this.#stopAnalysisWork();
    this.#emitAnalysis({ active: false, run: { kind: "idle" } });
  }

  #canStart(): boolean {
    return this.#engineUsable && this.#engines[this.#engineSeat].handshakeComplete &&
      (this.#phase === "ready" || this.#phase === "finished");
  }

  #stopAnalysisWork(): void {
    this.#activeAnalysisRequestId = undefined;
    if (this.#analysisWork === undefined) return;
    this.#analysisWork = undefined;
    this.#sendGameover("gameover");
  }

  #showCachedTerminal(request: PendingAnalysis): boolean {
    if (this.#lastTerminal?.key !== analysisKey(request) ||
        !sameAnalysisConfig(this.#appliedAnalysisConfig, request.config)) return false;
    this.#pendingAnalysis = undefined;
    this.#emitAnalysis({ active: true, target: request.target, run: {
      kind: "terminal", reason: this.#lastTerminal.reason,
    } });
    return true;
  }

  #beginPendingAnalysis(): void {
    const request = this.#pendingAnalysis;
    if (request === undefined || this.#showCachedTerminal(request)) return;
    const { config } = request;
    const seat = this.#engineSeat;
    if (sameAnalysisConfig(this.#appliedAnalysisConfig, config)) {
      this.#pendingAnalysis = undefined;
      this.#activeAnalysisRequestId = request.id;
      this.#analysisWork = { kind: "checking-state", request };
      this.#observer.send(seat, request.position);
      this.#observer.send(seat, "state");
      return;
    }
    this.#appliedAnalysisConfig = undefined;
    if (this.#declaresOption(seat, "USI_Variant")) {
      this.#observer.send(seat, "setoption name USI_Variant value chushogi");
    }
    this.#observer.send(seat, `setoption name RuleSet value ${config.ruleSet}`);
    if (config.usiHash !== undefined) {
      this.#observer.send(seat, `setoption name USI_Hash value ${config.usiHash}`);
    }
    this.#observer.send(seat, `setoption name MultiPV value ${config.multiPv}`);
    this.#sendIsReady({ kind: "analysis-configure", requestId: request.id, config, failed: false });
  }

  #receiveAnalysisBarrier(barrier: Exclude<ReadyBarrier, { kind: "game-ready" }>, line: string): void {
    if (line !== "readyok") {
      if (barrier.kind === "analysis-configure" && line.startsWith("info string error:")) {
        barrier.failed = true;
        const pending = this.#pendingAnalysis;
        if (pending?.id === barrier.requestId) {
          this.#pendingAnalysis = undefined;
          this.#emitAnalysis({ active: true, target: pending.target, run: { kind: "error", message: line } });
        }
      }
      return;
    }
    this.#readyQueue.shift();
    if (this.#readyQueue.length > 0) return;
    if (this.#phase === "awaiting-analysis-drain") {
      this.#prepareGame();
      return;
    }
    if (this.#phase !== "finished") return;
    if (barrier.kind === "analysis-configure" && !barrier.failed && this.#pendingAnalysis !== undefined) {
      // A newer target can use the settings acknowledged by this barrier.
      this.#appliedAnalysisConfig = barrier.config;
    }
    this.#beginPendingAnalysis();
  }

  #receiveAnalysis(work: AnalysisWork, line: string): void {
    const { request } = work;
    if (request.id !== this.#activeAnalysisRequestId) return;
    const { target } = request;
    if (line.startsWith("info string error:")) {
      this.#rejectAnalysis(target, line);
      return;
    }
    if (line.startsWith("info string ")) return;
    if (work.kind === "checking-state") {
      const state = parseState(line);
      if (state?.rules !== request.config.ruleSet || state.board !== target.expectedBoard || state.side !== target.sideToMove) {
        this.#rejectAnalysis(target, tr({
          ja: `エンジンの局面応答が解析対象と一致しません: ${line}`,
          en: `The engine's state does not match the analysis target: ${line}`,
        }));
        return;
      }
      if (state.status.kind !== "ongoing") {
        const { reason } = state.status;
        this.#lastTerminal = { key: analysisKey(request), reason };
        this.#stopAnalysisWork();
        this.#emitAnalysis({ active: true, target, run: { kind: "terminal", reason } });
        return;
      }
      const search = createAnalysisSearchState();
      this.#analysisWork = { kind: "searching", request, search };
      this.#observer.send(this.#engineSeat, "go infinite");
      this.#emitAnalysis({ active: true, target, run: { kind: "running", search } });
      return;
    }
    const update = line.startsWith("info ") ? parseSearchInfo(line) : undefined;
    if (update === undefined) {
      this.#fail(tr({
        ja: `解析中に不正なエンジン応答を受信しました: ${line}`,
        en: `Invalid engine response during analysis: ${line}`,
      }));
    } else if (Object.keys(update).length > 0) {
      work.search = updateAnalysisSearch(work.search, update, request.config.multiPv);
      this.#emitAnalysis({ active: true, target, run: { kind: "running", search: work.search } });
    }
  }

  #rejectAnalysis(target: AnalysisTarget, message: string): void {
    this.#stopAnalysisWork();
    this.#emitAnalysis({ active: true, target, run: { kind: "error", message } });
  }

  #emitAnalysis(snapshot: AnalysisSnapshot): void {
    this.#analysisSnapshot = snapshot;
    this.#observer.analysisChanged?.(snapshot);
  }

  #receiveHandshake(seat: Seat, line: string): void {
    const engine = this.#engines[seat];
    if (line.startsWith("id name ")) {
      const name = line.slice("id name ".length);
      if (name.length === 0) {
        this.#fail(tr({ ja: `${seat}のエンジン名が空です。`, en: `The id name from ${seat} is empty.` }));
        return;
      }
      engine.name = name;
      return;
    }
    if (line.startsWith("id author ")) {
      if (line.length === "id author ".length) {
        this.#fail(tr({ ja: `${seat}のauthorが空です。`, en: `The author field from ${seat} is empty.` }));
      }
      return;
    }
    if (line.startsWith("option ")) {
      const option = parseOption(line);
      if (option === undefined) {
        this.#fail(tr({
          ja: `${seat}のoption宣言が不正です: ${line}`,
          en: `Invalid option declaration from ${seat}: ${line}`,
        }));
        return;
      }
      engine.options.push(option);
      return;
    }
    if (line === "usiok") {
      if (engine.name === undefined) {
        this.#fail(tr({
          ja: `${seat}がid nameを返さずにusiokを返しました。`,
          en: `${seat} returned usiok without first sending id name.`,
        }));
        return;
      }
      engine.handshakeComplete = true;
      this.#phase = "ready";
      this.#emit();
      return;
    }
    this.#fail(tr({
      ja: `${seat}のUSI初期化応答が不正です: ${line}`,
      en: `Invalid USI initialization response from ${seat}: ${line}`,
    }));
  }

  #receiveReady(seat: Seat, line: string): void {
    if (line.startsWith("info string ")) return;
    if (line !== "readyok") {
      this.#fail(tr({ ja: `${seat}の準備応答が不正です: ${line}`, en: `Expected readyok from ${seat}, got: ${line}` }));
      return;
    }
    this.#readyQueue.shift();
    const position = this.#positionCommand([]);
    this.#phase = "awaiting-start-state";
    this.#observer.send(seat, "usinewgame");
    this.#observer.send(seat, position);
    this.#observer.send(seat, "state");
    this.#emit();
  }

  #receiveStartState(seat: Seat, line: string): void {
    const state = parseState(line);
    if (state === undefined) {
      this.#fail(tr({ ja: `${seat}のstate応答が不正です: ${line}`, en: `Invalid state response from ${seat}: ${line}` }));
      return;
    }
    const status = state.status;
    if (status.kind !== "ongoing") {
      this.#rejectStart(
        seat,
        status.kind === "win" ? `win ${status.winner} ${status.reason}` : `draw ${status.reason}`,
      );
      return;
    }
    if (state.board !== this.#expectedStartBoard) {
      this.#rejectStart(seat, tr({
        ja: `開始局面の盤面がエンジンの盤面と一致しません: ${state.board}`,
        en: `The engine's board does not match the start position: ${state.board}`,
      }));
      return;
    }
    this.#firstSeat = state.side;
    this.#beginTurn();
    this.#emit();
  }

  #positionCommand(moves: readonly string[]): string {
    const settings = this.#settings;
    if (settings === undefined) {
      throw new Error(tr({ ja: "game settings are missing during play", en: "Game settings are missing during play." }));
    }
    return formatPositionCommand(settings.startPosition, moves);
  }

  #beginTurn(): void {
    const firstSeat = this.#firstSeat;
    if (firstSeat === undefined) {
      throw new Error(tr({ ja: "開始局面の手番が未確定です。", en: "The side to move in the start position is not yet known." }));
    }
    this.#activeSeat = this.#moves.length % 2 === 0 ? firstSeat : opposite(firstSeat);
    const ponder = this.#activeSeat === this.#engineSeat ? this.#ponder : undefined;
    if (ponder !== undefined) {
      if (ponder.move !== this.#moves.at(-1)) {
        this.#phase = "awaiting-ponder-stop";
        this.#observer.send(this.#activeSeat, "stop");
        return;
      }
      this.#applyTurnState(ponder.state);
      return;
    }
    this.#observer.send(this.#engineSeat, this.#positionCommand(this.#moves));
    this.#phase = "awaiting-turn-state";
    this.#observer.send(this.#engineSeat, "state");
  }

  #receiveTurnState(seat: Seat, line: string): void {
    const state = parseState(line);
    if (state === undefined) {
      this.#fail(tr({ ja: `${seat}のstate応答が不正です: ${line}`, en: `Invalid state response from ${seat}: ${line}` }));
      return;
    }
    this.#applyTurnState(state);
  }

  #applyTurnState(state: ParsedState): void {
    this.#phase = "awaiting-turn-state";
    if (state.side !== this.#activeSeat) {
      this.#fail(tr({
        ja: `stateの手番が棋譜と一致しません: 期待=${this.#activeSeat}, 実際=${state.side}`,
        en: `The side to move in state does not match the game record: expected ${this.#activeSeat}, got ${state.side}`,
      }));
      return;
    }

    this.#currentBoard = state.board;
    if (this.#moves.length > 0) {
      if (this.#boardSnapshots.length === this.#moves.length - 1) {
        this.#boardSnapshots.push(state.board);
      } else if (this.#boardSnapshots.length !== this.#moves.length) {
        this.#fail(tr({
          ja: "棋譜と盤面スナップショットの数が一致しません。",
          en: "The board snapshot count does not match the game record.",
        }));
        return;
      }
    }
    this.#emit();

    if (state.status.kind !== "ongoing") {
      this.#finishFromState(state.status);
      return;
    }
    this.#phase = "awaiting-moves";
    if (this.#ponder !== undefined) this.#useLegalMoves(this.#ponder.legalMoves);
    else this.#observer.send(this.#engineSeat, "moves");
  }

  #receiveMoves(seat: Seat, line: string): void {
    const moves = parseMoves(line);
    if (moves === undefined) {
      this.#fail(tr({ ja: `${seat}のmoves応答が不正です: ${line}`, en: `Invalid moves response from ${seat}: ${line}` }));
      return;
    }
    this.#useLegalMoves(moves);
  }

  #useLegalMoves(moves: readonly string[]): void {
    this.#legalMoves = new Set(moves);
    const pending = this.#pendingPonder;
    if (pending !== undefined) {
      if (!this.#legalMoves.has(pending.move)) {
        this.#observer.diagnostic(tr({
          ja: `ponder ${pending.move}は合法手に含まれないため先読みを省略します。`,
          en: `Skipping pondering because ponder ${pending.move} is not a legal move.`,
        }));
        this.#pendingPonder = undefined;
        this.#startTurn();
        return;
      }
      this.#phase = "awaiting-ponder-state";
      this.#observer.send(this.#engineSeat, this.#positionCommand([...this.#moves, pending.move]));
      this.#observer.send(this.#engineSeat, "state");
      return;
    }
    this.#startTurn();
  }

  #startTurn(): void {
    const activeSeat = this.#activeSeat;
    if (activeSeat === undefined) {
      throw new Error(tr({ ja: "active seat is missing during play", en: "The side to move is missing during play." }));
    }
    if (activeSeat !== this.#engineSeat) {
      this.#phase = "awaiting-human-move";
      this.#startClock(activeSeat);
      this.#emit();
      return;
    }
    this.#phase = "searching";
    const settings = this.#settings;
    if (settings === undefined) {
      throw new Error(tr({ ja: "game settings are missing during play", en: "Game settings are missing during play." }));
    }
    const ponder = this.#ponder;
    this.#latestSearch = ponder?.search ?? createSearchDisplay();
    if (ponder !== undefined) {
      this.#ponder = undefined;
      this.#observer.send(activeSeat, "ponderhit");
    } else {
      this.#observer.send(
        activeSeat,
        formatGoCommand(settings.timeControl, activeSeat, this.#clock?.mainMs),
      );
    }
    this.#startClock(activeSeat);
    this.#emit();
  }

  #receiveSearch(seat: Seat, line: string): void {
    if (seat !== this.#activeSeat) {
      this.#fail(tr({
        ja: `${seat}から手番側でない探索応答を受信しました。`,
        en: `Received a search response from ${seat}, which is not the side to move.`,
      }));
      return;
    }
    if (line.startsWith("info ")) {
      const update = parseSearchInfo(line);
      if (update === undefined) {
        this.#fail(tr({ ja: `${seat}のinfo応答が不正です: ${line}`, en: `Invalid info response from ${seat}: ${line}` }));
      } else if (Object.keys(update).length > 0) {
        this.#latestSearch = updateSearchDisplay(this.#latestSearch, update);
        this.#observer.searchInfo(seat, update);
      }
      return;
    }

    const response = parseBestmove(line);
    if (response === undefined) {
      this.#fail(tr({ ja: `${seat}のbestmove応答が不正です: ${line}`, en: `Invalid bestmove response from ${seat}: ${line}` }));
      return;
    }
    const { move: bestmove, ponder } = response;
    if (this.#stopClock(seat)) {
      return;
    }
    if (bestmove === "resign") {
      this.#resignBy(seat);
      return;
    }
    if (bestmove === "win") {
      this.#fail(tr({
        ja: "bestmove winは対応する勝ち宣言規則がないため受理できません。",
        en: "Cannot accept bestmove win because no rule allows this win declaration.",
      }));
      return;
    }
    const seatSettings = this.#settings?.seats[seat];
    if (ponder !== undefined && seatSettings?.kind === "engine" && seatSettings.ponder === true) {
      this.#pendingPonder = { move: ponder };
    }
    this.#acceptBestmove(bestmove);
  }

  #receivePonderState(seat: Seat, line: string): void {
    const pending = this.#pendingPonder;
    const state = parseState(line);
    if (pending === undefined || state === undefined || state.side !== seat) {
      this.#fail(tr({
        ja: `${seat}の先読み局面のstate応答が不正です: ${line}`,
        en: `Invalid state response from ${seat} for the pondering position: ${line}`,
      }));
      return;
    }
    if (state.status.kind !== "ongoing") {
      // A terminal position puts minase into Finished; gameover permits the
      // next real position to be set without changing the GUI's game result.
      this.#observer.send(seat, "gameover");
      this.#pendingPonder = undefined;
      this.#startTurn();
      return;
    }
    pending.state = state;
    this.#phase = "awaiting-ponder-moves";
    this.#observer.send(seat, "moves");
  }

  #receivePonderMoves(seat: Seat, line: string): void {
    const pending = this.#pendingPonder;
    const moves = parseMoves(line);
    if (pending?.state === undefined || moves === undefined) {
      this.#fail(tr({
        ja: `${seat}の先読み局面のmoves応答が不正です: ${line}`,
        en: `Invalid moves response from ${seat} for the pondering position: ${line}`,
      }));
      return;
    }
    const settings = this.#settings;
    if (settings === undefined) throw new Error(tr({
      ja: "game settings are missing during ponder",
      en: "Game settings are missing during pondering.",
    }));
    this.#ponder = {
      move: pending.move,
      state: pending.state,
      legalMoves: moves,
      search: createSearchDisplay(),
    };
    this.#pendingPonder = undefined;
    const go = formatGoCommand(settings.timeControl, seat, this.#clock?.mainMs);
    this.#observer.send(seat, `go ponder ${go.slice("go ".length)}`);
    this.#startTurn();
  }

  #receivePonder(seat: Seat, line: string, ponder: PonderSearch): void {
    if (line.startsWith("info ")) {
      const update = parseSearchInfo(line);
      if (update === undefined) {
        this.#fail(tr({
          ja: `${seat}の先読みinfo応答が不正です: ${line}`,
          en: `Invalid info response from ${seat} while pondering: ${line}`,
        }));
      } else if (this.#phase !== "awaiting-ponder-stop" && Object.keys(update).length > 0) {
        ponder.search = updateSearchDisplay(ponder.search, update);
        this.#observer.searchInfo(seat, update);
      }
      return;
    }
    if (this.#phase === "awaiting-ponder-stop" && seat === this.#activeSeat && parseBestmove(line) !== undefined) {
      this.#ponder = undefined;
      this.#beginTurn();
      this.#emit();
      return;
    }
    this.#fail(tr({
      ja: `${seat}の先読み応答が不正です: ${line}`,
      en: `Invalid pondering response from ${seat}: ${line}`,
    }));
  }

  #clearPonder(): void {
    this.#pendingPonder = undefined;
    this.#ponder = undefined;
  }

  #sendGameover(line: string): void {
    this.#observer.send(this.#engineSeat, line);
    this.#sendIsReady({ kind: "drain" });
  }

  #sendIsReady(barrier: ReadyBarrier): void {
    this.#readyQueue.push(barrier);
    this.#observer.send(this.#engineSeat, "isready");
  }

  #acceptBestmove(bestmove: string): void {
    if (this.#legalMoves === undefined || !this.#legalMoves.has(bestmove)) {
      this.#fail(tr({
        ja: `bestmove ${bestmove}は直前のmoves応答に含まれていません。`,
        en: `bestmove ${bestmove} was not in the previous moves response.`,
      }));
      return;
    }
    this.#moves.push(bestmove);
    this.#searches.push(this.#latestSearch);
    this.#legalMoves = undefined;
    this.#beginTurn();
    this.#emit();
  }

  #finishFromState(status: Exclude<ParsedState["status"], { kind: "ongoing" }>): void {
    if (status.kind === "win") {
      this.#finishWithGameover({
        kind: "win",
        winner: status.winner,
        reason: status.reason,
      });
    } else {
      this.#finishWithGameover({ kind: "draw", reason: status.reason });
    }
  }

  #resignBy(seat: Seat): void {
    this.#finishWithGameover({
      kind: "win",
      winner: opposite(seat),
      reason: tr({ ja: `${seatName(seat)}の投了`, en: `${seatName(seat)} resigned` }),
    });
  }

  #finishWithGameover(outcome: Exclude<GameOutcome, { kind: "cancelled" }>): void {
    this.#clearPonder();
    this.#clearDeadline();
    if (this.#clock !== undefined) {
      this.#clock.running = undefined;
    }
    this.#sendGameover(outcome.kind === "draw"
      ? "gameover draw"
      : `gameover ${outcome.winner === this.#engineSeat ? "win" : "lose"}`);
    this.#phase = "finished";
    this.#activeSeat = undefined;
    this.#legalMoves = undefined;
    this.#outcome = outcome;
    this.#terminationReason = outcome.reason;
    this.#emit();
  }

  #declaresOption(seat: Seat, name: string): boolean {
    return this.#engines[seat].options.some(
      (option) => option.name.toLowerCase() === name.toLowerCase(),
    );
  }

  #fail(reason: string): void {
    if (!this.#engineUsable) return;
    this.#engineUsable = false;
    this.#readyQueue.length = 0;
    this.#pendingAnalysis = undefined;
    this.#activeAnalysisRequestId = undefined;
    this.#analysisWork = undefined;
    if (this.#analysisSnapshot.active) {
      this.#emitAnalysis({ ...this.#analysisSnapshot, active: false, run: { kind: "error", message: reason } });
    }
    this.#observer.diagnostic(reason);
    if (this.#phase === "finished") {
      this.#emit(reason);
      return;
    }
    this.#clearPonder();
    this.#clearDeadline();
    if (this.#clock !== undefined) {
      this.#clock.running = undefined;
    }
    this.#phase = "stopped";
    this.#activeSeat = undefined;
    this.#legalMoves = undefined;
    this.#terminationReason = reason;
    this.#emit(reason);
  }

  #startClock(seat: Seat): void {
    const clock = this.#clock;
    if (clock === undefined) {
      return;
    }
    this.#clearDeadline();
    clock.running = { seat, startedAt: this.#now() };
    this.#deadlineTimer = setTimeout(
      () => this.#expireClock(seat),
      clock.mainMs[seat] + clock.byoyomiMs,
    );
  }

  #stopClock(seat: Seat): boolean {
    const clock = this.#clock;
    if (clock === undefined) {
      return false;
    }
    const running = clock.running;
    if (running === undefined || running.seat !== seat) {
      throw new Error(tr({ ja: `${seat}の時計が動作していません。`, en: `The clock for ${seat} is not running.` }));
    }
    const elapsed = this.#now() - running.startedAt;
    if (elapsed >= clock.mainMs[seat] + clock.byoyomiMs) {
      this.#expireClock(seat);
      return true;
    }
    clock.mainMs[seat] = Math.max(0, clock.mainMs[seat] - elapsed);
    clock.running = undefined;
    this.#clearDeadline();
    return false;
  }

  #expireClock(seat: Seat): void {
    if (
      this.#clock === undefined ||
      (this.#phase !== "searching" &&
        this.#phase !== "awaiting-human-move")
    ) {
      return;
    }
    this.#clock.mainMs[seat] = 0;
    this.#clock.running = undefined;
    this.#clearDeadline();
    this.#finishWithGameover({
      kind: "win",
      winner: opposite(seat),
      reason: tr({ ja: `${seatName(seat)}の時間切れ`, en: `${seatName(seat)} ran out of time` }),
    });
  }

  #clearDeadline(): void {
    if (this.#deadlineTimer !== undefined) {
      clearTimeout(this.#deadlineTimer);
      this.#deadlineTimer = undefined;
    }
  }

  #emit(engineError?: string): void {
    this.#observer.changed(this.snapshot, engineError);
  }
}

function copyEngineMetadata(metadata: MutableEngineMetadata): EngineMetadata {
  return {
    ...(metadata.maxHashMiB === undefined ? {} : { maxHashMiB: metadata.maxHashMiB }),
    ...(metadata.maxThreads === undefined ? {} : { maxThreads: metadata.maxThreads }),
    ...(metadata.initialRules === undefined ? {} : { initialRules: metadata.initialRules }),
    ...(metadata.name === undefined ? {} : { name: metadata.name }),
    options: [...metadata.options],
    handshakeComplete: metadata.handshakeComplete,
  };
}

function engineUnavailable(): string {
  return tr({ ja: "現在エンジンを利用できません。", en: "The engine is currently unavailable." });
}

function sameAnalysisConfig(applied: AnalysisConfig | undefined, requested: AnalysisConfig): boolean {
  return applied?.ruleSet === requested.ruleSet &&
    applied.usiHash === requested.usiHash && applied.multiPv === requested.multiPv;
}

function sameAnalysisRequest(
  existing: PendingAnalysis,
  config: AnalysisConfig,
  position: string,
  target: AnalysisTarget,
): boolean {
  return sameAnalysisConfig(existing.config, config) &&
    existing.position === position &&
    existing.target.expectedBoard === target.expectedBoard &&
    existing.target.sideToMove === target.sideToMove &&
    existing.target.playedMove === target.playedMove &&
    existing.target.canonicalPlayedMove === target.canonicalPlayedMove;
}

function analysisKey({ config, position, target }: PendingAnalysis): string {
  return JSON.stringify([config.ruleSet, config.usiHash, config.multiPv, position, target.expectedBoard, target.sideToMove]);
}

function parseOption(line: string): EngineOption | undefined {
  const match = /^option name (.+) type (check|spin|combo|button|string)(?: (.*))?$/.exec(
    line,
  );
  if (match === null) {
    return undefined;
  }
  const name = match[1];
  const type = match[2];
  if (name === undefined || type === undefined) {
    return undefined;
  }
  const tail = match[3];
  const defaultMatch = tail === undefined ? null : /(?:^| )default (.+?)(?= (?:min|max|var) |$)/.exec(tail);
  const defaultValue = defaultMatch?.[1];
  return {
    name,
    type,
    ...(defaultValue === undefined ? {} : { defaultValue }),
    declaration: line,
  };
}

function parseState(line: string): ParsedState | undefined {
  const match = /^state rules (\S+) board (\S+) ([bw]) status (.+)$/.exec(line);
  if (match === null) {
    return undefined;
  }
  const [, rules, boardPart, sideText, statusText] = match;
  if (
    rules === undefined ||
    boardPart === undefined ||
    boardPart.split("/").length !== 12 ||
    (sideText !== "b" && sideText !== "w") ||
    statusText === undefined
  ) {
    return undefined;
  }
  const side = sideText === "b" ? "black" : "white";
  const board = `${boardPart} ${sideText}`;
  if (statusText === "ongoing") {
    return { rules, board, side, status: { kind: "ongoing" } };
  }

  const win = /^win (black|white) (\S+)$/.exec(statusText);
  if (win !== null) {
    const winner = win[1];
    const reason = win[2];
    if (
      (winner !== "black" && winner !== "white") ||
      reason === undefined ||
      !WIN_REASONS.has(reason)
    ) {
      return undefined;
    }
    return { rules, board, side, status: { kind: "win", winner, reason } };
  }

  const draw = /^draw (\S+)$/.exec(statusText);
  const reason = draw?.[1];
  if (reason === undefined || !DRAW_REASONS.has(reason)) {
    return undefined;
  }
  return { rules, board, side, status: { kind: "draw", reason } };
}

function parseMoves(line: string): readonly string[] | undefined {
  const match = /^moves (\S+(?: \S+)*)$/.exec(line);
  return match?.[1]?.split(" ");
}

function parseBestmove(line: string): { move: string; ponder?: string } | undefined {
  const match = /^bestmove (\S+)(?: ponder (\S+))?$/.exec(line);
  const move = match?.[1];
  if (move === undefined) return undefined;
  const ponder = match?.[2];
  if (ponder === "resign" || ponder === "win" ||
      (ponder !== undefined && (move === "resign" || move === "win"))) return undefined;
  return { move, ...(ponder === undefined ? {} : { ponder }) };
}

function parseSearchInfo(line: string): SearchInfo | undefined {
  if (line.startsWith("info string ")) {
    return {};
  }
  const tokens = line.split(" ").slice(1);
  const update: {
    multipv?: number;
    depth?: number;
    score?: string;
    nodes?: number;
    nps?: number;
    pv?: string;
  } = {};

  for (let index = 0; index < tokens.length; index += 1) {
    const token = tokens[index];
    if (token === "pv") {
      const pv = tokens.slice(index + 1).join(" ");
      if (pv.length === 0) {
        return undefined;
      }
      update.pv = pv;
      break;
    }
    if (token === "score") {
      const kind = tokens[index + 1];
      const value = tokens[index + 2];
      if (
        (kind !== "cp" && kind !== "mate") ||
        value === undefined ||
        !(kind === "mate" ? /^[+-]?\d+$/ : /^-?\d+$/).test(value)
      ) {
        return undefined;
      }
      update.score = `${kind} ${value}`;
      index += 2;
      continue;
    }
    if (token === "depth" || token === "nodes" || token === "nps" || token === "multipv") {
      const value = tokens[index + 1];
      if (value === undefined || !/^\d+$/.test(value)) {
        return undefined;
      }
      const parsed = Number(value);
      if (!Number.isSafeInteger(parsed) || (token === "multipv" && parsed === 0)) {
        return undefined;
      }
      update[token] = parsed;
      index += 1;
    }
  }
  return update;
}

function publicPhase(phase: InternalPhase): GamePhase {
  switch (phase) {
    case "awaiting-analysis-drain":
    case "awaiting-ready":
    case "awaiting-start-state":
      return "starting";
    case "awaiting-turn-state":
    case "awaiting-moves":
    case "awaiting-ponder-state":
    case "awaiting-ponder-moves":
    case "awaiting-ponder-stop":
    case "awaiting-human-move":
    case "searching":
      return "playing";
    default:
      return phase;
  }
}

function publicTurnActivity(phase: InternalPhase): GameSnapshot["turnActivity"] {
  switch (phase) {
    case "awaiting-turn-state":
    case "awaiting-moves":
    case "awaiting-ponder-state":
    case "awaiting-ponder-moves":
    case "awaiting-ponder-stop":
      return "checking-position";
    case "awaiting-human-move":
    case "searching":
      return phase;
    default:
      return undefined;
  }
}

function opposite(seat: Seat): Seat {
  return seat === "black" ? "white" : "black";
}

function assertNever(value: never): never {
  throw new Error(tr({ ja: `unreachable phase: ${String(value)}`, en: `Unexpected game phase: ${String(value)}` }));
}
