import "../language";
import "@stepney141/minase-chushogi-ui/styles.css";
import { Shogiground } from "shogiground";
import type { Api } from "shogiground/api";
import type { Key } from "shogiground/types";

import { chuRoleFromForsyth, usiMoveToKeys } from "@stepney141/minase-chushogi-ui/board";
import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import { parseStartPosition } from "@stepney141/minase-chushogi-ui/start-position";
import { fetchPositionPreview } from "../shared/position-preview";
import { initializeRules } from "../shared/rules-wasm";
import { canonicalize_rules } from "../wasm/rules.js";

interface Frame {
  readonly board: string;
  readonly lastDests: Key[];
}

declare global {
  interface Window {
    /** The page has no controls of its own; `scripts/replay-video.mjs` drives it. */
    replay: {
      /** Replays a USI `position` command under the requested rules and returns the number of frames. */
      load(position: string, rules: string, orientation: "sente" | "gote"): Promise<number>;
      /** Draws frame `index`; frame 0 is the position before the first move. */
      show(index: number): Promise<void>;
    };
  }
}

const element = queryElement<HTMLElement>("#board");
const loadedImages = new Set<string>();
let frames: readonly Frame[] = [];
let api: Api | undefined;

/** Resolves once every piece image the board now uses can be painted. */
async function pieceImagesLoaded(): Promise<void> {
  const urls = new Set<string>();
  for (const piece of element.querySelectorAll("piece")) {
    const url = /^url\("(.+)"\)$/.exec(getComputedStyle(piece).backgroundImage)?.[1];
    if (url === undefined) throw new Error(`No image for piece: ${piece.className}`);
    if (!loadedImages.has(url)) urls.add(url);
  }
  await Promise.all([...urls].map(async (url) => {
    const image = new Image();
    image.src = url;
    await image.decode();
    loadedImages.add(url);
  }));
}

window.replay = {
  async load(position, rules, orientation) {
    await initializeRules();
    const canonical = canonicalize_rules(rules);
    const { baseSfen, moves } = parseStartPosition(position);
    const preview = await fetchPositionPreview(baseSfen, moves, canonical);
    frames = [baseSfen, ...preview.boards].map((sfen, index) => ({
      board: sfen.slice(0, sfen.indexOf(" ")),
      lastDests: index === 0 ? [] : usiMoveToKeys(moves[index - 1]),
    }));
    api = Shogiground({
      orientation,
      coordinates: { enabled: true, files: "numeric", ranks: "engine" },
      // Each frame is a still image, so a piece must already stand on its destination.
      animation: { enabled: false },
      viewOnly: true,
      drawable: { enabled: false, visible: false },
      forsyth: { fromForsyth: chuRoleFromForsyth },
    }, { board: element });
    return frames.length;
  },
  async show(index) {
    const frame = frames[index];
    if (api === undefined || frame === undefined) throw new Error(`No frame ${index}`);
    api.set({ sfen: { board: frame.board }, lastDests: frame.lastDests });
    // Shogiground otherwise defers the redraw to the next animation frame.
    api.state.dom.redrawNow();
    await pieceImagesLoaded();
  },
};
