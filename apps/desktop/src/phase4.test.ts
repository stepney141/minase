import { afterEach, describe, expect, it, vi } from "vitest";

import { mountDesktopApp } from "./app";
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

function makeSnapshot(): SessionSnapshotDto {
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
  };
}

afterEach(() => {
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
      bootstrap: async () => boot,
      recoverCorruptedSettings: async () => boot,
      exitApp: async () => {},
      updateSettings: async () => snapshot,
      setLanguage: async () => snapshot,
      setSoundEnabled: async () => defaultSettings(),
      setRules: async () => snapshot,
      queryDestinations: async () => [],
      previewPosition: async (base) => ({ sfen: base, boards: [], canonical_moves: [] }),
      applyEditorPosition: async () => snapshot,
      importSfenOrUsi: async () => snapshot,
      exportCurrentSfen: async () => snapshot.current_sfen,
      exportUsiPosition: async () => snapshot.usi_position,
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
