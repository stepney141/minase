import { createEvalGraphPoints } from "@stepney141/minase-chushogi-ui/eval-series";
import { language, setLanguage } from "@stepney141/minase-chushogi-ui/i18n";
import { afterEach, describe, expect, it, vi } from "vitest";

import { mountDesktopApp, type DesktopAppEnvironment } from "./app";
import {
  applyRulePreset,
  createRuleSelector,
  describeRuleDifferences,
  formatRulesExpression,
  matchingPreset,
  parseCanonicalRules,
} from "./rules-ui";
import { bindWorkspaceShortcuts } from "./shortcuts";
import { createSoundController, type AudioContextLike, type OscillatorNodeLike } from "./sound";
import type {
  BootstrapDto,
  ControllerTransitionDto,
  DesktopBackend,
  DesktopSettingsDto,
  SessionSnapshotDto,
  WorkspaceMode,
} from "./types";

// Chart.js owns canvas sizing; jsdom has no canvas renderer.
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
const AFTER_7I7H_SFEN_5 =
  "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I1P2I3/PPPPPP1PPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w - 2 -";
const JCSA_CANONICAL =
  "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const LISHOGI_CANONICAL =
  "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only";
const HACHU_CANONICAL =
  "lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only";

function defaultSettings(language: "ja" | "en" = "ja"): DesktopSettingsDto {
  const seat = {
    time_limit: { kind: "byoyomi" as const, main_time_ms: 600_000, byoyomi_seconds: 10 },
    threads: 2,
    usi_hash_mib: 256,
    multipv: 1,
  };
  return {
    window_width: 1240,
    window_height: 820,
    language,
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

function baseSnapshot(overrides: Partial<SessionSnapshotDto> = {}): SessionSnapshotDto {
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
    legal_moves: ["7i7h", "2i2h"],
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

function makeFakeBackend(initialBoot: BootstrapDto) {
  let boot = initialBoot;
  let snapshot = initialBoot.snapshot ?? baseSnapshot();
  const listeners = new Set<(t: ControllerTransitionDto) => void>();
  const calls: string[] = [];

  const backend: DesktopBackend = {
    async bootstrap() {
      calls.push("bootstrap");
      return boot;
    },
    async recoverCorruptedSettings() {
      calls.push("recoverCorruptedSettings");
      snapshot = baseSnapshot();
      boot = { settings_status: { status: "ready", settings: defaultSettings("ja") }, snapshot };
      return boot;
    },
    async exitApp() {
      calls.push("exitApp");
    },
    async updateSettings(next) {
      calls.push("updateSettings");
      boot = { settings_status: { status: "ready", settings: next }, snapshot };
      return snapshot;
    },
    async setLanguage(language, confirmAbortMatch) {
      calls.push(`setLanguage:${language}:${confirmAbortMatch}`);
      if (snapshot.match_summary.active && !confirmAbortMatch) {
        throw new Error("ConfirmAbortRequired");
      }
      snapshot = { ...snapshot, match_summary: { ...snapshot.match_summary, active: false } };
      boot = { settings_status: { status: "ready", settings: { ...defaultSettings(language), rules: snapshot.rules } }, snapshot };
      return snapshot;
    },
    async setSoundEnabled(enabled) {
      calls.push(`setSoundEnabled:${enabled}`);
      const next = { ...defaultSettings("ja"), sound_enabled: enabled };
      boot = { settings_status: { status: "ready", settings: next }, snapshot };
      return next;
    },
    async setRules(rules) {
      calls.push(`setRules:${rules}`);
      snapshot = { ...snapshot, rules };
      return snapshot;
    },
    async queryDestinations() {
      return ["7h"];
    },
    async previewPosition(_baseSfen, moves) {
      return { sfen: AFTER_7I7H_SFEN_5, boards: moves.map(() => AFTER_7I7H_SFEN_5), canonical_moves: [...moves] };
    },
    async applyEditorPosition(input, kind, confirmDiscardDirty) {
      calls.push(`applyEditorPosition:${kind}:${confirmDiscardDirty}`);
      if (snapshot.is_dirty && !confirmDiscardDirty) {
        throw new Error("ConfirmDiscardDirtyRequired");
      }
      snapshot = { ...snapshot, diagram_kind: kind, initial_sfen: input, current_sfen: input, is_dirty: false };
      return snapshot;
    },
    async importSfenOrUsi(input, kind, confirmDiscardDirty) {
      calls.push(`importSfenOrUsi:${kind}:${confirmDiscardDirty}:${input}`);
      if (snapshot.is_dirty && !confirmDiscardDirty) {
        throw new Error("ConfirmDiscardDirtyRequired");
      }
      snapshot = { ...snapshot, current_sfen: AFTER_7I7H_SFEN_5, is_dirty: false };
      return snapshot;
    },
    async newKifu(_rules, confirmDiscardDirty) {
      calls.push(`newKifu:${confirmDiscardDirty}`);
      if (snapshot.is_dirty && !confirmDiscardDirty) {
        throw new Error("ConfirmDiscardDirtyRequired");
      }
      snapshot = baseSnapshot();
      return snapshot;
    },
    async openKifuDialog(confirmDiscardDirty) {
      calls.push(`openKifuDialog:${confirmDiscardDirty}`);
      if (snapshot.is_dirty && !confirmDiscardDirty) {
        throw new Error("ConfirmDiscardDirtyRequired");
      }
      return snapshot;
    },
    async saveKifuDialog(saveAs) {
      calls.push(`saveKifuDialog:${saveAs}`);
      snapshot = { ...snapshot, is_dirty: false, file_path: "/tmp/saved.json" };
      return snapshot;
    },
    async switchMode(target: WorkspaceMode, confirmAbortMatch: boolean) {
      calls.push(`switchMode:${target}:${confirmAbortMatch}`);
      if (snapshot.match_summary.active && !confirmAbortMatch) {
        throw new Error("ConfirmAbortRequired");
      }
      snapshot = {
        ...snapshot,
        mode: target,
        match_summary: confirmAbortMatch ? { ...snapshot.match_summary, active: false } : snapshot.match_summary,
      };
      return snapshot;
    },
    async navigate(action) {
      calls.push(`navigate:${action.kind}:${"value" in action ? action.value : ""}`);
      return snapshot;
    },
    async startHumanVsAi() {
      calls.push("startHumanVsAi");
      snapshot = {
        ...snapshot,
        mode: "human_vs_ai",
        match_summary: { active: true, kind: "human_vs_ai", human_side: "black", result: null, termination: null, winner: null },
      };
      return snapshot;
    },
    async startAiVsAi() {
      calls.push("startAiVsAi");
      snapshot = {
        ...snapshot,
        mode: "ai_vs_ai",
        match_summary: { active: true, kind: "ai_vs_ai", human_side: null, result: null, termination: null, winner: null },
      };
      return snapshot;
    },
    async abortMatch() {
      calls.push("abortMatch");
      snapshot = { ...snapshot, match_summary: { ...snapshot.match_summary, active: false, termination: "aborted" } };
      return snapshot;
    },
    async resignHuman() {
      calls.push("resignHuman");
      snapshot = { ...snapshot, match_summary: { ...snapshot.match_summary, active: false, termination: "resign" } };
      return { snapshot, sound: "game_end" };
    },
    async playMove(usiMove) {
      calls.push(`playMove:${usiMove}`);
      snapshot = { ...snapshot, is_dirty: true, displayed_ply: snapshot.displayed_ply + 1 };
      boot = { ...boot, snapshot };
      return { snapshot, sound: usiMove.endsWith("+") ? "promote" : "move" };
    },
    async setAnalysisMultiPv() {
      return snapshot;
    },
    async startMateSearch() {
      return snapshot;
    },
    async stopMateSearch() {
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
  return { backend, calls, setSnapshot: (next: SessionSnapshotDto) => { snapshot = next; boot = { ...boot, snapshot }; } };
}

afterEach(() => {
  document.body.replaceChildren();
});

describe("Phase 2 English rule options selector", () => {
  function ensureJapaneseLanguage(): void {
    try {
      language();
    } catch {
      setLanguage("ja");
    }
  }

  it("maps presets, highlights JCSA differences with natural-language labels, and applies dialog edits atomically", () => {
    ensureJapaneseLanguage();

    expect(formatRulesExpression(applyRulePreset("JCSA"))).toBe(JCSA_CANONICAL);
    expect(formatRulesExpression(applyRulePreset("lishogi"))).toBe(LISHOGI_CANONICAL);
    expect(formatRulesExpression(applyRulePreset("hachu"))).toBe(HACHU_CANONICAL);

    expect(matchingPreset(parseCanonicalRules(JCSA_CANONICAL))).toBe("JCSA");
    expect(matchingPreset(parseCanonicalRules(LISHOGI_CANONICAL))).toBe("lishogi");
    expect(matchingPreset(parseCanonicalRules(HACHU_CANONICAL))).toBe("hachu");

    expect(describeRuleDifferences(applyRulePreset("JCSA"))).toHaveLength(0);
    expect(describeRuleDifferences(applyRulePreset("lishogi")).map((d) => d.id)).toEqual([
      "lion-counter:unconditional-non-lion",
      "kirin-promotion-recapture",
      "lance-last-rank-rescue",
      "exhaustion:immediate-bare-king",
      "royal-capture-only",
    ]);

    const host = document.createElement("div");
    document.body.append(host);
    const emitted: string[] = [];
    const copied: string[] = [];
    const view = createRuleSelector(host, JCSA_CANONICAL, (expr) => emitted.push(expr), {
      onCopy: (expr) => copied.push(expr),
    });
    expect(view.currentExpression()).toBe(JCSA_CANONICAL);

    // Summary shows JCSA standard with no difference chips.
    expect(host.querySelector("[data-rule-summary-chips] [data-rule-standard]")).not.toBeNull();
    expect(host.querySelectorAll("[data-rule-summary-chips] [data-rule-difference]")).toHaveLength(0);

    // Open modal dialog, edit multiple rules, and verify onChange is not called until Apply.
    const editBtn = host.querySelector<HTMLButtonElement>("[data-rule-edit]")!;
    const dialog = host.querySelector<HTMLDialogElement>("[data-rule-dialog]")!;
    expect(dialog.open).toBe(false);
    editBtn.click();
    expect(dialog.open).toBe(true);

    // Every option and modifier has a natural-language description.
    const choices = host.querySelectorAll(".rule-choice");
    expect(choices.length).toBe(19);
    for (const choice of choices) {
      expect(choice.querySelector(".rule-description")?.textContent?.trim().length).toBeGreaterThan(5);
    }

    // Select Lishogi preset inside dialog.
    const lishogiBtn = host.querySelector<HTMLButtonElement>('button[data-rule-preset="lishogi"]')!;
    lishogiBtn.click();
    expect(lishogiBtn.getAttribute("aria-pressed")).toBe("true");
    expect(emitted).toHaveLength(0);

    // Category tabs reflect which groups differ from JCSA standard.
    expect(host.querySelector('[data-rule-tab-status="lion-counter"]')?.hasAttribute("data-rule-difference")).toBe(true);
    expect(host.querySelector('[data-rule-tab-status="promotion"]')?.hasAttribute("data-rule-difference")).toBe(true);
    expect(host.querySelector('[data-rule-tab-status="repetition"]')?.hasAttribute("data-rule-difference")).toBe(false);
    expect(host.querySelector('[data-rule-tab-status="exhaustion"]')?.hasAttribute("data-rule-difference")).toBe(true);

    // Copy canonical expression of the draft.
    host.querySelector<HTMLButtonElement>("[data-rule-copy-canonical]")!.click();
    expect(copied.at(-1)).toBe(LISHOGI_CANONICAL);

    // Cancel discards draft changes without invoking onChange.
    host.querySelector<HTMLButtonElement>("[data-rule-cancel]")!.click();
    expect(dialog.open).toBe(false);
    expect(emitted).toHaveLength(0);

    // Re-open starts from committed JCSA, switch to lishogi, remove royal-capture-only, and Apply.
    editBtn.click();
    expect(host.querySelector<HTMLButtonElement>('button[data-rule-preset="JCSA"]')?.getAttribute("aria-pressed")).toBe("true");
    lishogiBtn.click();
    host.querySelector<HTMLButtonElement>('[data-rule-tab="exhaustion"]')!.click();
    expect(host.querySelector<HTMLElement>('[data-rule-panel="exhaustion"]')?.hidden).toBe(false);

    const royalCheckbox = host.querySelector<HTMLInputElement>('input[data-rule-modifier="royal-capture-only"]')!;
    expect(royalCheckbox.checked).toBe(true);
    royalCheckbox.checked = false;
    royalCheckbox.dispatchEvent(new Event("change"));
    expect(host.querySelector("[data-rule-draft-preset]")?.textContent).toBe("カスタム");

    host.querySelector<HTMLButtonElement>("[data-rule-apply]")!.click();
    expect(dialog.open).toBe(false);
    expect(emitted).toHaveLength(1);
    expect(emitted[0]).not.toContain("royal-capture-only");
    expect(matchingPreset(parseCanonicalRules(emitted[0]!))).toBe("custom");

    // External canonical update refreshes summary chips and disabling closes an open dialog.
    view.setCanonicalRules(LISHOGI_CANONICAL);
    expect(host.querySelectorAll("[data-rule-summary-chips] [data-rule-difference]")).toHaveLength(5);
    editBtn.click();
    expect(dialog.open).toBe(true);
    view.setDisabled(true);
    expect(dialog.open).toBe(false);
    expect(editBtn.disabled).toBe(true);
  });
});

describe("Phase 2 evaluation perspective contract with eval-series.ts", () => {
  it("feeds Rust-formatted mover-series evaluations into createEvalGraphPoints without double-flipping White moves", () => {
    // Rust's single conversion authority (`format_evaluation_for_mover_series`) emits mover-viewpoint strings in `entries[].eval_for_graph`:
    // Ply 1 (Black moved, Black +120 cp) -> "cp 120"
    // Ply 2 (White moved, Black +120 cp -> White -120 cp) -> "cp -120"
    // Ply 4 (White moved, Black +0 mate -> White -0 mate) -> "mate -0"
    const points = createEvalGraphPoints(["cp 120", "cp -120", undefined, "mate -0"], "black");
    expect(points.map((p) => ({ ply: p.ply, seat: p.seat, value: p.value, display: p.display }))).toEqual([
      { ply: 1, seat: "black", value: 120, display: "+120" },
      { ply: 2, seat: "white", value: 120, display: "+120" },
      { ply: 4, seat: "white", value: 0, display: "mate +0" },
    ]);
  });
});

describe("Phase 2 Web Audio API sound synthesizer and keyboard shortcuts", () => {
  it("synthesizes distinct move, promote, and game_end tones, resumes suspended context, and honors mute", async () => {
    const createdOscillators: OscillatorNodeLike[] = [];
    let resumeCalls = 0;
    const fakeCtx: AudioContextLike = {
      currentTime: 0,
      state: "suspended",
      destination: {},
      async resume() {
        resumeCalls += 1;
      },
      createOscillator() {
        const osc: OscillatorNodeLike = {
          type: "sine",
          frequency: { value: 0, setValueAtTime(v) { this.value = v; } },
          connect() {},
          start() {},
          stop() {},
        };
        createdOscillators.push(osc);
        return osc;
      },
      createGain() {
        return {
          gain: { value: 0, setValueAtTime() {}, exponentialRampToValueAtTime() {} },
          connect() {},
        };
      },
    };

    const sound = createSoundController(() => fakeCtx, true);
    await sound.play("move");
    const afterMoveCount = createdOscillators.length;
    const moveFreq = createdOscillators[0]?.frequency.value;
    expect(resumeCalls).toBeGreaterThanOrEqual(1);
    expect(afterMoveCount).toBeGreaterThanOrEqual(1);

    await sound.play("promote");
    const afterPromoteCount = createdOscillators.length;
    const promoteFreq = createdOscillators[afterMoveCount]?.frequency.value;
    expect(afterPromoteCount).toBeGreaterThan(afterMoveCount);
    expect(promoteFreq).not.toBe(moveFreq);

    await sound.play("game_end");
    expect(createdOscillators.length).toBeGreaterThan(afterPromoteCount);

    const beforeMuteCount = createdOscillators.length;
    sound.setEnabled(false);
    await sound.play("move");
    expect(createdOscillators.length).toBe(beforeMuteCount);
  });

  it("dispatches ArrowLeft, ArrowRight, Home, End, and Ctrl+N/O/S outside inputs and suppresses them inside inputs or open dialogs", () => {
    const fired: string[] = [];
    const unbind = bindWorkspaceShortcuts(window, {
      onStepBack: () => fired.push("back"),
      onStepForward: () => fired.push("forward"),
      onRoot: () => fired.push("root"),
      onMainEnd: () => fired.push("end"),
      onNewKifu: () => fired.push("new"),
      onOpenKifu: () => fired.push("open"),
      onSaveKifu: (saveAs) => fired.push(saveAs ? "saveAs" : "save"),
    });

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "n", ctrlKey: true, bubbles: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "o", ctrlKey: true, bubbles: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "s", ctrlKey: true, bubbles: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "S", ctrlKey: true, shiftKey: true, bubbles: true }));
    expect(fired).toEqual(["back", "forward", "root", "end", "new", "open", "save", "saveAs"]);

    // Inside an input element, ArrowLeft must NOT trigger ply navigation.
    const input = document.createElement("input");
    document.body.append(input);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    expect(fired.length).toBe(8);

    unbind();
  });
});

describe("Phase 2 desktop workspace mounting, recovery, branch switcher, confirmations, and language reload", () => {
  it("shows explicit backup-reset vs exit dialog when settings are corrupted without overwriting", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const { backend, calls } = makeFakeBackend({
      settings_status: {
        status: "corrupted",
        path: "/tmp/settings.json",
        error_kind: "schema_version",
        message: "unsupported schema version 99",
      },
      snapshot: null,
    });
    const env: DesktopAppEnvironment = {
      reload: vi.fn(),
      readClipboard: async () => "",
      writeClipboard: async () => {},
    };

    const app = await mountDesktopApp(root, backend, env);
    const recoveryDialog = root.querySelector<HTMLElement>("[data-settings-recovery]");
    expect(recoveryDialog).not.toBeNull();
    expect(recoveryDialog!.textContent).toContain("99");

    const exitBtn = root.querySelector<HTMLButtonElement>("[data-recovery-exit]");
    expect(exitBtn).not.toBeNull();
    exitBtn!.click();
    await vi.waitFor(() => expect(calls).toContain("exitApp"));

    const resetBtn = root.querySelector<HTMLButtonElement>("[data-recovery-reset]");
    expect(resetBtn).not.toBeNull();
    resetBtn!.click();
    await vi.waitFor(() => expect(calls).toContain("recoverCorruptedSettings"));
    await vi.waitFor(() => expect(root.querySelector("#board")).not.toBeNull());
    app.destroy();
  });

  it("renders read-only sibling branch switcher, enforces active-game and dirty confirmations, and reloads on language switch preserving kifu", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const branchedSnap = baseSnapshot({
      is_dirty: true,
      branches_at_current: [
        { node: 1, usi: "7i7h", is_selected: true, is_main_line: true },
        { node: 2, usi: "2i2h", is_selected: false, is_main_line: false },
      ],
      match_summary: {
        active: true,
        kind: "human_vs_ai",
        human_side: "black",
        result: null,
        termination: null,
        winner: null,
      },
      mode: "human_vs_ai",
    });
    const { backend, calls } = makeFakeBackend({
      settings_status: { status: "ready", settings: defaultSettings("ja") },
      snapshot: branchedSnap,
    });
    const reload = vi.fn();
    const env: DesktopAppEnvironment = {
      reload,
      readClipboard: async () => INITIAL_SFEN_5,
      writeClipboard: vi.fn(async () => {}),
    };

    const app = await mountDesktopApp(root, backend, env);

    // 1. Read-only branch switcher lists both branches and clicking branch 2 navigates to node 2.
    const branchButtons = root.querySelectorAll<HTMLButtonElement>("[data-branch-node]");
    expect(branchButtons.length).toBe(2);
    branchButtons[1]!.click();
    await vi.waitFor(() => expect(calls).toContain("navigate:select_node:2"));

    // 2. Mode transition from active match to Free Play opens ConfirmDialog before aborting!
    const freePlayTab = root.querySelector<HTMLButtonElement>('[data-mode-tab="free_play"]');
    expect(freePlayTab).not.toBeNull();
    freePlayTab!.click();
    expect(calls).not.toContain("switchMode:free_play:true");
    const confirmAccept = root.querySelector<HTMLButtonElement>("#confirm-accept");
    expect(confirmAccept).not.toBeNull();
    confirmAccept!.click();
    await vi.waitFor(() => expect(calls).toContain("switchMode:free_play:true"));

    // 3. New kifu while is_dirty=true opens ConfirmDialog before discarding unsaved changes!
    const newBtn = root.querySelector<HTMLButtonElement>("[data-action-new-kifu]");
    expect(newBtn).not.toBeNull();
    newBtn!.click();
    expect(calls).not.toContain("newKifu:true");
    confirmAccept!.click();
    await vi.waitFor(() => expect(calls).toContain("newKifu:true"));

    // 4. Language switch saves new language in Rust and triggers WebView reload without losing Rust-held kifu!
    const langSelect = root.querySelector<HTMLSelectElement>("[data-language-select]");
    expect(langSelect).not.toBeNull();
    langSelect!.value = "en";
    langSelect!.dispatchEvent(new Event("change"));
    await vi.waitFor(() => expect(calls.some((c) => c.startsWith("setLanguage:en:"))).toBe(true));
    await vi.waitFor(() => expect(reload).toHaveBeenCalledOnce());

    app.destroy();
  });

  it("supports standard and single-king mate position editors plus 5-field SFEN and USI clipboard copy/paste", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const { backend, calls } = makeFakeBackend({
      settings_status: { status: "ready", settings: defaultSettings("ja") },
      snapshot: baseSnapshot(),
    });
    const written: string[] = [];
    const env: DesktopAppEnvironment = {
      reload: vi.fn(),
      readClipboard: async () => "position startpos moves 7i7h",
      writeClipboard: async (text) => {
        written.push(text);
      },
    };

    const app = await mountDesktopApp(root, backend, env);

    // Copy canonical 5-field extended SFEN and USI position string to clipboard.
    const copySfenBtn = root.querySelector<HTMLButtonElement>("[data-action-copy-sfen]");
    const copyUsiBtn = root.querySelector<HTMLButtonElement>("[data-action-copy-usi]");
    const pasteBtn = root.querySelector<HTMLButtonElement>("[data-action-paste-position]");
    expect(copySfenBtn).not.toBeNull();
    expect(copyUsiBtn).not.toBeNull();
    expect(pasteBtn).not.toBeNull();

    copySfenBtn!.click();
    await vi.waitFor(() => expect(written.at(-1)?.split(/\s+/).length).toBe(5));
    copyUsiBtn!.click();
    await vi.waitFor(() => expect(written.at(-1)).toContain("position sfen "));
    pasteBtn!.click();
    await vi.waitFor(() =>
      expect(calls.some((c) => c.startsWith("importSfenOrUsi:standard_game:false:position startpos moves 7i7h"))).toBe(true),
    );

    // Open Standard Position Editor and Cancel: `#game-board-stage` must be visible again (never stranded hidden!).
    const stdEditorTab = root.querySelector<HTMLButtonElement>('[data-mode-tab="editor_standard"]');
    expect(stdEditorTab).not.toBeNull();
    stdEditorTab!.click();
    await vi.waitFor(() => expect(root.querySelector("#position-editor-cancel")).not.toBeNull());
    root.querySelector<HTMLButtonElement>("#position-editor-cancel")!.click();
    await vi.waitFor(() =>
      expect(root.querySelector<HTMLElement>("#game-board-stage")?.hidden).toBe(false),
    );

    // Open Mate Position Editor (`createMatePositionEditor`), set single defending white king, and verify Apply is enabled for single-king diagram!
    const mateEditorTab = root.querySelector<HTMLButtonElement>('[data-mode-tab="editor_mate"]');
    expect(mateEditorTab).not.toBeNull();
    mateEditorTab!.click();
    await vi.waitFor(() => expect(root.querySelector("#position-editor-source")).not.toBeNull());
    const source = root.querySelector<HTMLTextAreaElement>("#position-editor-source")!;
    const applyBtn = root.querySelector<HTMLButtonElement>("#position-editor-apply")!;
    source.value = "12/12/12/5k6/12/12/5+R6/12/12/12/12/12 b - 1";
    source.dispatchEvent(new Event("input"));
    expect(applyBtn.disabled).toBe(false);
    applyBtn.click();
    await vi.waitFor(() => expect(calls.some((c) => c.startsWith("applyEditorPosition:mate_problem:"))).toBe(true));

    app.destroy();
  });

  it("preserves sequential settings edits without reverting prior fields and displays localized winner/termination", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    let latestSettings = defaultSettings("ja");
    const finishedSnap = baseSnapshot({
      mode: "human_vs_ai",
      is_live: false,
      match_summary: {
        active: false,
        kind: "human_vs_ai",
        human_side: "black",
        result: "black_win",
        termination: "time_forfeit",
        winner: "black",
      },
    });
    const { backend } = makeFakeBackend({
      settings_status: { status: "ready", settings: latestSettings },
      snapshot: finishedSnap,
    });
    const origUpdate = backend.updateSettings.bind(backend);
    backend.updateSettings = async (next) => {
      latestSettings = next;
      return origUpdate(next);
    };

    const app = await mountDesktopApp(root, backend, {
      reload: vi.fn(),
      readClipboard: async () => "",
      writeClipboard: async () => {},
    });

    // Localized winner and termination reason must be rendered in `#game-termination` (not raw `time_forfeit`).
    const terminationPanel = root.querySelector<HTMLElement>("#game-termination");
    expect(terminationPanel?.hidden).toBe(false);
    expect(root.querySelector("#game-result")?.textContent).toContain("先手");
    expect(root.querySelector("#termination-reason")?.textContent).not.toBe("time_forfeit");

    // Sequential settings edits in `[data-match-settings]`: changing Threads to 4 and then MultiPV to 3 must keep BOTH Threads=4 and MultiPV=3!
    const settingsBox = root.querySelector<HTMLElement>("[data-match-settings]")!;
    const numberInputs = [...settingsBox.querySelectorAll<HTMLInputElement>('input[type="number"]')];
    const threadsInput = numberInputs.find((el) => el.parentElement?.textContent?.includes("Threads"))!;
    threadsInput.value = "4";
    threadsInput.dispatchEvent(new Event("change"));
    await vi.waitFor(() => expect(latestSettings.human_vs_ai.engine_threads).toBe(4));

    const refreshedInputs = [...settingsBox.querySelectorAll<HTMLInputElement>('input[type="number"]')];
    const multipvInput = refreshedInputs.find((el) => el.parentElement?.textContent?.includes("MultiPV"))!;
    multipvInput.value = "3";
    multipvInput.dispatchEvent(new Event("change"));
    await vi.waitFor(() => expect(latestSettings.human_vs_ai.multipv).toBe(3));
    expect(latestSettings.human_vs_ai.engine_threads).toBe(4);

    app.destroy();
  });

  it("opens the rule settings dialog from the sidebar, confirms discarding a dirty kifu on Apply, and updates rule difference chips", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const { backend, calls } = makeFakeBackend({
      settings_status: { status: "ready", settings: defaultSettings("ja") },
      snapshot: baseSnapshot({ is_dirty: true }),
    });

    const app = await mountDesktopApp(root, backend, {
      reload: vi.fn(),
      readClipboard: async () => "",
      writeClipboard: async () => {},
    });

    const editBtn = root.querySelector<HTMLButtonElement>("[data-rule-edit]")!;
    const ruleDialog = root.querySelector<HTMLDialogElement>("[data-rule-dialog]")!;
    const confirmDialog = root.querySelector<HTMLDialogElement>("#confirm-dialog")!;

    editBtn.click();
    expect(ruleDialog.open).toBe(true);
    root.querySelector<HTMLButtonElement>('button[data-rule-preset="lishogi"]')!.click();
    root.querySelector<HTMLButtonElement>("[data-rule-apply]")!.click();

    expect(ruleDialog.open).toBe(false);
    expect(confirmDialog.open).toBe(true);
    expect(calls.some((c) => c.startsWith("setRules:"))).toBe(false);

    root.querySelector<HTMLButtonElement>("#confirm-accept")!.click();
    await vi.waitFor(() => expect(calls).toContain(`setRules:${LISHOGI_CANONICAL}`));
    expect(root.querySelectorAll("[data-rule-summary-chips] [data-rule-difference]")).toHaveLength(5);

    app.destroy();
  });
});
