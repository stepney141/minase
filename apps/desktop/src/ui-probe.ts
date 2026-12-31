import "@stepney141/minase-chushogi-ui/styles.css";
import { createBoardView, INITIAL_BOARD_SFEN } from "@stepney141/minase-chushogi-ui/board";
import { createEvalGraph, evalCardTemplate } from "@stepney141/minase-chushogi-ui/eval-graph";
import { createKifuState, appendKifuEntry } from "@stepney141/minase-chushogi-ui/kifu";
import { language, type Language } from "@stepney141/minase-chushogi-ui/i18n";

export const BUILD_PROBE_MARKER = "baseline";
document.documentElement.dataset.buildProbe = BUILD_PROBE_MARKER;

const AFTER_MOVE = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I1P2I3/PPPPP1PPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w - 2";

function frame(): Promise<void> {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()));
}

function pieces(board: HTMLElement) {
  return Array.from(board.querySelectorAll<HTMLElement>("sg-pieces > piece"));
}

function placement(pieces: HTMLElement[]): string {
  return JSON.stringify(pieces.map((piece) => [piece.className, piece.style.transform]).sort());
}

function pawns(pieces: HTMLElement[]): Set<string> {
  return new Set(pieces.filter((piece) => piece.classList.contains("sente") &&
    piece.classList.contains("pawn")).map((piece) => piece.style.transform));
}

function waitForMove(board: HTMLElement, initialPawns: Set<string>): Promise<HTMLElement[]> {
  return new Promise((resolve, reject) => {
    let previous = "";
    let animationFrame: number;
    const deadline = performance.now() + 3000;
    const timeout = setTimeout(() => {
      cancelAnimationFrame(animationFrame);
      reject(new Error("Board move did not settle within 3000 ms"));
    }, 3000);

    function sample() {
      if (performance.now() >= deadline) return;
      const current = pieces(board);
      const snapshot = placement(current);
      const currentPawns = pawns(current);
      if (current.length === 92 && snapshot === previous &&
          current.every((piece) => !piece.classList.contains("anim")) &&
          initialPawns.size === 12 && currentPawns.size === 12 &&
          [...initialPawns].filter((square) => !currentPawns.has(square)).length === 1 &&
          [...currentPawns].filter((square) => !initialPawns.has(square)).length === 1) {
        clearTimeout(timeout);
        resolve(current);
        return;
      }
      previous = snapshot;
      animationFrame = requestAnimationFrame(sample);
    }
    animationFrame = requestAnimationFrame(sample);
  });
}

export async function runProbe(requested: Language) {
  const root = document.querySelector<HTMLElement>("#app")!;
  root.style.cssText = "display:flex;flex-wrap:wrap;gap:24px;padding:16px;align-items:start";
  root.innerHTML = '<div id="probe-board" style="width:480px;height:480px;position:relative"></div>' + evalCardTemplate();
  const board = root.querySelector<HTMLElement>("#probe-board")!;
  const graph = root.querySelector<HTMLElement>("#eval-graph")!;
  graph.style.cssText = "width:480px;height:220px;position:relative";
  const boardView = createBoardView(board, INITIAL_BOARD_SFEN, "black", async () => []);
  let kifu = createKifuState(INITIAL_BOARD_SFEN);
  const evalGraph = createEvalGraph(root, () => kifu, () => {});
  await frame();
  await frame();
  const initial = pieces(board);
  const initialPlacement = placement(initial);
  const initialPawns = pawns(initial);
  boardView.setPosition(AFTER_MOVE, "7i7h");
  const moved = await waitForMove(board, initialPawns);

  const canvas = root.querySelector<HTMLCanvasElement>("#eval-chart")!;
  const context = canvas.getContext("2d")!;
  evalGraph.resize();
  const width = canvas.width;
  const height = canvas.height;
  const before = context.getImageData(0, 0, width, height).data;
  const second = AFTER_MOVE.replace("/pppppppppppp/3i4i3/", "/pppppp1ppppp/3i2p1i3/").replace(" w - 2", " b - 3");
  const third = second.replace("/3I1P2I3/PPPPP1PPPPPP/", "/3IPP2I3/PPPP2PPPPPP/").replace(" b - 3", " w - 4");
  const fourth = third.replace("/pppppp1ppppp/3i2p1i3/", "/pppppp2pppp/3i2ppi3/").replace(" w - 4", " b - 5");
  for (const [move, sfen] of [
    ["7i7h", AFTER_MOVE], ["6d6e", second], ["8i8h", third], ["5d5e", fourth],
  ] as const) {
    kifu = appendKifuEntry(kifu, move, sfen);
  }
  // The UI takes USI cp strings with no leading plus sign.
  const scores = ["+120", "-80", "+250", "+310"];
  evalGraph.render(scores.map((score) => `cp ${Number(score)}`), kifu);
  await frame();
  const after = context.getImageData(0, 0, canvas.width, canvas.height).data;
  let nontransparentPixels = 0;
  for (let i = 3; i < after.length; i += 4) {
    if (after[i]! > 0) nontransparentPixels++;
  }
  return {
    initialPieces: initial.length,
    movedPieces: moved.length,
    boardChanged: initialPlacement !== placement(moved),
    canvasWidth: canvas.width,
    canvasHeight: canvas.height,
    nontransparentPixels,
    pixelsChanged: width === canvas.width && height === canvas.height &&
      after.some((value, index) => value !== before[index]),
    languageMatches: language() === requested,
  };
}
