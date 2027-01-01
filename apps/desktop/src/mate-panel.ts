import { tr } from "@stepney141/minase-chushogi-ui/i18n";
import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import type { MateSearchOptionsDto, MateStatusDto, SessionSnapshotDto } from "./types";

const noteLabels: Record<string, {ja: string; en: string}> = {
  variation: {ja: "変化", en: "Variation"},
  final_reply_variation: {ja: "最終応手の変化", en: "Final reply variation"},
  cook: {ja: "余詰", en: "Cook"},
  non_limiting: {ja: "非限定", en: "Non-limiting"},
  same_length_attack: {ja: "同手数の攻め", en: "Same-length attack"},
  final_move_cook: {ja: "最終手余詰", en: "Final move cook"},
  longer_cook: {ja: "長手数余詰", en: "Longer cook"},
  undecided: {ja: "未確定", en: "Undecided"},
};

export function matePanelTemplate(): string {
  return `<section class="card desktop-analysis-mate" data-mate-panel hidden>
    <h2>${tr({ja:"詰み探索",en:"Mate search"})}</h2>
    <fieldset data-mate-options>
      <label>${tr({ja:"探索目標",en:"Goal"})}
        <select data-mate-goal>
          <option value="any">${tr({ja:"詰みの有無",en:"Any mate"})}</option>
          <option value="shortest">${tr({ja:"最短手順",en:"Shortest"})}</option>
          <option value="examine">${tr({ja:"変化・余詰の検討",en:"Examine"})}</option>
        </select>
      </label>
      <label>${tr({ja:"王手条件",en:"Check rule"})}
        <select data-mate-check>
          <option value="all_royals">${tr({ja:"すべての王駒",en:"All royals"})}</option>
          <option value="any_royal">${tr({ja:"いずれかの王駒",en:"Any royal"})}</option>
        </select>
      </label>
      <label>${tr({ja:"余詰の延長手数",en:"Extra cook plies"})}
        <input type="number" min="0" max="255" step="1" required data-mate-extra-plies>
      </label>
      <label>${tr({ja:"制限時間 (ms)",en:"Time limit (ms)"})}
        <input type="number" min="100" step="100" max="9007199254740900" required value="10000" data-mate-limit-ms>
      </label>
      <label>${tr({ja:"無制限",en:"Infinite"})}<input type="checkbox" data-mate-infinite></label>
    </fieldset>
    <div class="desktop-mate-controls">
      <button type="button" data-mate-start>${tr({ja:"探索開始",en:"Start search"})}</button>
      <button type="button" data-mate-stop>${tr({ja:"停止",en:"Stop"})}</button>
    </div>
    <p data-mate-summary role="status"></p>
    <div data-mate-replay hidden>
      <div data-mate-tracks></div>
      <div class="desktop-mate-controls">
        <button type="button" data-mate-step="first">${tr({ja:"最初",en:"First"})}</button>
        <button type="button" data-mate-step="prev">${tr({ja:"前",en:"Prev"})}</button>
        <span data-mate-playback-ply></span>
        <button type="button" data-mate-step="next">${tr({ja:"次",en:"Next"})}</button>
        <button type="button" data-mate-step="last">${tr({ja:"最後",en:"Last"})}</button>
        <button type="button" data-mate-autoplay aria-pressed="false">${tr({ja:"自動再生",en:"Auto-play"})}</button>
      </div>
    </div>
  </section>`;
}

export function createMatePanel(
  root: HTMLElement,
  setBoard: (sfen: string, move?: string) => void,
  start: (options: MateSearchOptionsDto) => void,
  stop: () => void,
) {
  const q = <T extends HTMLElement = HTMLElement>(selector: string) => queryElement<T>(selector, root);
  const host = q("[data-mate-panel]");
  const options = q<HTMLFieldSetElement>("[data-mate-options]");
  const goal = q<HTMLSelectElement>("[data-mate-goal]");
  const check = q<HTMLSelectElement>("[data-mate-check]");
  const extra = q<HTMLInputElement>("[data-mate-extra-plies]");
  const limit = q<HTMLInputElement>("[data-mate-limit-ms]");
  const infinite = q<HTMLInputElement>("[data-mate-infinite]");
  const startButton = q<HTMLButtonElement>("[data-mate-start]");
  const stopButton = q<HTMLButtonElement>("[data-mate-stop]");
  const summary = q("[data-mate-summary]");
  const replay = q("[data-mate-replay]");
  const tracks = q("[data-mate-tracks]");
  const autoplay = q<HTMLButtonElement>("[data-mate-autoplay]");
  const stepLabel = q("[data-mate-playback-ply]");
  let activeBoards: readonly string[] = [];
  let activeMoves: readonly string[] = [];
  let step = 0;
  let interval: number | undefined;
  let showingReplay = false;
  let lastResult: string | undefined;
  let lastOptions: string | undefined;

  function stopPlayback(): void {
    if (interval !== undefined) window.clearInterval(interval);
    interval = undefined;
    autoplay.setAttribute("aria-pressed", "false");
  }
  function showStep(next: number): void {
    step = next;
    stepLabel.textContent = `${step} / ${activeMoves.length}`;
    const sfen = activeBoards[step];
    if (sfen !== undefined) setBoard(sfen, step > 0 ? activeMoves[step - 1] : undefined);
    if (step >= activeMoves.length) stopPlayback();
  }
  function addTrack(label: string, boards: readonly string[], moves: readonly string[], noteIndex?: number): HTMLButtonElement {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    if (noteIndex === undefined) button.dataset.matePrincipal = "";
    else button.dataset.mateNoteIndex = String(noteIndex);
    button.addEventListener("click", () => {
      stopPlayback();
      for (const track of tracks.querySelectorAll("button")) track.setAttribute("aria-pressed", String(track === button));
      activeBoards = boards;
      activeMoves = moves;
      showStep(0);
    });
    tracks.append(button);
    return button;
  }
  q("[data-mate-step=first]").addEventListener("click", () => { stopPlayback(); showStep(0); });
  q("[data-mate-step=prev]").addEventListener("click", () => { stopPlayback(); showStep(Math.max(0, step - 1)); });
  q("[data-mate-step=next]").addEventListener("click", () => { stopPlayback(); showStep(Math.min(activeMoves.length, step + 1)); });
  q("[data-mate-step=last]").addEventListener("click", () => { stopPlayback(); showStep(activeMoves.length); });
  autoplay.addEventListener("click", () => {
    if (interval !== undefined) { stopPlayback(); return; }
    if (activeMoves.length === 0) return;
    if (step === activeMoves.length) showStep(0);
    autoplay.setAttribute("aria-pressed", "true");
    interval = window.setInterval(() => showStep(step + 1), 500);
  });
  infinite.addEventListener("change", () => { limit.disabled = infinite.checked; });
  startButton.addEventListener("click", () => {
    if (!extra.reportValidity() || (!infinite.checked && !limit.reportValidity())) return;
    stopPlayback();
    start({
      goal: goal.value as MateSearchOptionsDto["goal"],
      check: check.value as MateSearchOptionsDto["check"],
      cook_extra_plies: extra.valueAsNumber,
      limit_ms: infinite.checked ? null : limit.valueAsNumber,
    });
  });
  stopButton.addEventListener("click", () => { stopPlayback(); stop(); });

  function renderFinished(mate: Extract<MateStatusDto, {state: "finished"}>): void {
    const outcomes: Record<string, {ja: string; en: string}> = {
      solved: {ja:"詰み",en:"Solved"}, nomate: {ja:"不詰",en:"No mate"},
      timeout: {ja:"探索打ち切り",en:"Timeout"}, notimplemented: {ja:"未実装",en:"Not implemented"},
    };
    summary.textContent = [
      outcomes[mate.outcome] ? tr(outcomes[mate.outcome]) : mate.outcome,
      mate.shortest_exact !== null ? `${tr({ja:"最短",en:"Shortest"})} ${mate.shortest_exact}` : null,
      mate.shortest_upper_bound !== null ? `${tr({ja:"上限",en:"Upper bound"})} ${mate.shortest_upper_bound}` : null,
      mate.shortest_line === null ? null : `${tr({ja:"最短手順",en:"Shortest line"})} ${mate.shortest_line}`,
      mate.shortest_reason,
      mate.notes_status === null ? null : `${tr({ja:"変化検討",en:"Note examination"})} ${mate.notes_status}`,
      mate.notes_selection === null ? null : `${tr({ja:"本手順の選択",en:"Line selection"})} ${mate.notes_selection}`,
      mate.notes_reason, mate.stats_line,
    ].filter(value => value !== null).join(" · ");
    showingReplay = true;
    const key = JSON.stringify(mate);
    if (lastResult !== key) {
      lastResult = key;
      stopPlayback();
      tracks.replaceChildren();
      const principal = addTrack(tr({ja:"本手順",en:"Principal line"}), mate.principal_boards, mate.principal_moves);
      for (const note of mate.notes) {
        const label = noteLabels[note.kind];
        const detail = Object.entries(note.detail).filter(([key]) => key !== "kind").map(([key,value]) => `${key}=${typeof value === "object" ? JSON.stringify(value) : String(value)}`).join(" ");
        addTrack(`${label ? tr(label) : note.kind} · ${note.ply} · ${note.alternative} ${detail}`, note.boards, note.moves, note.index);
      }
      principal.click();
    } else {
      showStep(step);
    }
  }
  return {
    render(snapshot: SessionSnapshotDto): void {
      host.hidden = snapshot.mode !== "mate";
      const mate = snapshot.mate;
      if ((host.hidden || mate.state !== "finished") && showingReplay) {
        showingReplay = false;
        setBoard(snapshot.current_sfen, snapshot.entries[snapshot.displayed_ply - 1]?.usi);
      }
      if (host.hidden) {
        stopPlayback();
        lastResult = undefined;
        lastOptions = undefined;
        replay.hidden = true;
        return;
      }
      const key = JSON.stringify(mate.options);
      if (lastOptions !== key) {
        lastOptions = key;
        goal.value = mate.options.goal;
        check.value = mate.options.check;
        extra.value = String(mate.options.cook_extra_plies);
        infinite.checked = mate.options.limit_ms === null;
        if (mate.options.limit_ms !== null) limit.value = String(mate.options.limit_ms);
        limit.disabled = infinite.checked;
      }
      const running = mate.state === "running";
      options.disabled = running;
      startButton.disabled = running;
      stopButton.disabled = !running;
      replay.hidden = mate.state !== "finished";
      if (mate.state === "finished") {
        renderFinished(mate);
      } else {
        stopPlayback();
        lastResult = undefined;
        summary.textContent = running
          ? `${tr({ja:"探索中",en:"Searching"})} · ${mate.visits ?? "–"} ${tr({ja:"訪問",en:"visits"})} · ${mate.nps ?? "–"} nps · ${mate.time_ms ?? "–"} ms`
          : "";
      }
    },
    destroy: stopPlayback,
  };
}
