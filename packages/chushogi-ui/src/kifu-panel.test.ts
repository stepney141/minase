// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { queryElement } from "./dom";
import { createKifuPanel, kifuTemplate } from "./kifu-panel";
import { appendKifuEntry, createKifuFromStartPosition, viewKifuPly } from "./kifu";

const ORIGIN = "11k/12/12/12/12/12/12/12/12/12/12/K10G w - 41";
const LOADED_MOVES = ["1a2a", "1l2l"];
const BOARDS = [
  "10k1/12/12/12/12/12/12/12/12/12/12/K10G b",
  "10k1/12/12/12/12/12/12/12/12/12/12/K9G1 w",
];
const GAME_MOVE = "2a3a";
const GAME_BOARD = "9k2/12/12/12/12/12/12/12/12/12/12/K9G1 b";
const MOVES = [...LOADED_MOVES, GAME_MOVE, "2l3l", "3a4a", "3l4l"];

function setup() {
  const root = document.createElement("div");
  root.innerHTML = kifuTemplate();
  const list = queryElement<HTMLDivElement>("#kifu-list", root);
  const kifu = createKifuFromStartPosition({ baseSfen: ORIGIN, moves: LOADED_MOVES }, BOARDS);
  return { root, list, kifu, panel: createKifuPanel(root, () => kifu, vi.fn()) };
}

function simulateListLayout(list: HTMLDivElement): void {
  Object.defineProperties(list, {
    clientTop: { value: 1 },
    clientHeight: { get: () => list.closest("[hidden]") === null ? 60 : 0 },
  });
  vi.spyOn(list, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 200, 100, 62));
  vi.spyOn(HTMLButtonElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLButtonElement) {
    const index = Array.from(list.children).indexOf(this);
    return new DOMRect(0, 201 + index * 20 - list.scrollTop, 100, 20);
  });
  const replaceChildren = list.replaceChildren.bind(list);
  vi.spyOn(list, "replaceChildren").mockImplementation((...nodes) => {
    replaceChildren(...nodes);
    list.scrollTop = 0; // Browser can clamp the position when the list becomes empty.
  });
}

function sixPlyKifu() {
  return MOVES.slice(2).reduce(
    (kifu, move) => appendKifuEntry(kifu, move, GAME_BOARD),
    createKifuFromStartPosition({ baseSfen: ORIGIN, moves: LOADED_MOVES }, BOARDS),
  );
}

afterEach(() => vi.restoreAllMocks());

it("labels only the loaded rows, counts all moves, and names the origin button", () => {
  const { root, list, kifu, panel } = setup();
  panel.render(appendKifuEntry(kifu, GAME_MOVE, GAME_BOARD), MOVES.slice(0, 3));
  expect(Array.from(list.querySelectorAll("button"), (row) => row.textContent)).toEqual([
    "11a2a読込", "21l2l読込", "32a3a",
  ]);
  expect(queryElement("#move-count", root).textContent).toBe("3手");
  expect(queryElement("#first-position", root).textContent).toBe("最初の局面");
});

it("restores the manually scrolled position after a redraw with the same viewed ply", () => {
  const { list, panel } = setup();
  simulateListLayout(list);
  const kifu = viewKifuPly(sixPlyKifu(), 1);
  panel.render(kifu, MOVES);
  list.scrollTop = 49;
  panel.render(kifu, MOVES);
  expect(list.scrollTop).toBe(49);
  panel.render(viewKifuPly(kifu, 1), MOVES);
  expect(list.scrollTop).toBe(49);
});

it("reveals a newly viewed row only if needed and goes to the top at ply zero", () => {
  const { list, panel } = setup();
  simulateListLayout(list);
  const kifu = sixPlyKifu();
  panel.render(viewKifuPly(kifu, 1), MOVES);
  panel.render(viewKifuPly(kifu, 6), MOVES);
  expect(list.scrollTop).toBe(60);
  panel.render(viewKifuPly(kifu, 5), MOVES);
  expect(list.scrollTop).toBe(60);
  panel.render(viewKifuPly(kifu, 2), MOVES);
  expect(list.scrollTop).toBe(20);
  panel.render(viewKifuPly(kifu, 0), MOVES);
  expect(list.scrollTop).toBe(0);
});

it("reveals the same ply after a kifu reset, but not after a move arrives while reviewing", () => {
  const { list, panel } = setup();
  simulateListLayout(list);
  const old = viewKifuPly(sixPlyKifu(), 5);
  panel.render(old, MOVES);
  expect(list.scrollTop).toBe(40);
  list.scrollTop = 10;
  const updated = appendKifuEntry(old, "4a5a", GAME_BOARD);
  panel.render(updated, [...MOVES, "4a5a"]);
  expect(list.scrollTop).toBe(10);
  const replacement = viewKifuPly(sixPlyKifu(), 5);
  panel.render(replacement, MOVES, true);
  expect(list.scrollTop).toBe(40);
});

it("reveals the latest ply once after a hidden update, even after a redraw of that ply", () => {
  const { root, list, kifu, panel } = setup();
  simulateListLayout(list);
  panel.render(kifu, LOADED_MOVES);

  root.hidden = true;
  const advanced = sixPlyKifu();
  panel.render(advanced, MOVES);
  panel.render(advanced, MOVES);
  panel.revealDisplayed();
  expect(list.scrollTop).toBe(0);

  root.hidden = false;
  panel.revealDisplayed();
  expect(list.scrollTop).toBe(60);
  list.scrollTop = 10;
  panel.revealDisplayed();
  expect(list.scrollTop).toBe(10);
});

it("keeps the manual scroll position when a hidden update leaves the displayed ply unchanged", () => {
  const { root, list, panel } = setup();
  simulateListLayout(list);
  const reviewing = viewKifuPly(sixPlyKifu(), 1);
  panel.render(reviewing, MOVES);
  list.scrollTop = 49;

  root.hidden = true;
  panel.render(appendKifuEntry(reviewing, "4a5a", GAME_BOARD), [...MOVES, "4a5a"]);
  root.hidden = false;
  panel.revealDisplayed();
  expect(list.scrollTop).toBe(49);
});

it("reveals an unchanged ply after a reset while the list is hidden", () => {
  const { root, list, panel } = setup();
  simulateListLayout(list);
  const reviewing = viewKifuPly(sixPlyKifu(), 5);
  panel.render(reviewing, MOVES);
  list.scrollTop = 10;

  root.hidden = true;
  panel.render(reviewing, MOVES, true);
  expect(list.scrollTop).toBe(10);

  root.hidden = false;
  panel.revealDisplayed();
  expect(list.scrollTop).toBe(40);
});
