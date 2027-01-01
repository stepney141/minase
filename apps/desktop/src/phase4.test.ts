import { afterEach, describe, expect, it, vi } from "vitest";

import { mountDesktopApp } from "./app";
import { createSoundController, type AudioContextLike, type OscillatorNodeLike } from "./sound";
import type {
  BootstrapDto,
  ControllerTransitionDto,
  DesktopBackend,
  DesktopSettingsDto,
  SessionSnapshotDto,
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
    update(): void {}
  },
}));

const INITIAL_SFEN_5 =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -";
const AFTER_7I7H_SFEN_5 =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I1P2I3/PPPPPP1PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w - 2 -";
const JCSA_CANONICAL =
  "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";

function defaultSettings(soundEnabled = true): DesktopSettingsDto {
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
    sound_enabled: soundEnabled,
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

function makeWorkingAudioContext(oscillators: OscillatorNodeLike[], state: AudioContextState = "running"): AudioContextLike {
  let currentState = state;
  return {
    currentTime: 0,
    get state() {
      return currentState;
    },
    destination: {},
    async resume() {
      currentState = "running";
    },
    createOscillator() {
      const osc: OscillatorNodeLike = {
        type: "sine",
        frequency: { value: 0, setValueAtTime(v) { this.value = v; } },
        connect() {},
        start() {},
        stop() {},
      };
      oscillators.push(osc);
      return osc;
    },
    createGain() {
      return {
        gain: { value: 0, setValueAtTime() {}, exponentialRampToValueAtTime() {} },
        connect() {},
      };
    },
  };
}

function makeStubBackend(boot: BootstrapDto, listeners: Set<(t: ControllerTransitionDto) => void>): DesktopBackend {
  const snapshot = boot.snapshot!;
  return {
    bootstrap: async () => boot,
    recoverCorruptedSettings: async () => boot,
    exitApp: async () => {},
    updateSettings: async () => snapshot,
    setLanguage: async () => snapshot,
    setSoundEnabled: async (enabled) => defaultSettings(enabled),
    setRules: async () => snapshot,
    queryDestinations: async () => [],
    previewPosition: async (base) => ({ sfen: base, boards: [], canonical_moves: [] }),
    applyEditorPosition: async () => snapshot,
    importSfenOrUsi: async () => snapshot,
    newKifu: async () => snapshot,
    openKifuDialog: async () => snapshot,
    saveKifuDialog: async () => snapshot,
    switchMode: async () => snapshot,
    navigate: async () => snapshot,
    startHumanVsAi: async () => snapshot,
    startAiVsAi: async () => snapshot,
    abortMatch: async () => snapshot,
    resignHuman: async () => ({ snapshot, sound: "game_end" }),
    playMove: async () => ({ snapshot, sound: "move" }),
    setAnalysisMultiPv: async () => snapshot,
    startMateSearch: async () => snapshot,
    stopMateSearch: async () => snapshot,
    subscribeError: async () => () => {},
    subscribeCloseRequested: async () => () => {},
    async subscribeState(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

afterEach(() => {
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe("Phase 4 deterministic readiness marker for self-test WebView probe", () => {
  it("sets data-desktop-ready only after backend event subscriptions resolve and clears it on destroy", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const snapshot = makeSnapshot();
    const boot: BootstrapDto = {
      settings_status: { status: "ready", settings: defaultSettings() },
      snapshot,
    };
    let finishSubscribeState!: () => void;
    const subscribeGate = new Promise<void>((resolve) => {
      finishSubscribeState = resolve;
    });
    const listeners = new Set<(t: ControllerTransitionDto) => void>();
    const backend: DesktopBackend = {
      ...makeStubBackend(boot, listeners),
      async subscribeState(listener) {
        await subscribeGate;
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    };

    let settled = false;
    const mountPromise = mountDesktopApp(root, backend, {
      reload: () => {},
      readClipboard: async () => "",
      writeClipboard: async () => {},
    }).then((app) => {
      settled = true;
      return app;
    });

    await Promise.resolve();
    await Promise.resolve();
    expect(settled).toBe(false);
    expect(root.dataset.desktopReady).toBeUndefined();

    finishSubscribeState();
    const mounted = await mountPromise;
    expect(root.dataset.desktopReady).toBe("true");

    mounted.destroy();
    expect(root.dataset.desktopReady).toBeUndefined();
  });
});

describe("Phase 4 Web Audio missing-device resilience and non-device error propagation", () => {
  it("keeps [role=alert] clear on missing audio device, recovers automatically when a device appears, and reports unexpected TypeErrors", async () => {
    const warnSpy = vi.spyOn(console, "warn").mockImplementation(() => {});
    const root = document.createElement("div");
    document.body.append(root);
    const snapshot = makeSnapshot();
    const listeners = new Set<(t: ControllerTransitionDto) => void>();
    const backend = makeStubBackend(
      { settings_status: { status: "ready", settings: defaultSettings(true) }, snapshot },
      listeners,
    );

    const oscillators: OscillatorNodeLike[] = [];
    let deviceAvailable = false;
    let throwProgrammingBug = false;
    const mounted = await mountDesktopApp(root, backend, {
      reload: () => {},
      readClipboard: async () => "",
      writeClipboard: async () => {},
      createAudioContext: () => {
        if (throwProgrammingBug) {
          throw new TypeError("unexpected audio factory bug");
        }
        if (!deviceAvailable) {
          throw new DOMException("Failed to start the audio device", "NotSupportedError");
        }
        return makeWorkingAudioContext(oscillators);
      },
    });

    const alertEl = root.querySelector<HTMLElement>("[role=alert]")!;
    // 1. Move while no audio device is present: state updates cleanly and [role=alert] stays empty.
    const movedSnapshot = makeSnapshot({
      revision: 2,
      current_sfen: AFTER_7I7H_SFEN_5,
      displayed_ply: 1,
      side_to_move: "white",
      entries: [{ node: 1, ply: 1, usi: "7i7h", board_sfen: AFTER_7I7H_SFEN_5, eval_for_graph: null, comment: null }],
    });
    for (const listener of listeners) listener({ snapshot: movedSnapshot, sound: "move" });
    await Promise.resolve();
    await Promise.resolve();
    expect(alertEl.textContent).toBe("");
    expect(oscillators.length).toBe(0);
    expect(warnSpy).toHaveBeenCalledTimes(1);

    // 2. Device becomes available later without toggling settings: next move synthesizes automatically.
    deviceAvailable = true;
    for (const listener of listeners) listener({ snapshot: { ...movedSnapshot, revision: 3 }, sound: "move" });
    await Promise.resolve();
    await Promise.resolve();
    expect(alertEl.textContent).toBe("");
    expect(oscillators.length).toBe(1);

    mounted.destroy();

    // 3. Unexpected programming bugs (TypeError) are NOT swallowed; they propagate to [role=alert].
    const root2 = document.createElement("div");
    document.body.append(root2);
    const listeners2 = new Set<(t: ControllerTransitionDto) => void>();
    const backend2 = makeStubBackend(
      { settings_status: { status: "ready", settings: defaultSettings(true) }, snapshot },
      listeners2,
    );
    throwProgrammingBug = true;
    const mounted2 = await mountDesktopApp(root2, backend2, {
      reload: () => {},
      readClipboard: async () => "",
      writeClipboard: async () => {},
      createAudioContext: () => {
        throw new TypeError("unexpected audio factory bug");
      },
    });
    for (const listener of listeners2) listener({ snapshot: { ...movedSnapshot, revision: 2 }, sound: "move" });
    await Promise.resolve();
    await Promise.resolve();
    expect(root2.querySelector<HTMLElement>("[role=alert]")!.textContent).toContain("unexpected audio factory bug");
    mounted2.destroy();
  });

  it("preserves gesture-based unlock() when initially muted and retains the same AudioContext across transient resume() failures", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const oscillators: OscillatorNodeLike[] = [];
    let factoryCalls = 0;
    let resumeShouldFail = false;
    let state: AudioContextState = "suspended";
    const ctx: AudioContextLike = {
      currentTime: 0,
      get state() {
        return state;
      },
      destination: {},
      async resume() {
        if (resumeShouldFail) {
          throw new DOMException("Failed to start the audio device", "InvalidStateError");
        }
        state = "running";
      },
      createOscillator() {
        const osc: OscillatorNodeLike = {
          type: "sine",
          frequency: { value: 0, setValueAtTime(v) { this.value = v; } },
          connect() {},
          start() {},
          stop() {},
        };
        oscillators.push(osc);
        return osc;
      },
      createGain() {
        return {
          gain: { value: 0, setValueAtTime() {}, exponentialRampToValueAtTime() {} },
          connect() {},
        };
      },
    };

    // Start muted (`initialEnabled = false`): user-gesture `unlock()` must still resume the context!
    const sound = createSoundController(() => {
      factoryCalls += 1;
      return ctx;
    }, false);
    await sound.unlock();
    expect(factoryCalls).toBe(1);
    expect(state).toBe("running");

    // Transient resume() failure must not discard `ctx` or synthesize tones, and must recover when resume() succeeds.
    state = "suspended";
    resumeShouldFail = true;
    sound.setEnabled(true);
    await expect(sound.play("move")).resolves.toBeUndefined();
    expect(factoryCalls).toBe(1);
    expect(oscillators.length).toBe(0);

    resumeShouldFail = false;
    await expect(sound.play("move")).resolves.toBeUndefined();
    expect(factoryCalls).toBe(1);
    expect(oscillators.length).toBe(1);
  });
});

describe("Audit regressions: synchronous user-gesture clipboard paste and editor draft preservation", () => {
  it("reads clipboard synchronously inside the paste button click gesture before opening dirty/abort confirmation", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const snapshot = makeSnapshot({ is_dirty: true });
    const listeners = new Set<(t: ControllerTransitionDto) => void>();
    const importedCalls: Array<{ input: string; discard: boolean }> = [];
    const backend: DesktopBackend = {
      ...makeStubBackend(
        { settings_status: { status: "ready", settings: defaultSettings(false) }, snapshot },
        listeners,
      ),
      async importSfenOrUsi(input, _kind, confirmDiscardDirty) {
        importedCalls.push({ input, discard: confirmDiscardDirty });
        return makeSnapshot({ revision: 2, is_dirty: true });
      },
    };

    let gestureActive = false;
    let clipboardReads = 0;
    const mounted = await mountDesktopApp(root, backend, {
      reload: () => {},
      readClipboard: async () => {
        clipboardReads += 1;
        if (!gestureActive) {
          throw new DOMException("Clipboard read requires an active user gesture", "NotAllowedError");
        }
        return "position startpos moves 7i7h";
      },
      writeClipboard: async () => {},
    });

    const pasteButton = root.querySelector<HTMLButtonElement>("[data-action-paste-position]")!;
    gestureActive = true;
    pasteButton.click();
    gestureActive = false;
    await Promise.resolve();
    await Promise.resolve();

    // Clipboard MUST already have been read during the synchronous click gesture while confirm dialog is open!
    expect(clipboardReads).toBe(1);
    const dialog = root.querySelector<HTMLDialogElement>("#confirm-dialog")!;
    expect(dialog.open).toBe(true);
    expect(importedCalls).toEqual([]);

    // Accepting confirmation now imports the already-captured clipboard text without re-reading outside a gesture!
    dialog.querySelector<HTMLButtonElement>("#confirm-accept")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(clipboardReads).toBe(1);
    expect(importedCalls).toEqual([{ input: "position startpos moves 7i7h", discard: true }]);
    mounted.destroy();
  });

  it("preserves the edited position draft when cancelling discard confirmation or when applyEditorPosition fails", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    let current = makeSnapshot({ mode: "editor_standard", is_dirty: true });
    const listeners = new Set<(t: ControllerTransitionDto) => void>();
    let shouldFailBackend = true;
    const appliedInputs: string[] = [];
    const backend: DesktopBackend = {
      ...makeStubBackend(
        { settings_status: { status: "ready", settings: defaultSettings(false) }, snapshot: current },
        listeners,
      ),
      async applyEditorPosition(input, _kind, confirmDiscardDirty) {
        appliedInputs.push(`${confirmDiscardDirty}:${input}`);
        if (shouldFailBackend) {
          throw new Error("invalid test position");
        }
        current = makeSnapshot({ revision: current.revision + 1, mode: "free_play", current_sfen: input, is_dirty: true });
        return current;
      },
    };

    const mounted = await mountDesktopApp(root, backend, {
      reload: () => {},
      readClipboard: async () => "",
      writeClipboard: async () => {},
    });

    const editorSlot = root.querySelector<HTMLElement>("#position-editor-slot")!;
    expect(editorSlot.hidden).toBe(false);

    // Toggle side-to-move in the editor from Black (`b`) to White (`w`) and click Apply.
    const turnSelect = editorSlot.querySelector<HTMLSelectElement>("#position-editor-turn")!;
    turnSelect.value = "w";
    turnSelect.dispatchEvent(new Event("change"));
    const editedSource = editorSlot.querySelector<HTMLTextAreaElement>("#position-editor-source")!.value;
    expect(editedSource).toContain(" w - 1");

    editorSlot.querySelector<HTMLButtonElement>("#position-editor-apply")!.click();
    const dialog = root.querySelector<HTMLDialogElement>("#confirm-dialog")!;
    expect(dialog.open).toBe(true);

    // 1. Cancel the discard confirmation dialog: editor must stay open with `editedSource` preserved!
    dialog.querySelector<HTMLButtonElement>("#confirm-cancel")!.click();
    await Promise.resolve();
    expect(editorSlot.hidden).toBe(false);
    expect(root.querySelector<HTMLElement>("#game-board-stage")!.hidden).toBe(true);
    expect(editorSlot.querySelector<HTMLTextAreaElement>("#position-editor-source")?.value).toBe(editedSource);

    // Navigating to a new position in the same editor mode must NOT resurrect the older `pendingEditorDraft`!
    for (const listener of listeners) {
      listener({
        snapshot: makeSnapshot({ revision: 99, mode: "editor_standard", current_sfen: AFTER_7I7H_SFEN_5, is_dirty: true }),
        sound: null,
      });
    }
    expect(editorSlot.querySelector<HTMLTextAreaElement>("#position-editor-source")?.value).toBe(AFTER_7I7H_SFEN_5);
    // Reset back to `editedSource` for step 2:
    const turnSelectAfterNav = editorSlot.querySelector<HTMLSelectElement>("#position-editor-turn")!;
    turnSelectAfterNav.value = "b";
    turnSelectAfterNav.dispatchEvent(new Event("change"));
    const secondEditedSource = editorSlot.querySelector<HTMLTextAreaElement>("#position-editor-source")!.value;

    // 2. Click Apply again and accept confirmation, while backend rejects: editor must still stay open with `secondEditedSource`!
    editorSlot.querySelector<HTMLButtonElement>("#position-editor-apply")!.click();
    dialog.querySelector<HTMLButtonElement>("#confirm-accept")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(root.querySelector<HTMLElement>("[role=alert]")!.textContent).toContain("invalid test position");
    expect(editorSlot.hidden).toBe(false);
    expect(editorSlot.querySelector<HTMLTextAreaElement>("#position-editor-source")?.value).toBe(secondEditedSource);

    // 3. Backend succeeds on retry: editor closes and game board stage becomes visible!
    shouldFailBackend = false;
    editorSlot.querySelector<HTMLButtonElement>("#position-editor-apply")!.click();
    dialog.querySelector<HTMLButtonElement>("#confirm-accept")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(editorSlot.hidden).toBe(true);
    expect(root.querySelector<HTMLElement>("#game-board-stage")!.hidden).toBe(false);
    expect(appliedInputs.length).toBe(2);
    mounted.destroy();
  });

  it("resumes inactive Analysis mode after bootstrap subscriptions so engine startup failures keep the workspace interactive", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const snapshot = makeSnapshot({ mode: "analysis", analysis: { kind: "inactive" }, is_dirty: true });
    const listeners = new Set<(t: ControllerTransitionDto) => void>();
    let savedClicked = 0;
    const backend: DesktopBackend = {
      ...makeStubBackend(
        { settings_status: { status: "ready", settings: defaultSettings(false) }, snapshot },
        listeners,
      ),
      async switchMode(mode) {
        if (mode === "analysis") {
          throw new Error("engine failed to start after reload");
        }
        return snapshot;
      },
      async saveKifuDialog() {
        savedClicked += 1;
        return snapshot;
      },
    };

    const mounted = await mountDesktopApp(root, backend, {
      reload: () => {},
      readClipboard: async () => "",
      writeClipboard: async () => {},
    });
    await Promise.resolve();
    await Promise.resolve();

    expect(root.dataset.desktopReady).toBe("true");
    expect(root.querySelector<HTMLElement>("[role=alert]")!.textContent).toContain("engine failed to start after reload");
    root.querySelector<HTMLButtonElement>("[data-action-save-kifu]")!.click();
    await Promise.resolve();
    expect(savedClicked).toBe(1);
    mounted.destroy();
  });
});
