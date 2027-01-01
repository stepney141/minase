import { boardPanelTemplate, createBoardPanel } from "@stepney141/minase-chushogi-ui/board-panel";
import { createBoardInput, type BoardInput } from "@stepney141/minase-chushogi-ui/board-input";
import { createKifuPanel, kifuTemplate } from "@stepney141/minase-chushogi-ui/kifu-panel";
import { createEvalGraph, evalCardTemplate } from "@stepney141/minase-chushogi-ui/eval-graph";
import { createSearchInfo, searchInfoTemplate } from "@stepney141/minase-chushogi-ui/search-info";
import { createConfirmDialog, confirmDialogTemplate } from "@stepney141/minase-chushogi-ui/confirm-dialog";
import { createPositionEditor, createMatePositionEditor, type PositionDraft } from "@stepney141/minase-chushogi-ui/position-editor";
import { formatStartPosition } from "@stepney141/minase-chushogi-ui/start-position";
import { language, setLanguage, tr } from "@stepney141/minase-chushogi-ui/i18n";
import { getDisplayedPly, type KifuState } from "@stepney141/minase-chushogi-ui/kifu";
import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import { createSoundController, type AudioContextLike } from "./sound";
import { bindWorkspaceShortcuts } from "./shortcuts";
import { createMatePanel, matePanelTemplate } from "./mate-panel";
import { createRuleSelector } from "./rules-ui";
import type { BootstrapDto, ControllerTransitionDto, DesktopBackend, DesktopSettingsDto, NavigationActionDto, SessionSnapshotDto, WorkspaceMode, SearchDisplayDto, PersistedTimeLimitDto, EngineSeatSettingsDto, SeatCode } from "./types";

export interface DesktopAppEnvironment {
  readonly reload: () => void;
  readonly readClipboard: () => Promise<string>;
  readonly writeClipboard: (text: string) => Promise<void>;
  readonly createAudioContext?: () => AudioContextLike | undefined;
}
export interface MountedDesktopApp { destroy(): void }

function message(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "object" && error !== null && "message" in error) return String(error.message);
  return String(error);
}

export async function mountDesktopApp(root: HTMLElement, backend: DesktopBackend, env: DesktopAppEnvironment): Promise<MountedDesktopApp> {
  let cleanup = (): void => {};
  let destroyed = false;
  function report(error: unknown): void {
    const status = root.querySelector<HTMLElement>("[role=alert]");
    if (status) status.textContent = message(error);
  }
  function run(action: () => Promise<void>): void { void action().catch(report); }

  async function mount(boot: BootstrapDto): Promise<void> {
    delete root.dataset.desktopReady;
    if (destroyed) return;
    if (boot.settings_status.status === "corrupted") {
      root.innerHTML = '<section data-settings-recovery><h1>設定ファイルの復旧 / Settings recovery</h1><p data-error></p><p role="alert"></p><button data-recovery-reset>退避して初期設定で起動 / Back up and reset</button><button data-recovery-exit>終了 / Exit</button></section>';
      queryElement("[data-error]", root).textContent = `${boot.settings_status.path}\n${boot.settings_status.message}`;
      queryElement("[data-recovery-reset]", root).addEventListener("click", () => run(async () => mount(await backend.recoverCorruptedSettings())));
      queryElement("[data-recovery-exit]", root).addEventListener("click", () => run(() => backend.exitApp()));
      return;
    }
    if (boot.snapshot === null) throw new Error("Missing session snapshot");
    let snapshot = boot.snapshot;
    let settings = boot.settings_status.settings;
    let initialized: string | undefined;
    try { initialized = language(); } catch { /* Language is initially unset by the shared UI. */ }
    if (initialized === undefined) setLanguage(settings.language);
    else if (initialized !== settings.language) { env.reload(); return; }
    document.documentElement.lang = settings.language;
    const sound = createSoundController(env.createAudioContext, settings.sound_enabled);
    const unlockSound = (): void => { run(() => sound.unlock()); };
    window.addEventListener("pointerdown", unlockSound, {once:true});
    window.addEventListener("keydown", unlockSound, {once:true});
    const modes: readonly [WorkspaceMode, string][] = [
      ["human_vs_ai", tr({ja:"人間対AI",en:"Human vs AI"})],
      ["ai_vs_ai", tr({ja:"AI対AI",en:"AI vs AI"})],
      ["free_play", tr({ja:"自由操作",en:"Free play"})],
      ["analysis", tr({ja:"検討",en:"Analysis"})],
      ["mate", tr({ja:"詰み探索",en:"Mate search"})],
      ["editor_standard", tr({ja:"局面編集",en:"Position editor"})],
      ["editor_mate", tr({ja:"詰み局面編集",en:"Mate diagram"})],
    ];
    const actions = [
      ["new-kifu", tr({ja:"新規",en:"New"})], ["open-kifu", tr({ja:"開く",en:"Open"})],
      ["save-kifu", tr({ja:"保存",en:"Save"})], ["save-kifu-as", tr({ja:"名前を付けて保存",en:"Save as"})],
      ["copy-sfen", tr({ja:"SFENをコピー",en:"Copy SFEN"})], ["copy-usi", tr({ja:"USIをコピー",en:"Copy USI"})],
      ["paste-position", tr({ja:"局面を貼付",en:"Paste position"})],
    ];
    root.innerHTML = `
      <header class="desktop-toolbar"><strong>Minase</strong>
        <nav aria-label="File">${actions.map(([key,label])=>`<button data-action-${key}>${label}</button>`).join("")}</nav>
        <select data-language-select aria-label="Language"><option value="ja">日本語</option><option value="en">English</option></select>
        <label><input type="checkbox" data-sound-toggle>${tr({ja:"効果音",en:"Sound"})}</label>
      </header>
      <nav class="desktop-tabs">${modes.map(([mode,label])=>`<button data-mode-tab="${mode}">${label}</button>`).join("")}</nav>
      <p role="alert" class="desktop-error"></p>
      <main class="desktop-workspace">
        <div class="desktop-board">${boardPanelTemplate()}</div>
        <aside class="desktop-sidebar">
          <section class="card"><div data-match-settings></div><div data-match-controls></div>
            <details><summary>${tr({ja:"規則",en:"Rules"})}</summary><div data-rules></div></details>
          </section>
          <section class="card desktop-analysis-mate" data-analysis-panel hidden>
            <h2>${tr({ja:"リアルタイム検討",en:"Realtime analysis"})}</h2>
            <label>MultiPV <input data-analysis-multipv type="number" min="1" max="32" step="1" required value="3"></label>
            <p data-analysis-status role="status"></p>
            <ol data-analysis-variations></ol>
          </section>
          ${matePanelTemplate()}
          ${kifuTemplate()}${evalCardTemplate()}<div data-match-search>${searchInfoTemplate(["black","white"])}</div>
        </aside>
      </main>${confirmDialogTemplate()}`;
    const q = <T extends HTMLElement = HTMLElement>(selector: string): T => queryElement<T>(selector, root);
    const confirm = createConfirmDialog(root);
    const languageSelect = q<HTMLSelectElement>("[data-language-select]");
    languageSelect.value = settings.language;
    const soundToggle = q<HTMLInputElement>("[data-sound-toggle]");
    soundToggle.checked = settings.sound_enabled;
    const kifuState = (): KifuState => ({
      initialBoardSfen: snapshot.initial_sfen,
      loadedPlyCount: 0,
      entries: snapshot.entries.map(e => ({move:e.usi,boardSfen:e.board_sfen})),
      viewedPly: snapshot.is_live ? null : snapshot.displayed_ply,
    });
    function navigate(action: NavigationActionDto): void { run(async () => render(await backend.navigate(action))); }
    const navigateKifu = (next: KifuState): void => navigate({kind:"select_ply",value:getDisplayedPly(next)});
    let input: BoardInput | undefined;
    let displayedBoardSfen = snapshot.current_sfen;
    const board = createBoardPanel(root, snapshot.current_sfen, "black", (_board,square) => backend.queryDestinations(displayedBoardSfen, square), {
      onMove: (...args) => input?.onMove(...args),
      onSelect: key => input?.onSelect(key),
      onUnselect: key => input?.onUnselect(key),
      movePromotionDialog: (...args) => input?.movePromotionDialog(...args) ?? false,
      forceMovePromotion: (...args) => input?.forceMovePromotion(...args) ?? false,
    }, () => navigate({kind:"live"}));
    board.bindBoardControls();
    function setBoardPosition(sfen: string, lastMove?: string): void {
      displayedBoardSfen = sfen;
      board.setPosition(sfen, lastMove);
    }
    const matePanel = createMatePanel(root, setBoardPosition,
      options => run(async () => {
        render(await backend.startMateSearch(options));
      }),
      () => run(async () => {
        render(await backend.stopMateSearch());
      }),
    );
    const analysisMpv = q<HTMLInputElement>("[data-analysis-multipv]");
    analysisMpv.addEventListener("change", () => {
      if (analysisMpv.reportValidity()) {
        run(async () => render(await backend.setAnalysisMultiPv(analysisMpv.valueAsNumber)));
      }
    });
    const kifu = createKifuPanel(root,kifuState,navigateKifu);
    kifu.bindKifuControls();
    const graph = createEvalGraph(root,kifuState,navigateKifu);
    graph.bindEvalGraphControls();
    const search = createSearchInfo(root,["black","white"]);
    const branchList = document.createElement("div");
    branchList.className = "desktop-branches";
    q(".kifu-card").append(branchList);
    const rules = createRuleSelector(q("[data-rules]"),snapshot.rules, expression => {
      rules.setCanonicalRules(snapshot.rules);
      if (expression === snapshot.rules) return;
      const change = async (confirmed: boolean): Promise<void> => {
        try {
          const next = await backend.setRules(expression, confirmed);
          settings = {...settings, rules: next.rules};
          savedSettings = {...savedSettings, rules: next.rules};
          render(next);
          renderSettings();
        } catch (error) {
          if (!confirmed && typeof error === "object" && error !== null && "kind" in error && error.kind === "confirm_discard_dirty_required") {
            confirmRules();
          } else throw error;
        }
      };
      const confirmRules = (): void => confirm.open({
        title: tr({ja:"規則変更を確認",en:"Confirm rule change"}),
        description: tr({ja:"現在の棋譜を破棄して規則を変更します。",en:"Discard the current game record and change rules."}),
        confirmLabel: tr({ja:"続行",en:"Continue"}),
        onAccept: () => run(() => change(true)),
      });
      if (snapshot.is_dirty || snapshot.entries.length > 0 || snapshot.file_path !== null) confirmRules();
      else run(() => change(false));
    });
    function guard(abort: boolean, discard: boolean, action: (confirmedAbort: boolean, confirmedDiscard: boolean) => Promise<void>): void {
      const active = abort && snapshot.match_summary.active;
      const dirty = discard && snapshot.is_dirty;
      const execute = () => run(async () => { q("[role=alert]").textContent = ""; await action(active,dirty); });
      if (active || dirty) {
        confirm.open({
          title: tr({ja:"操作を確認",en:"Confirm action"}),
          description: [active ? tr({ja:"進行中の対局を中止します。",en:"Abort the active match."}) : "",dirty ? tr({ja:"未保存の変更を破棄します。",en:"Discard unsaved changes."}) : ""].filter(Boolean).join(" "),
          confirmLabel: tr({ja:"続行",en:"Continue"}),onAccept:execute,
        });
      } else execute();
    }
    function replace(discardAction: (confirmed: boolean) => Promise<SessionSnapshotDto | null>): void {
      guard(true,true,async (abort,discard) => {
        if (abort) render(await backend.abortMatch());
        const next = await discardAction(discard || abort);
        if (next) {
          pendingEditorDraft = undefined;
          if (editorMode) closeEditor();
          render(next);
        }
      });
    }
    function newKifu(): void { replace(discard => backend.newKifu(null,discard)); }
    function openKifu(): void { replace(discard => backend.openKifuDialog(discard)); }
    function saveKifu(saveAs: boolean): void { run(async () => { const next = await backend.saveKifuDialog(saveAs); if(next) render(next); }); }
    const click = (selector: string, action: () => void): void => q(selector).addEventListener("click",action);
    click("[data-action-new-kifu]",newKifu);
    click("[data-action-open-kifu]",openKifu);
    click("[data-action-save-kifu]",()=>saveKifu(false));
    click("[data-action-save-kifu-as]",()=>saveKifu(true));
    click("[data-action-copy-sfen]",()=>run(()=>env.writeClipboard(snapshot.current_sfen)));
    click("[data-action-copy-usi]",()=>run(()=>env.writeClipboard(snapshot.usi_position)));
    click("#copy-game",()=>run(()=>env.writeClipboard(snapshot.usi_position)));
    click("[data-action-paste-position]",()=>run(async()=>{
      const text = await env.readClipboard();
      const targetKind = (snapshot.mode === "editor_mate" || snapshot.mode === "mate") ? "mate_problem" : snapshot.mode === "editor_standard" ? "standard_game" : snapshot.diagram_kind;
      replace(discard=>backend.importSfenOrUsi(text,targetKind,discard));
    }));
    for (const [mode] of modes) click(`[data-mode-tab="${mode}"]`,()=>guard(true,false,async abort=>render(await backend.switchMode(mode,abort))));
    languageSelect.addEventListener("change",()=> {
      const next = languageSelect.value === "ja" ? "ja" : "en";
      languageSelect.value = settings.language;
      if (next !== settings.language) guard(true,false,async abort=>{ await backend.setLanguage(next,abort); env.reload(); });
    });
    soundToggle.addEventListener("change",()=>{
      const enabled = soundToggle.checked;
      settings = {...settings, sound_enabled: enabled};
      settingsQueue = settingsQueue.then(async()=>{
        const next = await backend.setSoundEnabled(enabled);
        savedSettings = {...savedSettings, sound_enabled: next.sound_enabled};
        sound.setEnabled(next.sound_enabled);
      }).catch(error => {
        settings = {...settings, sound_enabled: savedSettings.sound_enabled};
        soundToggle.checked = settings.sound_enabled;
        report(error);
      });
    });
    const unbind = bindWorkspaceShortcuts(window,{
      onStepBack:()=>{if(!snapshot.match_summary.active)navigate({kind:"step_back"});},onStepForward:()=>{if(!snapshot.match_summary.active)navigate({kind:"step_forward"});},
      onRoot:()=>{if(!snapshot.match_summary.active)navigate({kind:"root"});},onMainEnd:()=>{if(!snapshot.match_summary.active)navigate({kind:"live"});},
      onNewKifu:newKifu,onOpenKifu:openKifu,onSaveKifu:saveKifu,
    });

    let editorMode: WorkspaceMode | undefined;
    let pendingEditorDraft: PositionDraft | undefined;
    let editorClosing = false;
    let editorSource: string | undefined;
    const editorSlot = q("#position-editor-slot");
    function closeEditor(): void {
      editorClosing = true;
      editorSlot.querySelector<HTMLButtonElement>("#position-editor-cancel")?.click();
      editorClosing = false;
      editorMode = undefined;
      editorSource = undefined;
      editorSlot.hidden = true;
      q("#game-board-stage").hidden = false;
    }
    function renderEditor(): void {
      const mode = snapshot.mode;
      if (mode !== "editor_standard" && mode !== "editor_mate") { pendingEditorDraft = undefined; if(editorMode) closeEditor(); return; }
      const source = snapshot.current_sfen + "\n" + snapshot.rules;
      if (editorMode === mode && editorSource === source && editorSlot.childElementCount) return;
      if (editorMode) closeEditor();
      editorMode = mode;
      editorSource = source;
      editorSlot.hidden = false;
      q("#game-board-stage").hidden = true;
      const factory = mode === "editor_mate" ? createMatePositionEditor : createPositionEditor;
      const kind = mode === "editor_mate" ? "mate_problem" : "standard_game";
      const initial = pendingEditorDraft ?? {startPosition:{baseSfen:snapshot.current_sfen,moves:[]},boardSfen:snapshot.current_sfen,boards:[],canonicalMoves:[]};
      pendingEditorDraft = undefined;
      factory(editorSlot,{
        initial,
        orientation:"black",rules:snapshot.rules,
        preview:async (base,moves,rules)=>{ const p=await backend.previewPosition(base,moves,rules);return {...p,canonicalMoves:p.canonical_moves}; },
        finish:result=>{
          if(editorClosing) return;
          if(result) {
            pendingEditorDraft = result;
            editorMode = undefined;
            renderEditor();
            guard(false,true,async (_,discard)=>{
              try {
                const next = await backend.applyEditorPosition(formatStartPosition({...result.startPosition,moves:result.canonicalMoves}),kind,discard);
                pendingEditorDraft = undefined;
                if (editorMode) closeEditor();
                render(next);
              } catch (error) {
                closeEditor();
                pendingEditorDraft = result;
                renderEditor();
                report(error);
              }
            });
          } else {
            pendingEditorDraft = undefined;
            closeEditor();
            run(async()=>render(await backend.switchMode(snapshot.diagram_kind === "mate_problem" ? "mate" : "free_play",false)));
          }
        },
      });
    }

    let settingsQueue = Promise.resolve();
    let settingsEdit = 0;
    let savedSettings = settings;
    function renderSettings(): void {
      const host = q("[data-match-settings]");
      host.replaceChildren();
      const form = document.createElement("fieldset");
      form.disabled = snapshot.match_summary.active;
      const label = (text:string,control:HTMLElement):void=>{ const el=document.createElement("label");el.append(text,control);form.append(el); };
      function update(next:DesktopSettingsDto): void {
        const edit = ++settingsEdit;
        settings = next;
        renderSettings();
        settingsQueue = settingsQueue.then(async () => {
          const snap = await backend.updateSettings(next);
          savedSettings = {...next, rules: settings.rules};
          render(snap);
          renderSettings();
        }).catch(error => {
          if (edit === settingsEdit) {
            settings = savedSettings;
            renderSettings();
          }
          report(error);
        });
      }
      const numeric = (name:string,value:number,min:number,max:number,change:(value:number)=>void):void=>{
        const control=document.createElement("input");control.type="number";control.value=String(value);control.min=String(min);control.max=String(max);control.step="1";
        control.addEventListener("change",()=>{if(control.checkValidity()) change(control.valueAsNumber);else control.reportValidity();});
        label(name,control);
      };
      function seatSettings(seat:EngineSeatSettingsDto,change:(next:EngineSeatSettingsDto)=>void):void {
        const time=seat.time_limit;
        const choice=document.createElement("select");choice.add(new Option(tr({ja:"固定思考時間",en:"Fixed time"}),"fixed_movetime"));choice.add(new Option(tr({ja:"持ち時間＋秒読み",en:"Byoyomi"}),"byoyomi"));choice.value=time.kind;
        const setTime=(time_limit:PersistedTimeLimitDto)=>change({...seat,time_limit});
        choice.addEventListener("change",()=>setTime(choice.value==="fixed_movetime"?{kind:"fixed_movetime",movetime_ms:1000}:{kind:"byoyomi",main_time_ms:600000,byoyomi_seconds:10}));
        label(tr({ja:"時間設定",en:"Time control"}),choice);
        if(time.kind==="fixed_movetime") numeric("ms",time.movetime_ms,1,999999999,movetime_ms=>setTime({...time,movetime_ms}));
        else {
          numeric(tr({ja:"持ち時間 (ms)",en:"Main time (ms)"}),time.main_time_ms,0,999999999,main_time_ms=>setTime({...time,main_time_ms}));
          numeric(tr({ja:"秒読み (秒)",en:"Byoyomi (s)"}),time.byoyomi_seconds,1,999999,byoyomi_seconds=>setTime({...time,byoyomi_seconds}));
        }
        numeric("Threads",seat.threads,1,256,threads=>change({...seat,threads}));
        numeric("USI_Hash (MiB)",seat.usi_hash_mib,1,65536,usi_hash_mib=>change({...seat,usi_hash_mib}));
        numeric("MultiPV",seat.multipv,1,35856,multipv=>change({...seat,multipv}));
      }
      if(snapshot.mode==="human_vs_ai"){
        const human=settings.human_vs_ai;
        const side=document.createElement("select"); side.add(new Option(tr({ja:"先手",en:"Black"}),"black"));side.add(new Option(tr({ja:"後手",en:"White"}),"white"));side.value=human.human_side;
        side.addEventListener("change",()=>update({...settings,human_vs_ai:{...human,human_side:side.value as SeatCode}}));
        label(tr({ja:"人間の手番",en:"Human side"}),side);
        const ponder=document.createElement("input");ponder.type="checkbox";ponder.checked=human.ponder;ponder.addEventListener("change",()=>update({...settings,human_vs_ai:{...human,ponder:ponder.checked}}));label(tr({ja:"先読み",en:"Ponder"}),ponder);
        seatSettings({...human,threads:human.engine_threads},({threads,time_limit,usi_hash_mib,multipv})=>update({...settings,human_vs_ai:{...human,engine_threads:threads,time_limit,usi_hash_mib,multipv}}));
      } else if(snapshot.mode==="ai_vs_ai") {
        for(const seat of ["black","white"] as const){
          const heading=document.createElement("h3");heading.textContent=seat==="black"?tr({ja:"先手",en:"Black"}):tr({ja:"後手",en:"White"});form.append(heading);
          seatSettings(settings.ai_vs_ai[seat],next=>update({...settings,ai_vs_ai:{...settings.ai_vs_ai,[seat]:next}}));
        }
      }
      if(form.childElementCount) host.append(form);
      const controls=q("[data-match-controls]");controls.replaceChildren();
      const button=(text:string,action:()=>void):void=>{ const b=document.createElement("button");b.textContent=text;b.addEventListener("click",action);controls.append(b); };
      if(snapshot.match_summary.active){
        button(tr({ja:"中止",en:"Abort"}),()=>guard(true,false,async()=>render(await backend.abortMatch())));
        if(snapshot.mode==="human_vs_ai")button(tr({ja:"投了",en:"Resign"}),()=>run(async()=>transition(await backend.resignHuman())));
      } else if(snapshot.mode==="human_vs_ai"||snapshot.mode==="ai_vs_ai"){
        const start=async()=>{ await settingsQueue; render(await (snapshot.mode==="human_vs_ai"?backend.startHumanVsAi(true):backend.startAiVsAi(true))); };
        button(tr({ja:"現在局面から対局",en:"Start from current"}),()=>run(start));
        button(tr({ja:"新規対局",en:"New match"}),()=>replace(async discard=>{render(await backend.newKifu(null,discard));await start();return null;}));
      }
    }
    function searchDisplay(s:SearchDisplayDto){
      return {depth:s.depth??undefined,score:s.score??undefined,nodes:s.nodes??undefined,nps:s.nps??undefined,variations:s.variations.map(v=>({...v,score:v.score??undefined}))};
    }
    function transition(t:ControllerTransitionDto):void { render(t.snapshot); if(t.sound)run(()=>sound.play(t.sound!)); }
    function render(next:SessionSnapshotDto):void {
      if (next.revision < snapshot.revision) return;
      const previous=snapshot;
      if (previous.mode !== next.mode) pendingEditorDraft = undefined;
      snapshot=next;
      for(const [mode] of modes) q(`[data-mode-tab="${mode}"]`).setAttribute("aria-pressed",String(mode===snapshot.mode));
      const state=kifuState();
      board.render(state);
      if (snapshot.match_summary.active) q("#board-history").hidden = true;
      const lastMove=snapshot.entries[snapshot.displayed_ply-1]?.usi;
      if (!input || previous.current_sfen!==snapshot.current_sfen || previous.rules!==snapshot.rules || previous.usi_position!==snapshot.usi_position || previous.current_node!==snapshot.current_node || previous.mode!==snapshot.mode || previous.match_summary.active!==snapshot.match_summary.active || (previous.analysis.kind === "terminal") !== (snapshot.analysis.kind === "terminal")) {
        input?.endTurn();
        setBoardPosition(snapshot.current_sfen,lastMove);
        input=createBoardInput({boardView:board.boardView,humanSeat:snapshot.side_to_move,submit:move=>run(async()=>transition(await backend.playMove(move))),currentBoard:()=>({sfen:snapshot.current_sfen,lastMove:snapshot.entries[snapshot.displayed_ply-1]?.usi}),onSecondStepChange:state=>board.renderSecondStep(state)});
        if(snapshot.mode==="free_play" || (snapshot.mode==="analysis" && snapshot.analysis.kind !== "terminal") || (snapshot.mode==="human_vs_ai"&&snapshot.match_summary.active&&snapshot.match_summary.human_side===snapshot.side_to_move))input.beginTurn(snapshot.legal_moves);
      }
      const {result, termination} = snapshot.match_summary;
      const finished = result !== null || termination !== null;
      const results: Record<string, {ja:string;en:string}> = {
        black_win:{ja:"先手の勝ち",en:"Black wins"}, white_win:{ja:"後手の勝ち",en:"White wins"}, draw:{ja:"引き分け",en:"Draw"},
      };
      const reasons: Record<string, {ja:string;en:string}> = {
        time_forfeit:{ja:"時間切れ",en:"Time forfeit"}, resign:{ja:"投了",en:"Resignation"},
        checkmate:{ja:"詰み",en:"Checkmate"}, royal_capture:{ja:"王駒捕獲",en:"Royal capture"},
        exhaustion:{ja:"駒枯れ",en:"Exhaustion"}, bare_king:{ja:"裸玉",en:"Bare king"},
        repetition_draw:{ja:"千日手",en:"Repetition draw"}, perpetual_attack_loss:{ja:"連続王手等の反則負け",en:"Perpetual attack loss"},
        max_plies:{ja:"手数上限",en:"Move limit"}, aborted:{ja:"中止",en:"Aborted"},
      };
      const resultText = result && results[result] ? tr(results[result]) : "";
      const reasonText = termination && reasons[termination] ? tr(reasons[termination]) : "";
      q("#game-termination").hidden = !finished;
      q("#game-result").textContent = resultText;
      q("#termination-reason").textContent = reasonText;
      for(const seat of ["black","white"] as const){
        const clock = snapshot.clock;
        const ms = clock ? clock[seat==="black"?"black_display_ms":"white_display_ms"] : 0;
        const fixed = clock?.[seat==="black"?"black_fixed":"white_fixed"];
        q(`#${seat}-clock`).textContent=clock ? fixed ? `${ms} ms` : `${Math.ceil(ms/1000)} s` : "";
        const activity = q(`#${seat}-activity`);
        activity.hidden = finished || snapshot.side_to_move!==seat;
        activity.textContent=activity.hidden?"":tr({ja:"手番",en:"Turn"});
        q(`#${seat}-engine-name`).textContent=snapshot.mode==="free_play"||snapshot.match_summary.human_side===seat?tr({ja:"人間",en:"Human"}):"Minase";
      }
      q("#status-heading").textContent=finished?(resultText || reasonText):(snapshot.match_summary.active?tr({ja:"対局中",en:"Playing"}):tr({ja:"現在局面",en:"Current position"}));
      kifu.render(state,snapshot.entries.map(e=>e.usi));
      graph.render(snapshot.entries.map(e=>e.eval_for_graph??undefined),state);
      search.render({black:searchDisplay(snapshot.search_black),white:searchDisplay(snapshot.search_white)});
      q("[data-match-search]").hidden = snapshot.mode === "analysis" || snapshot.mode === "mate";
      q("[data-analysis-panel]").hidden = snapshot.mode !== "analysis";
      const analysis = snapshot.analysis;
      const analysisStatus = q("[data-analysis-status]");
      const variations = q("[data-analysis-variations]");
      variations.replaceChildren();
      if (analysis.kind === "running") {
        if (previous.analysis.kind !== "running" || previous.analysis.multipv !== analysis.multipv || document.activeElement !== analysisMpv) analysisMpv.value = String(analysis.multipv);
        const turn = analysis.side_to_move === "black" ? tr({ja:"先手",en:"Black"}) : tr({ja:"後手",en:"White"});
        const played = analysis.played_move === null ? "" : ` · ${tr({ja:"棋譜の着手",en:"Played move"})} ${analysis.played_move}`;
        analysisStatus.textContent = `${tr({ja:"探索中",en:"Searching"})} · ${analysis.target_ply} · ${turn}${played} · ${analysis.search.depth ?? "–"} depth · ${analysis.search.nodes ?? "–"} nodes · ${analysis.search.nps ?? "–"} nps`;
        for (const variation of analysis.search.variations) {
          const line = document.createElement("li");
          line.value = variation.rank;
          line.textContent = `${variation.score ?? "–"} · ${variation.pv}`;
          variations.append(line);
        }
      } else if (analysis.kind === "terminal") {
        analysisStatus.textContent = `${tr({ja:"終局",en:"Terminal"})} · ${reasons[analysis.reason] ? tr(reasons[analysis.reason]) : analysis.reason}`;
      } else analysisStatus.textContent = "";
      matePanel.render(snapshot);
      branchList.replaceChildren();
      if(snapshot.branches_at_current.length>1)for(const branch of snapshot.branches_at_current){
        const button=document.createElement("button");button.dataset.branchNode=String(branch.node);button.textContent=branch.usi;button.setAttribute("aria-pressed",String(branch.is_selected));button.addEventListener("click",()=>navigate({kind:"select_node",value:branch.node}));branchList.append(button);
      }
      rules.setCanonicalRules(snapshot.rules);
      rules.setDisabled(snapshot.match_summary.active);
      if(previous.mode!==snapshot.mode||previous.match_summary.active!==snapshot.match_summary.active||!q("[data-match-controls]").childElementCount)renderSettings();
      renderEditor();
    }
    render(snapshot);
    const unsubscribe=await backend.subscribeState(transition);
    const unsubscribeError = await backend.subscribeError(report);
    const unsubscribeClose = await backend.subscribeCloseRequested(() => {
      if (q<HTMLDialogElement>("#confirm-dialog").open) confirm.close();
      confirm.open({
        title: tr({ja:"終了を確認",en:"Confirm exit"}),
        description: tr({ja:"進行中の対局や未保存の変更を破棄して終了します。",en:"Exit and discard any active match or unsaved changes."}),
        confirmLabel: tr({ja:"終了",en:"Exit"}),
        onAccept: () => run(() => backend.exitApp()),
      });
    });
    root.dataset.desktopReady = "true";
    if (snapshot.mode === "analysis" && snapshot.analysis.kind === "inactive") run(async () => render(await backend.switchMode("analysis", false)));
    cleanup=()=>{
      delete root.dataset.desktopReady;
      unsubscribe(); unsubscribeError(); unsubscribeClose(); unbind();
      window.removeEventListener("pointerdown", unlockSound);
      window.removeEventListener("keydown", unlockSound);
      matePanel.destroy(); closeEditor(); board.boardView.destroy();
    };
  }
  await mount(await backend.bootstrap());
  return {destroy(){destroyed=true;cleanup();root.replaceChildren();}};
}
