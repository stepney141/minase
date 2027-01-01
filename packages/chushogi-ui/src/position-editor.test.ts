// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Mock } from "vitest";
import { Shogiground } from "shogiground";
import type { Api } from "shogiground/api";
import type { Key } from "shogiground/types";

import { INITIAL_BOARD_SFEN } from "./board";
import { queryElement } from "./dom";
import { createMatePositionEditor, createPositionEditor } from "./position-editor";
import type { PositionEditorOptions } from "./position-editor";
import type { PositionPreview } from "./position-preview";

vi.mock("shogiground", async (importOriginal) => {
  const original = await importOriginal<{ Shogiground: typeof Shogiground }>();
  return { ...original, Shogiground: vi.fn(original.Shogiground) };
});

// A gote king on 1a, a sente king on 12l, and a sente gold on 1l.
const EMPTY = "12/12/12/12/12/12/12/12/12/12/12/12";
const BOARD = "11k/12/12/12/12/12/12/12/12/12/12/K10G";
const MATE_BOARD = BOARD.replace("K10G", "11G");
const MATE_SFEN = `${MATE_BOARD} b - 41`;
const BASE = `${BOARD} w 5f 41 2a`;
const COMMAND = `position sfen ${BASE} moves 1a2a=`;
const OTHER_COMMAND = `position sfen ${BASE} moves 1a1b`;
const PREVIEW_BOARD = "10k1/12/12/12/12/12/12/12/12/12/12/K10G";
const PREVIEW = `${PREVIEW_BOARD} b - 42`;
const PREVIEW_RESPONSE: PositionPreview = {
  sfen: `${PREVIEW_BOARD} b - 0042 -`,
  boards: [`${PREVIEW_BOARD} b`],
  canonicalMoves: ["1a2a"],
};
const OTHER_PREVIEW_BOARD = "12/11k/12/12/12/12/12/12/12/12/12/K10G";
const RULES = "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only";
const instances: Api[] = [];

function setup(
  options: Partial<PositionEditorOptions> = {},
  { root = document.createElement("div"), createEditor = createPositionEditor } = {},
) {
  const preview = vi.fn<PositionEditorOptions["preview"]>().mockResolvedValue(PREVIEW_RESPONSE);
  const finish = vi.fn();
  document.body.append(root);
  const editor = createEditor(root, {
    initial: { startPosition: { baseSfen: BASE, moves: [] }, boardSfen: BASE, boards: [], canonicalMoves: [] },
    orientation: "black",
    rules: RULES,
    preview,
    finish,
    ...options,
  });
  const api: Api = vi.mocked(Shogiground).mock.results.at(-1)!.value;
  instances.push(api);
  return {
    root, editor, api, preview, finish,
    source: queryElement<HTMLTextAreaElement>("#position-editor-source", root),
    turn: queryElement<HTMLSelectElement>("#position-editor-turn", root),
    apply: queryElement<HTMLButtonElement>("#position-editor-apply", root),
    cancel: queryElement<HTMLButtonElement>("#position-editor-cancel", root),
    error: queryElement("#position-editor-error", root),
  };
}

function input(source: HTMLTextAreaElement, value: string): void {
  source.value = value;
  source.dispatchEvent(new Event("input", { bubbles: true }));
}

function select(api: Api, square: Key): void {
  api.selectSquare(square);
  vi.advanceTimersByTime(1);
}

function choose(root: HTMLElement, selector: string): void {
  queryElement<HTMLButtonElement>(selector, root).click();
}

function pending(preview: Mock<PositionEditorOptions["preview"]>) {
  const request = Promise.withResolvers<PositionPreview>();
  preview.mockReturnValueOnce(request.promise);
  return request;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
});

afterEach(() => {
  for (const api of instances) if (!api.state.dom.destroyed) api.destroy();
  instances.length = 0;
  vi.clearAllTimers();
  vi.useRealTimers();
  document.body.replaceChildren();
});

it("offers both sets of 39 pieces and keeps placing the selected piece across a board flip", () => {
  const { root, editor, api, source, turn } = setup();
  const stage = queryElement(".position-editor-stage", root);
  const gote = queryElement('[aria-label="後手の駒箱"]', root);
  const sente = queryElement('[aria-label="先手の駒箱"]', root);
  expect(stage.previousElementSibling).toBe(gote);
  expect(stage.nextElementSibling).toBe(sente);
  for (const box of [sente, gote]) {
    expect(box.querySelectorAll('[aria-label="成っていない駒"] button')).toHaveLength(21);
    expect(box.querySelectorAll('[aria-label="成った駒"] button')).toHaveLength(18);
  }
  expect(queryElement('[aria-pressed="true"]', root).textContent).toBe("移動");
  const promotedGold = queryElement<HTMLButtonElement>('button[data-piece="+g"]', gote);
  promotedGold.click();
  expect([...root.querySelectorAll('[aria-pressed="true"]')]).toEqual([promotedGold]);

  select(api, "1l");
  expect(api.state.pieces.get("1l")).toEqual({ color: "gote", role: "rookpromoted" });
  expect(source.value).toBe("11k/12/12/12/12/12/12/12/12/12/12/K10+g w 5f 41 2a");
  select(api, "2l");
  expect(source.value).toBe("11k/12/12/12/12/12/12/12/12/12/12/K9+g+g w 5f 41 2a");

  editor.toggleOrientation();
  expect(api.state.orientation).toBe("gote");
  expect(stage.previousElementSibling).toBe(sente);
  expect(stage.nextElementSibling).toBe(gote);
  expect(gote.classList.contains("orientation-gote")).toBe(true);
  select(api, "3l");
  expect(source.value).toBe("11k/12/12/12/12/12/12/12/12/12/12/K8+g+g+g w 5f 41 2a");
  expect(turn.value).toBe("w");
  expect([...root.querySelectorAll('[aria-pressed="true"]')]).toEqual([promotedGold]);
});

it("does not restore the old piece after switching to move before a change notification", () => {
  const { root, api, source } = setup();
  choose(root, '[data-color="sente"] button[data-piece="p"]');
  api.selectSquare("5f");
  choose(root, "#position-editor-move");
  vi.advanceTimersByTime(1);
  select(api, "6f");
  expect(api.state.pieces.has("6f")).toBe(false);
  expect(source.value).toBe("11k/12/12/12/12/7P4/12/12/12/12/12/K10G w 5f 41 2a");
});

it("moves either side's pieces freely and overwrites the piece on an occupied square", () => {
  const { api, source, turn } = setup();
  select(api, "1l");
  select(api, "2l");
  expect(source.value).toBe("11k/12/12/12/12/12/12/12/12/12/12/K9G1 w 5f 41 2a");
  select(api, "1a");
  select(api, "2l");
  expect(source.value).toBe("12/12/12/12/12/12/12/12/12/12/12/K9k1 w 5f 41 2a");
  expect(api.state.pieces.get("2l")).toEqual({ role: "king", color: "gote" });
  expect(api.state.pieces.has("1a")).toBe(false);
  expect(turn.value).toBe("w");
});

it("changes only the turn, clears only the board, and resets every field to the initial position", () => {
  const { root, api, source, turn, error, apply } = setup();
  turn.value = "b";
  turn.dispatchEvent(new Event("change"));
  expect(source.value).toBe(`${BOARD} b 5f 41 2a`);
  expect(api.getBoardSfen()).toBe(BOARD);
  choose(root, "#position-editor-clear");
  expect(source.value).toBe(`${EMPTY} b 5f 41 2a`);
  expect(api.getBoardSfen()).toBe(EMPTY);
  expect(error.textContent).toBe("先手と後手の王駒がありません。");
  expect(apply.disabled).toBe(true);
  choose(root, "#position-editor-initial");
  expect(source.value).toBe(INITIAL_BOARD_SFEN);
  expect(api.getBoardSfen()).toBe(INITIAL_BOARD_SFEN.split(" ")[0]);
  expect(turn.value).toBe("b");
  expect(error.textContent).toBe("");
  expect(apply.disabled).toBe(false);
});

it("applies a pasted standalone SFEN with no canonical moves or preview request", () => {
  const { api, source, turn, preview, apply, finish } = setup();
  input(source, PREVIEW);
  expect(api.getBoardSfen()).toBe(PREVIEW_BOARD);
  expect(turn.value).toBe("b");
  expect(preview).not.toHaveBeenCalled();
  expect(apply.disabled).toBe(false);
  apply.click();
  expect(finish).toHaveBeenCalledExactlyOnceWith({
    startPosition: { baseSfen: PREVIEW, moves: [] }, boardSfen: PREVIEW, boards: [], canonicalMoves: [],
  });
});

it("uses the selected rules for a move sequence, displays its preview, and applies the sequence intact", async () => {
  const { root, api, source, turn, preview, apply, finish } = setup();
  const request = pending(preview);
  input(source, COMMAND);
  expect(preview).toHaveBeenCalledExactlyOnceWith(BASE, ["1a2a="], RULES);
  expect(apply.disabled).toBe(true);
  expect(api.getBoardSfen()).toBe(BOARD);
  expect(turn.value).toBe("w");
  request.resolve(PREVIEW_RESPONSE);
  await Promise.resolve();
  expect(api.getBoardSfen()).toBe(PREVIEW_BOARD);
  expect(turn.value).toBe("b");
  expect(source.value).toBe(COMMAND);
  expect(apply.disabled).toBe(false);
  apply.click();
  expect(finish).toHaveBeenCalledExactlyOnceWith({
    startPosition: { baseSfen: BASE, moves: ["1a2a="] },
    boardSfen: PREVIEW,
    boards: [`${PREVIEW_BOARD} b`],
    canonicalMoves: ["1a2a"],
  });
  expect(api.state.dom.destroyed).toBe(true);
  expect(root.childElementCount).toBe(0);
});

it.each([
  [{ ...PREVIEW_RESPONSE, canonicalMoves: [] }, "入力着手と正規化済み着手の数が一致しません。"],
  [{ ...PREVIEW_RESPONSE, canonicalMoves: ["1a2a", "2a3a"] }, "入力着手と正規化済み着手の数が一致しません。"],
  [{ ...PREVIEW_RESPONSE, boards: [] }, "読み込んだ着手と盤面の数が一致しません。"],
] as const)("keeps the old board and blocks apply when a preview has a mismatched array", async (response, message) => {
  const { api, source, turn, preview, error, apply, finish } = setup();
  preview.mockResolvedValueOnce(response);
  input(source, COMMAND);
  await Promise.resolve();
  expect(error.textContent).toBe(message);
  expect(api.getBoardSfen()).toBe(BOARD);
  expect(turn.value).toBe("w");
  expect(apply.disabled).toBe(true);
  apply.click();
  expect(finish).not.toHaveBeenCalled();
});

it("shows a failed preview above the old draft's missing kings without changing the draft", async () => {
  const { api, source, error, turn, preview, apply } = setup();
  input(source, `${EMPTY} w - 1`);
  const request = pending(preview);
  input(source, COMMAND);
  expect(apply.disabled).toBe(true);
  request.reject(new Error("不合法な着手 1a2a"));
  await Promise.resolve();
  expect(api.getBoardSfen()).toBe(EMPTY);
  expect(turn.value).toBe("w");
  expect(error.textContent).toBe("不合法な着手 1a2a");
  expect(apply.disabled).toBe(true);
});

it.each(["success", "failure"])("ignores a late preview %s after a board edit, even before change is delivered", async (outcome) => {
  const { api, source, error, preview, apply } = setup();
  const request = pending(preview);
  input(source, COMMAND);
  select(api, "1l");
  api.selectSquare("2l");
  if (outcome === "success") request.resolve(PREVIEW_RESPONSE);
  else request.reject(new Error("古い照会の失敗"));
  await Promise.resolve();
  vi.advanceTimersByTime(1);
  expect(api.getBoardSfen()).toBe("11k/12/12/12/12/12/12/12/12/12/12/K9G1");
  expect(source.value).toBe("11k/12/12/12/12/12/12/12/12/12/12/K9G1 w 5f 41 2a");
  expect(error.textContent).toBe("");
  expect(apply.disabled).toBe(false);
});

it.each(["success", "failure"])("ignores a late preview %s after cancel and reopen", async (outcome) => {
  const first = setup();
  const request = pending(first.preview);
  input(first.source, COMMAND);
  first.cancel.click();
  expect(first.finish).toHaveBeenCalledExactlyOnceWith();
  expect(first.api.state.dom.destroyed).toBe(true);
  const reopened = setup({}, { root: first.root });
  if (outcome === "success") request.resolve(PREVIEW_RESPONSE);
  else request.reject(new Error("古い照会の失敗"));
  await Promise.resolve();
  expect(first.api.getBoardSfen()).toBe(BOARD);
  expect(first.error.textContent).toBe("");
  expect(reopened.api.getBoardSfen()).toBe(BOARD);
  expect(reopened.source.value).toBe(BASE);
  expect(reopened.error.textContent).toBe("");
  expect(reopened.apply.disabled).toBe(false);
});

it.each(["success", "failure"])("uses only the latest request when the older preview completes with %s", async (outcome) => {
  const { api, source, error, preview, apply } = setup();
  const older = pending(preview);
  const newer = pending(preview);
  input(source, COMMAND);
  input(source, OTHER_COMMAND);
  expect(preview).toHaveBeenLastCalledWith(BASE, ["1a1b"], RULES);
  newer.resolve({
    sfen: `${OTHER_PREVIEW_BOARD} b - 42`,
    boards: [`${OTHER_PREVIEW_BOARD} b`],
    canonicalMoves: ["1a1b"],
  });
  await Promise.resolve();
  expect(api.getBoardSfen()).toBe(OTHER_PREVIEW_BOARD);
  if (outcome === "success") older.resolve(PREVIEW_RESPONSE);
  else older.reject(new Error("古い照会の失敗"));
  await Promise.resolve();
  expect(api.getBoardSfen()).toBe(OTHER_PREVIEW_BOARD);
  expect(source.value).toBe(OTHER_COMMAND);
  expect(error.textContent).toBe("");
  expect(apply.disabled).toBe(false);
});

it.each(["turn", "clear", "initial"] as const)("discards a pending preview after changing %s", async (action) => {
  const { root, api, source, turn, preview } = setup();
  const request = pending(preview);
  input(source, COMMAND);
  if (action === "turn") {
    turn.value = "b";
    turn.dispatchEvent(new Event("change"));
  } else choose(root, `#position-editor-${action}`);
  const expected = { turn: `${BOARD} b 5f 41 2a`, clear: `${EMPTY} w 5f 41 2a`, initial: INITIAL_BOARD_SFEN }[action];
  expect(source.value).toBe(expected);
  request.resolve(PREVIEW_RESPONSE);
  await Promise.resolve();
  expect(api.getBoardSfen()).toBe(expected.split(" ")[0]);
  expect(turn.value).toBe(expected.split(" ")[1]);
  expect(source.value).toBe(expected);
});

it("asks for rules instead of requesting a preview while no rules are selected", () => {
  const { api, source, error, preview, apply } = setup({ rules: "" });
  input(source, COMMAND);
  expect(preview).not.toHaveBeenCalled();
  expect(api.getBoardSfen()).toBe(BOARD);
  expect(error.textContent).toContain("規則の選択が必要");
  expect(apply.disabled).toBe(true);
});

it("replaces a move sequence with the edited preview SFEN and keeps its non-board fields", async () => {
  const { api, source, turn, apply, finish } = setup();
  input(source, COMMAND);
  await Promise.resolve();
  select(api, "1l");
  select(api, "2l");
  const edited = "10k1/12/12/12/12/12/12/12/12/12/12/K9G1 b - 42";
  expect(source.value).toBe(edited);
  expect(turn.value).toBe("b");
  apply.click();
  expect(finish).toHaveBeenCalledExactlyOnceWith({
    startPosition: { baseSfen: edited, moves: [] }, boardSfen: edited, boards: [], canonicalMoves: [],
  });
});

it("retains the board on invalid input and replaces the invalid text when the board is edited or cleared", () => {
  const { root, api, source, error, apply, preview } = setup();
  input(source, `${BOARD} w`);
  expect(api.getBoardSfen()).toBe(BOARD);
  expect(error.textContent).toContain("4欄または5欄");
  expect(apply.disabled).toBe(true);
  select(api, "1l");
  select(api, "2l");
  expect(source.value).toBe("11k/12/12/12/12/12/12/12/12/12/12/K9G1 w 5f 41 2a");
  expect(error.textContent).toBe("");
  expect(apply.disabled).toBe(false);

  input(source, `${BOARD} w - 1\n`);
  expect(error.textContent).toContain("ASCII");
  choose(root, "#position-editor-clear");
  expect(source.value).toBe(`${EMPTY} w 5f 41 2a`);
  expect(error.textContent).toBe("先手と後手の王駒がありません。");
  expect(apply.disabled).toBe(true);
  expect(preview).not.toHaveBeenCalled();
});

it("reports the missing side and enables apply after adding its prince", () => {
  const { root, api, source, error, apply } = setup();
  input(source, "11k/12/12/12/12/12/12/12/12/12/12/11G w - 41");
  expect(error.textContent).toBe("先手の王駒がありません。");
  expect(apply.disabled).toBe(true);
  choose(root, '[data-color="sente"] button[data-piece="+e"]');
  select(api, "12l");
  expect(error.textContent).toBe("");
  expect(apply.disabled).toBe(false);
  input(source, "12/12/12/12/12/12/12/12/12/12/12/+E10G b - 41");
  expect(error.textContent).toBe("後手の王駒がありません。");
  expect(apply.disabled).toBe(true);
});

it("applies a mate diagram without an attacking royal", () => {
  const { source, apply, finish } = setup({}, { createEditor: createMatePositionEditor });
  input(source, MATE_SFEN);

  expect(apply.disabled).toBe(false);
  apply.click();
  expect(finish).toHaveBeenCalledExactlyOnceWith({
    startPosition: { baseSfen: MATE_SFEN, moves: [] }, boardSfen: MATE_SFEN, boards: [], canonicalMoves: [],
  });
});

it("still rejects the same diagram in the normal position editor", () => {
  const { source, apply, error } = setup();
  input(source, MATE_SFEN);

  expect(apply.disabled).toBe(true);
  expect(error.textContent).toBe("先手の王駒がありません。");
});

it("immediately blocks mate apply when the turn changes to leave the defender without royals", () => {
  const { source, turn, apply, error } = setup({}, { createEditor: createMatePositionEditor });
  input(source, MATE_SFEN);
  expect(apply.disabled).toBe(false);

  turn.value = "w";
  turn.dispatchEvent(new Event("change"));
  expect(apply.disabled).toBe(true);
  expect(error.textContent).toContain("先手");

  turn.value = "b";
  turn.dispatchEvent(new Event("change"));
  expect(apply.disabled).toBe(false);
  expect(error.textContent).toBe("");
});

it("blocks mate apply if a board edit adds a third defending royal", () => {
  const { root, api, source, apply, error } = setup({}, { createEditor: createMatePositionEditor });
  input(source, `${MATE_BOARD.replace("11k", "10k+e")} b - 41`);
  expect(apply.disabled).toBe(false);

  choose(root, '[data-color="gote"] button[data-piece="k"]');
  select(api, "3a");
  expect(apply.disabled).toBe(true);
  expect(error.textContent).toContain("3枚");
});

it("validates the defender in the final position after previewing one move", async () => {
  const { source, turn, preview, apply, error } = setup({}, { createEditor: createMatePositionEditor });
  const request = pending(preview);
  const base = `${MATE_BOARD} w - 41`;
  input(source, `position sfen ${base} moves 1a2a`);
  expect(apply.disabled).toBe(true);

  const finalBoard = MATE_BOARD.replace("11k", "10k1");
  request.resolve({
    sfen: `${finalBoard} b - 42`,
    boards: [`${finalBoard} b`],
    canonicalMoves: ["1a2a"],
  });
  await Promise.resolve();

  expect(turn.value).toBe("b");
  expect(apply.disabled).toBe(false);
  expect(error.textContent).toBe("");
});

it("blocks mate apply after one previewed move leaves the new defender without royals", async () => {
  const { source, turn, preview, apply, error } = setup({}, { createEditor: createMatePositionEditor });
  input(source, MATE_SFEN);
  expect(apply.disabled).toBe(false);

  const request = pending(preview);
  input(source, `position sfen ${MATE_SFEN} moves 1l1k`);
  const finalBoard = MATE_BOARD.replace(/12\/11G$/, "11G/12");
  request.resolve({
    sfen: `${finalBoard} w - 42`,
    boards: [`${finalBoard} w`],
    canonicalMoves: ["1l1k"],
  });
  await Promise.resolve();

  expect(turn.value).toBe("w");
  expect(apply.disabled).toBe(true);
  expect(error.textContent).toContain("先手");
});
