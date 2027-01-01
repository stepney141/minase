import { buildAnalysisTarget, DEFAULT_ANALYSIS_MULTIPV, effectiveAnalysisMultiPvMax } from "@stepney141/minase-chushogi-ui/analysis";
import { createAnalysisPanel, type AnalysisPanelView } from "@stepney141/minase-chushogi-ui/analysis-panel";
import { createBoardInput, type BoardInput } from "@stepney141/minase-chushogi-ui/board-input";
import { boardPanelTemplate, createBoardPanel } from "@stepney141/minase-chushogi-ui/board-panel";
import { confirmDialogTemplate, createConfirmDialog } from "@stepney141/minase-chushogi-ui/confirm-dialog";
import { createConnectionLog, logPanelTemplate, type ConnectionLogView } from "@stepney141/minase-chushogi-ui/connection-log";
import { createConnectionLogs } from "@stepney141/minase-chushogi-ui/connection-logs";
import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import { createEvalGraph } from "@stepney141/minase-chushogi-ui/eval-graph";
import { formatGameCopyText } from "@stepney141/minase-chushogi-ui/game-copy";
import { describeGame } from "@stepney141/minase-chushogi-ui/game-summary";
import { createGameTabs, gameTabsTemplate } from "@stepney141/minase-chushogi-ui/game-tabs";
import { tr } from "@stepney141/minase-chushogi-ui/i18n";
import {
  appendKifuEntry,
  createKifuFromStartPosition,
  getDisplayedBoardSfen,
  getDisplayedLastMove,
  isViewingLivePosition,
  viewRecordedSearches,
  viewLivePosition,
  viewKifuPly,
  type KifuState,
} from "@stepney141/minase-chushogi-ui/kifu";
import { createKifuPanel } from "@stepney141/minase-chushogi-ui/kifu-panel";
import type { PositionDraft } from "@stepney141/minase-chushogi-ui/position-editor";
import type { PositionPreview } from "@stepney141/minase-chushogi-ui/position-preview";
import { formatRulesExpression, parseCanonicalRules } from "@stepney141/minase-chushogi-ui/rules";
import { createSearchInfoBySeat, updateSearchInfo, type SearchInfoBySeat } from "@stepney141/minase-chushogi-ui/search-display";
import { createSearchInfo, searchInfoTemplate, type SearchInfoView } from "@stepney141/minase-chushogi-ui/search-info";
import type { Seat } from "@stepney141/minase-chushogi-ui/seat";
import { INITIAL_START_POSITION } from "@stepney141/minase-chushogi-ui/start-position";
import { createStatusCard } from "@stepney141/minase-chushogi-ui/status-card";
import { fetchDestinations } from "../shared/destinations";
import { createHeader, headerTemplate } from "../shared/header";
import { fetchPositionPreview } from "../shared/position-preview";
import { createWorkerSession } from "../shared/worker-session";
import {
  createSettingsPanel,
  settingsFieldsTemplate,
} from "../shared/settings-panel";
import {
  applyEngineInputs,
  createDefaultGameSettings,
  declaredSettingsDefaults,
  effectiveSeatLimits,
  rememberEngineInputs,
} from "../shared/state";
import type { EngineAssignment, EngineEntry } from "../shared/engines";
import type { AnalysisSnapshot, GameSnapshot } from "../shared/game";
import type { WorkerSession } from "../shared/worker-session";
import type { SettingsDraft, SettingsPanel } from "../shared/settings-panel";
import type { EngineInputs } from "../shared/state";
import type { GameSettings } from "../shared/types";

export function mountHumanVsAiPage(
  root: HTMLDivElement,
  engines: readonly EngineEntry[],
  initialRules: string,
): void {
  const availableEngineNames = engines.map((engine) => engine.name);
  const firstEngineName = availableEngineNames[0];
  if (firstEngineName === undefined) {
    throw new Error(tr({ ja: "人間対AIにはUSIエンジンが必要です。", en: "Human vs AI needs a USI engine." }));
  }
  let engineName = firstEngineName;
  let humanSeat: Seat = "black";
  let engineSeat = opposite(humanSeat);
  let assignment: EngineAssignment = { [engineSeat]: engineName };
  let inputs: EngineInputs = {};
  let startDraft: PositionDraft = {
    startPosition: INITIAL_START_POSITION,
    boardSfen: INITIAL_START_POSITION.baseSfen,
    boards: [],
    canonicalMoves: [],
  };
  let settings: GameSettings = createDefaultGameSettings(initialRules, engineSeat);
  let searchInfo: SearchInfoBySeat = createSearchInfoBySeat();
  let kifu = createKifuFromStartPosition(startDraft.startPosition, startDraft.boards);
  let isGameKifu = false;
  let gameSnapshot: GameSnapshot | undefined;
  let gameRuleSet: string | undefined;
  let startDraftRuleSet: string | undefined;
  let editingPosition = false;
  let analysisActive = false;
  let analysisMultiPv = DEFAULT_ANALYSIS_MULTIPV;
  let analysisMultiPvMax = effectiveAnalysisMultiPvMax();
  let analysisSnapshot: AnalysisSnapshot = { active: false, run: { kind: "idle" } };
  let ruleValidationRevision = 0;
  let rematchValidationRevision = 0;
  let ruleValidationPending = false;
  let ruleValidationError: string | undefined;
  let declaredSettingsInitialized = false;
  let engineNames = namesForSeats(humanSeat);
  let sessionVersion = 0;
  let session: WorkerSession | undefined;
  let settingsPanel: SettingsPanel;
  let searchInfoView: SearchInfoView;
  let analysisPanel: AnalysisPanelView;
  let connectionLog: ConnectionLogView;
  let boardInput: BoardInput;

  root.innerHTML = `
  <main class="app-shell">
    ${headerTemplate()}
    ${confirmDialogTemplate()}
    <div class="workspace">
      ${boardPanelTemplate()}
      <aside class="side-column" aria-label="${tr({ ja: "対局情報", en: "Game information" })}">
        ${gameTabsTemplate()}
      </aside>
    </div>
  </main>
`;

  const header = createHeader(root);
  const statusCard = createStatusCard(root);
  const confirmDialog = createConfirmDialog(root);
  const settingsSlot = queryElement<HTMLDivElement>("#settings-slot", root);
  const searchSlot = queryElement<HTMLDivElement>("#search-slot", root);
  const logSlot = queryElement<HTMLDivElement>("#log-slot", root);
  const boardPanel = createBoardPanel(
    root,
    getDisplayedBoardSfen(kifu),
    humanSeat,
    fetchDestinations,
    {
      onMove(orig, dest, promote): void {
        boardInput.onMove(orig, dest, promote);
      },
      onSelect(key): void {
        boardInput.onSelect(key);
      },
      onUnselect(key): void {
        boardInput.onUnselect(key);
      },
      movePromotionDialog(orig, dest): boolean {
        return boardInput.movePromotionDialog(orig, dest);
      },
      forceMovePromotion(orig, dest): boolean {
        return boardInput.forceMovePromotion(orig, dest);
      },
    },
    () => navigateTo(viewLivePosition(kifu)),
  );

  function navigateTo(nextKifu: KifuState): void {
    kifu = nextKifu;
    boardPanel.setPosition(
      getDisplayedBoardSfen(kifu),
      getDisplayedLastMove(kifu),
    );
    renderKifu();
    renderSearch();
    if (analysisActive) syncAnalysis();
  }

  const kifuPanel = createKifuPanel(root, () => kifu, navigateTo);
  const evalGraph = createEvalGraph(root, () => kifu, navigateTo);
  const gameTabs = createGameTabs(root, () => {
    evalGraph.resize();
    kifuPanel.revealDisplayed();
  });

  boardPanel.bindBoardControls();
  kifuPanel.bindKifuControls();
  evalGraph.bindEvalGraphControls();
  statusCard.bindCopyButton(() =>
    formatGameCopyText({
      ruleSet: settings.ruleSet,
      startPosition: settings.startPosition,
      engineNames,
      summary: describeGame(gameSnapshot),
      moves: gameSnapshot?.moves ?? [],
    }),
  );

  boardInput = makeBoardInput();
  mountSeatDependentViews();
  openSession();
  renderAll();
  setInterval(renderClocks, 100);

  function makeBoardInput(): BoardInput {
    return createBoardInput({
      boardView: boardPanel.boardView,
      humanSeat,
      submit(usi): void {
        requireSession().controller.submitHumanMove(usi);
      },
      currentBoard(): { sfen: string; lastMove?: string } {
        return {
          sfen: getDisplayedBoardSfen(kifu),
          lastMove: getDisplayedLastMove(kifu),
        };
      },
      onSecondStepChange: boardPanel.renderSecondStep,
    });
  }

  function mountSeatDependentViews(draft?: SettingsDraft): void {
    const mode = {
      humanSeat,
      engineNames: availableEngineNames,
      assignment,
    };
    settingsSlot.innerHTML = settingsFieldsTemplate(mode);
    settingsPanel = createSettingsPanel(settingsSlot, mode, initialRules, draft);
    settingsPanel.bindEngineSelects((_seat, name) => changeEngine(name));
    settingsPanel.setStartPosition(startDraft.startPosition);
    settingsPanel.bindStartPositionEditor(editStartPosition);
    settingsPanel.bindAnalysisSettingsChange((kind) => {
      if (kind === "rules" && !isGameKifu) void revalidateLoadedMoves();
      if (kind === "engine" && analysisActive) syncAnalysis();
    });
    settingsPanel.bindSettingsForm(() => startDraft.startPosition, (nextSettings) => {
      try {
        if (!isGameKifu) {
          if (ruleValidationPending) throw new Error(checkingRulesMessage());
          if (ruleValidationError !== undefined) throw new Error(ruleValidationError);
        }
        const nextRuleSet = formatRulesExpression(parseCanonicalRules(nextSettings.ruleSet));
        if (isGameKifu && startDraft.startPosition.moves.length > 0 && startDraftRuleSet !== nextRuleSet) {
          void revalidateAndStartRematch(nextSettings, nextRuleSet);
          return;
        }
        beginGame(nextSettings, nextRuleSet);
      } catch (error: unknown) {
        const message = error instanceof Error ? error.message : String(error);
        settingsPanel.setStatus(tr({ ja: `対局を開始できません: ${message}`, en: `Cannot start the game: ${message}` }), true);
      }
    });
    settingsPanel.bindHumanControls({
      resign: () => confirmDialog.open({
        title: tr({ ja: "投了しますか？", en: "Resign the game?" }),
        description: tr({ ja: "この対局は相手の勝ちになります。", en: "Your opponent will win this game." }),
        confirmLabel: tr({ ja: "投了", en: "Resign" }),
        onAccept: () => requireSession().controller.resign(),
      }),
      changeHumanSeat: (seat) => changeHumanSeat(seat),
    });

    const engineSeats = [engineSeat];
    searchSlot.innerHTML = searchInfoTemplate(engineSeats, { analysis: true });
    searchInfoView = createSearchInfo(searchSlot, engineSeats, { analysis: true });
    analysisPanel = createAnalysisPanel(searchSlot, {
      onToggle(active): void {
        analysisActive = active;
        if (active) syncAnalysis();
        else requireSession().controller.stopAnalysis();
      },
      onMultiPvChange(multiPv): void {
        if (analysisMultiPv === multiPv) return;
        analysisMultiPv = multiPv;
        if (analysisActive) syncAnalysis();
        else renderAnalysis();
      },
    });
    logSlot.innerHTML = logPanelTemplate(engineSeats);
    queryElement<HTMLDetailsElement>(".log-panel", logSlot).open = true;
    connectionLog = createConnectionLog(logSlot, engineSeats);
    connectionLog.render(createConnectionLogs());
  }

  function editStartPosition(rules: string): void {
    rematchValidationRevision += 1;
    editingPosition = true;
    analysisActive = false;
    requireSession().controller.stopAnalysis();
    boardPanel.editPosition({
      initial: startDraft,
      rules,
      preview: fetchPositionPreview,
      finish(result): void {
        const { ruleSet } = settingsPanel.readAnalysisConfig();
        if (result !== undefined && result !== startDraft) {
          ruleValidationRevision += 1;
          ruleValidationPending = false;
          ruleValidationError = undefined;
          gameRuleSet = undefined;
          startDraft = result;
          startDraftRuleSet = result.startPosition.moves.length > 0
            ? formatRulesExpression(parseCanonicalRules(rules))
            : undefined;
          settingsPanel.setStartPosition(startDraft.startPosition);
          resetKifu(false);
          renderKifu(true);
          renderSearch();
          if (startDraftRuleSet !== undefined && startDraftRuleSet !== ruleSet) {
            void revalidateLoadedMoves();
          }
        } else if (result === startDraft && isGameKifu) {
          gameRuleSet = undefined;
          resetKifu(false);
          renderKifu(true);
          renderSearch();
          if (startDraft.startPosition.moves.length > 0 && startDraftRuleSet !== ruleSet) {
            void revalidateLoadedMoves();
          }
        } else {
          boardPanel.render(kifu);
        }
        gameTabs.select("settings");
        editingPosition = false;
        settingsPanel.setEditingPosition(false);
        renderAnalysis();
      },
    });
    boardPanel.render(kifu);
    settingsPanel.setEditingPosition(true);
    queryElement<HTMLButtonElement>("#position-editor-move", root).focus();
  }

  function openSession(): void {
    const engine = engines.find(({ name }) => name === engineName);
    if (engine === undefined) throw new Error(tr({ ja: `評価関数が見つかりません: ${engineName}`, en: `Evaluation function not found: ${engineName}` }));
    const version = ++sessionVersion;
    session = createWorkerSession(
      engineSeat,
      engine.evaluation,
      initialRules,
      {
        changed(snapshot): void {
          if (version === sessionVersion) {
            applyGameSnapshot(snapshot);
          }
        },
        searchInfo(seat, update): void {
          if (version !== sessionVersion) {
            return;
          }
          searchInfo = updateSearchInfo(searchInfo, seat, update);
          if (isViewingLivePosition(kifu)) renderSearch();
        },
        analysisChanged(snapshot): void {
          if (version === sessionVersion) applyAnalysisSnapshot(snapshot);
        },
        connectionLogsChanged(logs): void {
          if (version === sessionVersion) {
            connectionLog.render(logs);
          }
        },
        connectionStateChanged(text, error): void {
          if (version === sessionVersion) {
            header.render(text, error);
          }
        },
      },
      Date.now,
    );
  }

  function changeHumanSeat(nextHumanSeat: Seat): void {
    if (nextHumanSeat === humanSeat) {
      return;
    }

    resetSession(nextHumanSeat, engineName);
  }

  function changeEngine(nextEngineName: string): void {
    if (nextEngineName === engineName) {
      return;
    }
    resetSession(humanSeat, nextEngineName);
  }

  function resetSession(nextHumanSeat: Seat, nextEngineName: string): void {
    const draft = settingsPanel.readDraft();
    const rulesChangedSinceGame = isGameKifu && startDraft.startPosition.moves.length > 0 && draft.rules !== startDraftRuleSet;
    if (declaredSettingsInitialized) {
      inputs = rememberEngineInputs(
        inputs, assignment, settingsPanel.readSeatInputs(), [engineSeat],
      );
    }
    sessionVersion += 1;
    rematchValidationRevision += 1;
    analysisActive = false;
    analysisSnapshot = { active: false, run: { kind: "idle" } };
    session?.close();
    session = undefined;
    boardInput.endTurn();
    if (humanSeat !== nextHumanSeat) boardPanel.setOrientation(nextHumanSeat);

    humanSeat = nextHumanSeat;
    engineName = nextEngineName;
    engineSeat = opposite(humanSeat);
    assignment = { [engineSeat]: engineName };
    settings = createDefaultGameSettings(initialRules, engineSeat);
    searchInfo = createSearchInfoBySeat();
    gameSnapshot = undefined;
    gameRuleSet = undefined;
    declaredSettingsInitialized = false;
    engineNames = namesForSeats(humanSeat);
    resetKifu(false);
    boardInput = makeBoardInput();
    mountSeatDependentViews(draft);
    openSession();
    renderAll(true);
    if (rulesChangedSinceGame) void revalidateLoadedMoves();
  }

  function applyGameSnapshot(snapshot: GameSnapshot): void {
    const starting = snapshot.phase === "starting" && gameSnapshot?.phase !== "starting";
    if (snapshot.phase !== gameSnapshot?.phase &&
        (snapshot.phase === "finished" || snapshot.phase === "stopped")) {
      confirmDialog.close();
    }
    if (starting) {
      resetKifu(true);
      searchInfo = createSearchInfoBySeat();
    }
    gameSnapshot = snapshot;
    analysisMultiPvMax = effectiveAnalysisMultiPvMax(effectiveSeatLimits(snapshot.engines[engineSeat]).multiPv);
    analysisMultiPv = Math.min(analysisMultiPv, analysisMultiPvMax);
    engineNames = {
      black:
        humanSeat === "black"
          ? YOU
          : snapshot.engines[engineSeat].name ?? UNKNOWN,
      white:
        humanSeat === "white"
          ? YOU
          : snapshot.engines[engineSeat].name ?? UNKNOWN,
    };
    initializeDeclaredSettings(snapshot);

    if (isGameKifu) updateGameKifu(snapshot);
    renderClocks();
    renderAll(starting);
    if (starting) gameTabs.selectPlayTab();
  }

  function updateGameKifu(snapshot: GameSnapshot): void {
    for (
      let index = kifu.entries.length - kifu.loadedPlyCount;
      index < snapshot.boardSnapshots.length;
      index += 1
    ) {
      const move = snapshot.moves[index];
      const board = snapshot.boardSnapshots[index];
      if (move === undefined || board === undefined) {
        throw new Error(tr({
          ja: `棋譜${kifu.loadedPlyCount + index + 1}手目の盤面スナップショットがありません。`,
          en: `No board snapshot for move ${kifu.loadedPlyCount + index + 1} of the game record.`,
        }));
      }
      kifu = appendKifuEntry(kifu, move, board);
    }
    if (
      isViewingLivePosition(kifu) &&
      snapshot.currentBoard !== undefined &&
      (snapshot.phase === "playing" || snapshot.boardSnapshots.length > 0) &&
      snapshot.boardSnapshots.length === snapshot.moves.length
    ) {
      boardPanel.setPosition(snapshot.currentBoard, getDisplayedLastMove(kifu));
    }
  }

  function initializeDeclaredSettings(snapshot: GameSnapshot): void {
    if (snapshot.phase !== "ready" || declaredSettingsInitialized) {
      return;
    }
    settings = applyEngineInputs(
      declaredSettingsDefaults(snapshot.engines[engineSeat], engineSeat), assignment, inputs,
    );
    settingsPanel.initializeDeclaredSettings(settings);
    declaredSettingsInitialized = true;
  }

  function renderSearch(): void {
    searchInfoView.render(
      searchInfo,
      viewRecordedSearches(isGameKifu ? gameSnapshot?.searches ?? [] : [], kifu),
    );
  }

  function analysisEnabled(): boolean {
    return isGameKifu && !editingPosition && gameSnapshot !== undefined && gameSnapshot.engineUsable &&
      gameSnapshot.engines[engineSeat].handshakeComplete &&
      gameSnapshot.phase === "finished";
  }

  function renderAnalysis(): void {
    const afterGame = isGameKifu && gameSnapshot?.phase === "finished";
    analysisPanel.render({
      ...analysisSnapshot,
      enabled: analysisEnabled(),
      controlsHidden: !afterGame,
      disabledReason: !afterGame
        ? tr({
            ja: "局面解析は対局終了後に利用できます。",
            en: "Position analysis is available after the game.",
          })
        : undefined,
      multiPv: analysisMultiPv,
      multiPvMax: analysisMultiPvMax,
    });
    searchInfoView.setLiveAnalysisActive(analysisSnapshot.active);
  }

  function applyAnalysisSnapshot(snapshot: AnalysisSnapshot): void {
    analysisActive = snapshot.active;
    analysisSnapshot = snapshot;
    renderAnalysis();
  }

  function beginGame(nextSettings: GameSettings, nextRuleSet: string): void {
    const previousSettings = settings;
    const previousGameRuleSet = gameRuleSet;
    const previousAnalysisActive = analysisActive;
    try {
      rematchValidationRevision += 1;
      gameRuleSet = nextRuleSet;
      settings = { ...nextSettings, ruleSet: nextRuleSet };
      analysisActive = false;
      requireSession().controller.startGame(settings, startDraft.boardSfen.split(" ", 2).join(" "));
      settingsPanel.setStatus(tr({ ja: "対局を開始しました。", en: "The game has started." }), false);
    } catch (error: unknown) {
      settings = previousSettings;
      gameRuleSet = previousGameRuleSet;
      analysisActive = previousAnalysisActive;
      throw error;
    }
  }

  async function revalidateAndStartRematch(nextSettings: GameSettings, nextRuleSet: string): Promise<void> {
    const revision = ++rematchValidationRevision;
    const version = sessionVersion;
    const draft = startDraft;
    const { baseSfen, moves } = draft.startPosition;
    settingsPanel.setStatus(checkingRulesMessage(), false);
    let preview: PositionPreview;
    try {
      preview = await fetchPositionPreview(baseSfen, moves, nextRuleSet);
    } catch (error: unknown) {
      if (revision !== rematchValidationRevision || version !== sessionVersion || draft !== startDraft) return;
      const message = error instanceof Error ? error.message : String(error);
      settingsPanel.setStatus(tr({ ja: `対局を開始できません: ${message}`, en: `Cannot start the game: ${message}` }), true);
      return;
    }
    if (revision !== rematchValidationRevision || version !== sessionVersion || draft !== startDraft || editingPosition || !isGameKifu) {
      return;
    }
    startDraft = { ...draft, boardSfen: preview.sfen, boards: preview.boards, canonicalMoves: preview.canonicalMoves };
    startDraftRuleSet = nextRuleSet;
    try {
      beginGame(nextSettings, nextRuleSet);
    } catch (error: unknown) {
      const message = error instanceof Error ? error.message : String(error);
      settingsPanel.setStatus(tr({ ja: `対局を開始できません: ${message}`, en: `Cannot start the game: ${message}` }), true);
    }
  }

  function syncAnalysis(): void {
    if (!analysisEnabled()) return;
    const config = settingsPanel.readAnalysisConfig();
    if (gameRuleSet === undefined) throw new Error("The recorded game is missing its rule set.");
    const target = buildAnalysisTarget(kifu, displayedMoves(), startDraft.canonicalMoves);
    requireSession().controller.startAnalysis({ ...config, ruleSet: gameRuleSet, multiPv: analysisMultiPv, target });
  }

  async function revalidateLoadedMoves(): Promise<void> {
    const revision = ++ruleValidationRevision;
    const draft = startDraft;
    const { baseSfen, moves } = draft.startPosition;
    const { ruleSet } = settingsPanel.readAnalysisConfig();
    ruleValidationError = undefined;
    ruleValidationPending = moves.length > 0;
    if (!ruleValidationPending) return;

    function isCurrent(): boolean {
      return revision === ruleValidationRevision && !isGameKifu && startDraft === draft &&
        settingsPanel.readAnalysisConfig().ruleSet === ruleSet;
    }

    let preview: PositionPreview;
    try {
      preview = await fetchPositionPreview(baseSfen, moves, ruleSet);
    } catch (error: unknown) {
      if (!isCurrent()) return;
      ruleValidationPending = false;
      ruleValidationError = error instanceof Error ? error.message : String(error);
      return;
    }
    if (!isCurrent()) return;
    ruleValidationPending = false;
    startDraft = { ...draft, boardSfen: preview.sfen, boards: preview.boards, canonicalMoves: preview.canonicalMoves };
    startDraftRuleSet = formatRulesExpression(parseCanonicalRules(ruleSet));
    const updatedKifu = createKifuFromStartPosition(startDraft.startPosition, startDraft.boards);
    navigateTo(kifu.viewedPly === null ? updatedKifu : viewKifuPly(updatedKifu, kifu.viewedPly));
  }

  function renderAll(resetScroll = false): void {
    settingsPanel.render(settings, gameSnapshot);
    header.setLanguageSwitchEnabled(gameSnapshot?.phase !== "starting" && gameSnapshot?.phase !== "playing");
    statusCard.render({ engineNames, snapshot: gameSnapshot });
    if (isViewingLivePosition(kifu)) renderSearch();
    renderAnalysis();
    renderKifu(resetScroll);
  }

  function renderClocks(): void {
    const clock = gameSnapshot?.clock;
    if (clock === undefined) {
      statusCard.renderClocks(undefined, Date.now());
      return;
    }
    statusCard.renderClocks(clock, Date.now());
  }

  function syncBoardInput(): void {
    const legalMoves = gameSnapshot?.legalMoves;
    if (isGameKifu && legalMoves !== undefined && isViewingLivePosition(kifu)) {
      boardInput.beginTurn(legalMoves);
    } else {
      boardInput.endTurn();
    }
  }

  function resetKifu(forGame: boolean): void {
    kifu = createKifuFromStartPosition(startDraft.startPosition, startDraft.boards);
    isGameKifu = forGame;
    boardPanel.setPosition(getDisplayedBoardSfen(kifu), getDisplayedLastMove(kifu));
  }

  function displayedMoves(): readonly string[] {
    const loadedMoves = startDraft.startPosition.moves;
    return isGameKifu && gameSnapshot !== undefined
      ? [...loadedMoves, ...gameSnapshot.moves]
      : loadedMoves;
  }

  function renderKifu(resetScroll = false): void {
    boardPanel.render(kifu);
    kifuPanel.render(kifu, displayedMoves(), resetScroll);
    evalGraph.render(isGameKifu ? gameSnapshot?.evals ?? [] : [], kifu);
    syncBoardInput();
  }

  function requireSession(): WorkerSession {
    if (session === undefined) {
      throw new Error(tr({ ja: "エンジンのセッションがありません。", en: "No engine session." }));
    }
    return session;
  }
}

const YOU = tr({ ja: "あなた", en: "You" });
const UNKNOWN = tr({ ja: "未取得", en: "Unknown" });

function checkingRulesMessage(): string {
  return tr({ ja: "選択した規則で読み込み棋譜を確認中です。", en: "Checking the loaded moves under the selected rules." });
}

function namesForSeats(humanSeat: Seat): Readonly<Record<Seat, string>> {
  return humanSeat === "black"
    ? { black: YOU, white: UNKNOWN }
    : { black: UNKNOWN, white: YOU };
}

function opposite(seat: Seat): Seat {
  return seat === "black" ? "white" : "black";
}
