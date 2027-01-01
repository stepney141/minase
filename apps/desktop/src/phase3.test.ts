import { afterEach, describe, expect, it, vi } from "vitest";

import { mountDesktopApp } from "./app";
import type {
  BootstrapDto,
  ControllerTransitionDto,
  DesktopBackend,
  DesktopSettingsDto,
  MateSearchOptionsDto,
  SessionSnapshotDto,
  WorkspaceMode,
} from "./types";

vi.mock("chart.js/auto", () => ({
  default: class {
    data = { datasets: [] };
    options = {};
    constructor(private readonly canvas: HTMLCanvasElement) {
      this.resize();
    }
    resize(): void {
      this.canvas.width = this.canvas.parentElement?.clientWidth ?? 0;
    }
    update(mode?: string): void {
      this.canvas.dataset.updatedMode = mode ?? "";
    }
  },
}));

const INITIAL_SFEN_5 =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -";
const SINGLE_KING_SFEN_5 = "12/12/12/5k6/12/12/5+R6/12/12/12/12/12 b - 1 -";
const SOLVED_MATE_SFEN_5 = "12/12/12/5+R6/12/12/12/12/12/12/12/12 w - 2 -";
const NOTE_STEP1_SFEN_5 = "12/12/12/5k6/5+R6/12/12/12/12/12/12/12 w - 2 -";
const NOTE_STEP2_SFEN_5 = "12/12/5k6/12/5+R6/12/12/12/12/12/12/12 b - 3 -";
const NOTE_STEP3_SFEN_5 = "12/12/5+R6/12/12/12/12/12/12/12/12/12 w - 4 -";
const JCSA_CANONICAL =
  "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";

function defaultSettings(): DesktopSettingsDto {
  const seat = {
    time_limit: { kind: "byoyomi" as const, main_time_ms: 600_000, byoyomi_seconds: 10 },
    threads: 2,
    usi_hash_mib: 256,
    multipv: 1,
  };
  return {
    window_width: 1240,
    window_height: 820,
    language: "ja",
    rules: JCSA_CANONICAL,
    sound_enabled: true,
    human_vs_ai: {
      human_side: "black",
      time_limit: seat.time_limit,
      ponder: false,
      engine_threads: 2,
      usi_hash_mib: 256,
      multipv: 1,
    },
    ai_vs_ai: { black: seat, white: seat },
  };
}

function makeSnapshot(overrides: Partial<SessionSnapshotDto> = {}): SessionSnapshotDto {
  return {
    revision: 1,
    mode: "free_play",
    diagram_kind: "standard_game",
    rules: JCSA_CANONICAL,
    initial_sfen: INITIAL_SFEN_5,
    current_sfen: INITIAL_SFEN_5,
    usi_position: `position sfen ${INITIAL_SFEN_5}`,
    current_node: 0,
    displayed_ply: 0,
    is_live: true,
    side_to_move: "black",
    legal_moves: ["7i7h"],
    entries: [],
    branches_at_current: [],
    is_dirty: false,
    file_path: null,
    search_black: { depth: null, score: null, nodes: null, nps: null, variations: [] },
    search_white: { depth: null, score: null, nodes: null, nps: null, variations: [] },
    clock: null,
    match_summary: { active: false, kind: null, human_side: null, result: null, termination: null, winner: null },
    analysis: { kind: "inactive" },
    mate: {
      state: "idle",
      options: { goal: "examine", check: "all_royals", cook_extra_plies: 0, limit_ms: 10_000 },
      tt_released: false,
    },
    ...overrides,
  };
}

function createPhase3Harness(initial: SessionSnapshotDto = makeSnapshot()) {
  let snapshot = initial;
  let rev = initial.revision ?? 1;
  const listeners = new Set<(t: ControllerTransitionDto) => void>();
  const calls: string[] = [];
  let lastMateOptions: MateSearchOptionsDto | undefined;

  const push = (next: Partial<SessionSnapshotDto>) => {
    rev += 1;
    snapshot = { ...snapshot, ...next, revision: rev };
    for (const fn of listeners) fn({ snapshot, sound: null });
    return snapshot;
  };

  const boot: BootstrapDto = {
    settings_status: { status: "ready", settings: defaultSettings() },
    snapshot,
  };

  const backend: DesktopBackend = {
    async bootstrap() {
      return { ...boot, snapshot };
    },
    async recoverCorruptedSettings() {
      return { ...boot, snapshot };
    },
    async exitApp() {},
    async updateSettings() {
      return snapshot;
    },
    async setLanguage() {
      return snapshot;
    },
    async setSoundEnabled() {
      return defaultSettings();
    },
    async setRules(rules) {
      return push({ rules });
    },
    async queryDestinations(boardSfen, square) {
      calls.push(`queryDestinations:${boardSfen}:${square}`);
      return [];
    },
    async previewPosition(base) {
      return { sfen: base, boards: [], canonical_moves: [] };
    },
    async applyEditorPosition(input, kind) {
      calls.push(`applyEditorPosition:${kind}`);
      return push({
        diagram_kind: kind,
        initial_sfen: input,
        current_sfen: input,
        mode: kind === "mate_problem" ? "mate" : "free_play",
      });
    },
    async importSfenOrUsi(input, kind) {
      calls.push(`importSfenOrUsi:${kind}:${input}`);
      const hasBlackKing = input.split(" ")[0]?.includes("K") ?? false;
      return push({
        diagram_kind: kind === "mate_problem" && !hasBlackKing ? "mate_problem" : "standard_game",
        initial_sfen: input,
        current_sfen: input,
      });
    },
    async exportCurrentSfen() {
      return snapshot.current_sfen;
    },
    async exportUsiPosition() {
      return snapshot.usi_position;
    },
    async newKifu() {
      return push(makeSnapshot());
    },
    async openKifuDialog() {
      return snapshot;
    },
    async saveKifuDialog() {
      return snapshot;
    },
    async switchMode(target: WorkspaceMode) {
      calls.push(`switchMode:${target}`);
      const hasBlackKing = snapshot.current_sfen.split(" ")[0]?.includes("K") ?? false;
      if (
        snapshot.diagram_kind === "mate_problem" &&
        !hasBlackKing &&
        (target === "analysis" || target === "human_vs_ai" || target === "ai_vs_ai" || target === "free_play")
      ) {
        throw { kind: "missing_side_royal", message: "Black has no royal piece" };
      }
      if (target === "analysis") {
        return push({
          mode: "analysis",
          diagram_kind: "standard_game",
          analysis: {
            kind: "running",
            multipv: 3,
            target_ply: snapshot.displayed_ply,
            side_to_move: snapshot.side_to_move,
            played_move: null,
            search: {
              depth: 10,
              score: "cp 42",
              nodes: 15_000,
              nps: 150_000,
              variations: [
                { rank: 1, score: "cp 42", pv: "7i7h 6d6e" },
                { rank: 2, score: "cp 18", pv: "2i2h 6d6e" },
              ],
            },
          },
        });
      }
      return push({
        mode: target,
        diagram_kind: hasBlackKing && target !== "mate" && target !== "editor_mate" ? "standard_game" : snapshot.diagram_kind,
        analysis: { kind: "inactive" },
      });
    },
    async navigate(action) {
      calls.push(`navigate:${action.kind}`);
      return snapshot;
    },
    async startHumanVsAi() {
      return push({ mode: "human_vs_ai" });
    },
    async startAiVsAi() {
      return push({ mode: "ai_vs_ai" });
    },
    async abortMatch() {
      return snapshot;
    },
    async resignHuman() {
      return { snapshot, sound: "game_end" };
    },
    async playMove(usi) {
      calls.push(`playMove:${usi}`);
      return { snapshot, sound: "move" };
    },
    async setAnalysisMultiPv(multipv) {
      calls.push(`setAnalysisMultiPv:${multipv}`);
      return push({
        analysis: {
          kind: "running",
          multipv,
          target_ply: snapshot.displayed_ply,
          side_to_move: snapshot.side_to_move,
          played_move: null,
          search: { depth: 8, score: "cp 30", nodes: 9000, nps: 90000, variations: [{ rank: 1, score: "cp 30", pv: "7i7h" }] },
        },
      });
    },
    async startMateSearch(options) {
      lastMateOptions = options;
      calls.push(`startMateSearch:${options.goal}:${options.check}:${options.cook_extra_plies}:${options.limit_ms}`);
      return push({
        mode: "mate",
        mate: { state: "running", options, visits: 65536, nps: 200000, time_ms: 320, tt_released: true },
      });
    },
    async stopMateSearch() {
      calls.push("stopMateSearch");
      return snapshot;
    },
    async subscribeError() {
      return () => {};
    },
    async subscribeCloseRequested() {
      return () => {};
    },
    async subscribeState(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };

  return { backend, calls, push, getLastMateOptions: () => lastMateOptions };
}

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

describe("Phase 3 unified Analysis and Mate Search UI", () => {
  it("transitions into Realtime Analysis, displays MultiPV variations, changes MultiPV, and shows terminal adjudication", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const { backend, calls, push } = createPhase3Harness();
    const app = await mountDesktopApp(root, backend, {
      reload: vi.fn(),
      readClipboard: async () => SINGLE_KING_SFEN_5,
      writeClipboard: async () => {},
    });

    const analysisTab = root.querySelector<HTMLButtonElement>('[data-mode-tab="analysis"]');
    expect(analysisTab).not.toBeNull();
    analysisTab!.click();
    await vi.waitFor(() => expect(calls).toContain("switchMode:analysis"));

    // Live MultiPV variations must be visible in the analysis view.
    await vi.waitFor(() => expect(root.textContent).toContain("7i7h 6d6e"));
    expect(root.textContent).toContain("2i2h 6d6e");

    // Changing analysis MultiPV dispatches `setAnalysisMultiPv(5)`.
    const mpvInput = root.querySelector<HTMLInputElement>("[data-analysis-multipv], #analysis-multipv");
    expect(mpvInput).not.toBeNull();
    mpvInput!.value = "5";
    mpvInput!.dispatchEvent(new Event("change"));
    await vi.waitFor(() => expect(calls).toContain("setAnalysisMultiPv:5"));

    // Navigating onto a terminal position renders terminal reason without crashing.
    push({ analysis: { kind: "terminal", reason: "royal_capture" } });
    await vi.waitFor(() => expect(root.textContent).toMatch(/終局|Terminal/));

    // Transition across all 4 workspace mode families: Analysis -> Mate -> Position Editor -> Free Play / Play, and paste a single-king SFEN directly in Mate mode!
    root.querySelector<HTMLButtonElement>('[data-mode-tab="mate"]')!.click();
    await vi.waitFor(() => expect(calls).toContain("switchMode:mate"));

    root.querySelector<HTMLButtonElement>('[data-mode-tab="editor_standard"]')!.click();
    await vi.waitFor(() => expect(calls).toContain("switchMode:editor_standard"));

    root.querySelector<HTMLButtonElement>('[data-mode-tab="human_vs_ai"]')!.click();
    await vi.waitFor(() => expect(calls).toContain("switchMode:human_vs_ai"));

    root.querySelector<HTMLButtonElement>('[data-mode-tab="mate"]')!.click();
    await vi.waitFor(() => expect(calls.filter((c) => c === "switchMode:mate").length).toBe(2));

    // Pasting a single-king diagram while in Mate mode (even though snapshot.diagram_kind started as standard_game) must import as mate_problem!
    root.querySelector<HTMLButtonElement>("[data-action-paste-position]")!.click();
    await vi.waitFor(() =>
      expect(calls).toContain(`importSfenOrUsi:mate_problem:${SINGLE_KING_SFEN_5}`),
    );

    app.destroy();
  });

  it("configures Mate Search options (goal, check rule, extra plies, infinite limit) and replays principal line & 8-kind notes with auto-playback", async () => {
    vi.useFakeTimers();
    const root = document.createElement("div");
    document.body.append(root);
    const { backend, calls, push, getLastMateOptions } = createPhase3Harness(
      makeSnapshot({
        mode: "mate",
        diagram_kind: "mate_problem",
        initial_sfen: SINGLE_KING_SFEN_5,
        current_sfen: SINGLE_KING_SFEN_5,
      }),
    );

    const app = await mountDesktopApp(root, backend, {
      reload: vi.fn(),
      readClipboard: async () => SINGLE_KING_SFEN_5,
      writeClipboard: async () => {},
    });

    const goalSelect = root.querySelector<HTMLSelectElement>("[data-mate-goal]");
    const checkSelect = root.querySelector<HTMLSelectElement>("[data-mate-check]");
    const extraInput = root.querySelector<HTMLInputElement>("[data-mate-extra-plies]");
    const infiniteToggle = root.querySelector<HTMLInputElement>("[data-mate-infinite]");
    const startBtn = root.querySelector<HTMLButtonElement>("[data-mate-start]");
    expect(goalSelect).not.toBeNull();
    expect(checkSelect).not.toBeNull();
    expect(extraInput).not.toBeNull();
    expect(infiniteToggle).not.toBeNull();
    expect(startBtn).not.toBeNull();

    goalSelect!.value = "examine";
    goalSelect!.dispatchEvent(new Event("change"));
    checkSelect!.value = "any_royal";
    checkSelect!.dispatchEvent(new Event("change"));
    extraInput!.value = "2";
    extraInput!.dispatchEvent(new Event("change"));
    infiniteToggle!.checked = true;
    infiniteToggle!.dispatchEvent(new Event("change"));
    startBtn!.click();

    await vi.waitFor(() =>
      expect(getLastMateOptions()).toEqual({
        goal: "examine",
        check: "any_royal",
        cook_extra_plies: 2,
        limit_ms: null,
      }),
    );

    // Emit finished mate result with principal line (1 ply) and a `longer_cook` note (3 plies).
    push({
      mate: {
        state: "finished",
        options: { goal: "examine", check: "any_royal", cook_extra_plies: 2, limit_ms: null },
        outcome: "solved",
        principal_moves: ["7g7d"],
        principal_boards: [SINGLE_KING_SFEN_5, SOLVED_MATE_SFEN_5],
        shortest_exact: 1,
        shortest_upper_bound: null,
        shortest_line: "restored",
        shortest_reason: null,
        notes_status: "complete",
        notes_selection: "selected",
        notes_reason: null,
        notes: [
          {
            index: 0,
            ply: 0,
            alternative: "7g7e",
            continuation: ["7d7c", "7e7c"],
            kind: "longer_cook",
            detail: { kind: "longer_cook", plies: 3 },
            moves: ["7g7e", "7d7c", "7e7c"],
            boards: [SINGLE_KING_SFEN_5, NOTE_STEP1_SFEN_5, NOTE_STEP2_SFEN_5, NOTE_STEP3_SFEN_5],
          },
        ],
        stats_line: "info string mate-stats verified=mate",
        tt_released: true,
      },
    });

    // Select note track 0 (`longer_cook`) and verify step-by-step + auto-playback advances ply display!
    const noteBtn = await vi.waitFor(() => {
      const el = root.querySelector<HTMLButtonElement>('[data-mate-note-index="0"]');
      expect(el).not.toBeNull();
      return el!;
    });
    noteBtn.click();

    const stepStatus = () => root.querySelector<HTMLElement>("[data-mate-playback-ply]")?.textContent ?? "";
    expect(stepStatus()).toContain("0");
    root.querySelector<HTMLButtonElement>('[data-mate-step="next"]')!.click();
    expect(stepStatus()).toContain("1");

    // Toggle auto-playback and advance fake timer to step through plies 2 and 3.
    const autoplayBtn = root.querySelector<HTMLButtonElement>("[data-mate-autoplay]")!;
    autoplayBtn.click();
    await vi.advanceTimersByTimeAsync(1_600);
    expect(stepStatus()).toContain("3");
    // At step 3 (`NOTE_STEP3_SFEN_5`), White's King has been captured so only 1 piece remains on the shogiground board.
    expect(root.querySelectorAll("sg-pieces > piece").length).toBe(1);

    // Starting another mate search after replaying to step 3 must restore the displayed board back to snapshot.current_sfen (`SINGLE_KING_SFEN_5`, 2 pieces).
    startBtn!.click();
    await vi.waitFor(() => expect(calls.filter((c) => c.startsWith("startMateSearch:")).length).toBe(2));
    expect(root.querySelectorAll("sg-pieces > piece").length).toBe(2);

    // Reject transitioning single-king mate diagram directly into Analysis with visible alert!
    root.querySelector<HTMLButtonElement>('[data-mode-tab="analysis"]')!.click();
    await vi.waitFor(() => expect(calls).toContain("switchMode:analysis"));
    await vi.waitFor(() => expect(root.querySelector("[role=alert]")?.textContent).toContain("royal"));

    app.destroy();
  });
});
