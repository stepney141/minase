// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Shogiground } from "shogiground";
import type { Api } from "shogiground/api";
import type { Key } from "shogiground/types";

import { createBoardView, type BoardInputHandlers, type BoardView, type DestinationQuery } from "./board";

vi.mock("shogiground", async (importOriginal) => {
  const original = await importOriginal<{ Shogiground: typeof Shogiground }>();
  return { ...original, Shogiground: vi.fn(original.Shogiground) };
});

// A sente lion on 8h and a gote pawn on 9h.
const BOARD = "12/12/12/12/12/12/12/3pN7/12/12/12/12";
const AFTER_TWO_STEP = "12/12/12/12/12/12/12/12/4N7/12/12/12";
const LION_HIGHLIGHTS = { "8h": "destination-origin", "8i": "destination-sente" };
const PAWN_HIGHLIGHTS = { "9h": "destination-origin", "9i": "destination-gote" };
const fetchMock = vi.fn<DestinationQuery>();
const boards: BoardView[] = [];

function create(input?: BoardInputHandlers) {
  const element = document.createElement("div");
  document.body.append(element);
  const view = createBoardView(element, `${BOARD} b - 1`, "black", fetchMock, input);
  const api: Api = vi.mocked(Shogiground).mock.results.at(-1)!.value;
  boards.push(view);
  return { view, api };
}

function inputHandlers() {
  return {
    onMove: vi.fn<BoardInputHandlers["onMove"]>(),
    onSelect: vi.fn<BoardInputHandlers["onSelect"]>(),
    onUnselect: vi.fn<BoardInputHandlers["onUnselect"]>(),
    movePromotionDialog: () => false,
    forceMovePromotion: () => false,
  };
}

function deferResponse() {
  let resolve!: (squares: string[]) => void;
  let reject!: (error: Error) => void;
  fetchMock.mockReturnValueOnce(new Promise<string[]>((ok, error) => {
    resolve = ok;
    reject = error;
  }));
  return { resolve, reject };
}

function select(api: Api, key: Key): void {
  api.selectSquare(key);
  vi.advanceTimersByTime(1);
}

function highlights(api: Api): Record<string, string> {
  return Object.fromEntries(api.state.drawable.squares.map(({ key, className }) => [key, className]));
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  fetchMock.mockReset();
});

afterEach(() => {
  for (const view of boards) view.destroy();
  boards.length = 0;
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe("board destination highlights with real Shogiground", () => {
  it.each([
    { square: "8h" as const, dest: "8i", expected: LION_HIGHLIGHTS },
    { square: "9h" as const, dest: "9i", expected: PAWN_HIGHLIGHTS },
  ])("queries the rendered board and shows the piece's color for $square", async ({ square, dest, expected }) => {
    const { api } = create();
    const request = deferResponse();
    api.selectSquare(square);
    expect(fetchMock).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);

    expect(fetchMock).toHaveBeenCalledExactlyOnceWith(BOARD, square);
    expect(api.state.drawable.squares).toEqual([]);
    request.resolve([dest]);
    await Promise.resolve();
    expect(highlights(api)).toEqual(expected);
  });

  it("allows watch-board clicks but not selection or movement, and keeps the context menu", async () => {
    const { api } = create();
    const request = deferResponse();
    expect(api.state.viewOnly).toBe(false);
    expect(api.state.activeColor).toBeUndefined();
    expect(api.state.selectable.enabled).toBe(false);
    expect(api.state.draggable.enabled).toBe(false);
    expect(api.state.disableContextMenu).toBe(false);

    select(api, "8h");
    expect(api.state.selected).toBeUndefined();
    expect(fetchMock).toHaveBeenCalledExactlyOnceWith(BOARD, "8h");
    request.resolve(["8i"]);
    await Promise.resolve();
    select(api, "8i");
    expect(api.state.pieces.get("8h")).toEqual({ role: "lion", color: "sente" });
    expect(api.state.pieces.has("8i")).toBe(false);
  });

  it("clears a displayed query when selecting the same piece again without a new query", async () => {
    const { api } = create();
    const request = deferResponse();
    select(api, "8h");
    request.resolve(["8i"]);
    await Promise.resolve();
    expect(highlights(api)).toEqual(LION_HIGHLIGHTS);

    select(api, "8h");
    expect(api.state.drawable.squares).toEqual([]);
    expect(fetchMock).toHaveBeenCalledOnce();
  });

  it("does not show a pending response after selecting the same piece again", async () => {
    const { api } = create();
    const request = deferResponse();
    select(api, "8h");
    select(api, "8h");
    request.resolve(["8i"]);
    await Promise.resolve();

    expect(api.state.drawable.squares).toEqual([]);
    expect(fetchMock).toHaveBeenCalledOnce();
  });

  it("clears highlights on an empty square without querying it", async () => {
    const { api } = create();
    const request = deferResponse();
    select(api, "8h");
    request.resolve(["8i"]);
    await Promise.resolve();
    expect(highlights(api)).toEqual(LION_HIGHLIGHTS);

    select(api, "8i");
    expect(api.state.drawable.squares).toEqual([]);
    expect(fetchMock).toHaveBeenCalledOnce();
  });

  it("clears the previous display immediately while waiting for another piece's response", async () => {
    const { api } = create();
    const first = deferResponse();
    const second = deferResponse();
    select(api, "8h");
    first.resolve(["8i"]);
    await Promise.resolve();
    expect(highlights(api)).toEqual(LION_HIGHLIGHTS);

    select(api, "9h");
    expect(api.state.drawable.squares).toEqual([]);
    expect(fetchMock).toHaveBeenNthCalledWith(2, BOARD, "9h");
    second.resolve(["9i"]);
    await Promise.resolve();
    expect(highlights(api)).toEqual(PAWN_HIGHLIGHTS);
  });

  it.each(["response", "failure"])("ignores an older query's %s without changing a newer display", async (outcome) => {
    const errorLog = vi.spyOn(console, "error").mockImplementation(() => {});
    const { api } = create();
    const first = deferResponse();
    const second = deferResponse();
    select(api, "8h");
    select(api, "9h");
    second.resolve(["9i"]);
    await Promise.resolve();

    if (outcome === "response") {
      first.resolve(["8i"]);
    } else {
      const error = new Error("earlier query failed");
      first.reject(error);
      await Promise.resolve();
      expect(errorLog).toHaveBeenCalledWith(expect.any(String), error);
    }
    await Promise.resolve();
    expect(highlights(api)).toEqual(PAWN_HIGHLIGHTS);
  });

  it("keeps highlights for the same board field and clears them when the board field changes", async () => {
    const { view, api } = create();
    const request = deferResponse();
    select(api, "8h");
    request.resolve(["8i"]);
    await Promise.resolve();

    view.setPosition(`${BOARD} w`);
    expect(highlights(api)).toEqual(LION_HIGHLIGHTS);
    view.setPosition(`${AFTER_TWO_STEP} w`);
    expect(api.state.drawable.squares).toEqual([]);
  });

  it("ignores a pending response after drawing another board field", async () => {
    const { view, api } = create();
    const request = deferResponse();
    select(api, "8h");
    view.setPosition(`${AFTER_TWO_STEP} w`);
    request.resolve(["8i"]);
    await Promise.resolve();

    expect(api.state.drawable.squares).toEqual([]);
  });

  it("clears an opponent's highlights when selecting an own piece and keeps the legal move", async () => {
    const input = inputHandlers();
    const { view, api } = create(input);
    view.setInput({ color: "black", dests: new Map([["8h", ["9h"]]]) });
    fetchMock.mockResolvedValueOnce(["9i"]);
    select(api, "9h");
    await Promise.resolve();
    expect(highlights(api)).toEqual(PAWN_HIGHLIGHTS);

    input.onSelect.mockImplementation((key) => {
      if (key === "8h" || key === "9h") expect(api.state.drawable.squares).toEqual([]);
    });
    input.onMove.mockImplementation(() => expect(api.state.drawable.squares).toEqual([]));
    select(api, "8h");
    expect(highlights(api)).toEqual({});
    expect(api.state.selected).toBe("8h");

    select(api, "9h");

    expect(api.state.pieces.get("9h")).toEqual({ role: "lion", color: "sente" });
    expect(fetchMock).toHaveBeenCalledOnce();
    expect(api.state.drawable.squares).toEqual([]);
    expect(input.onSelect.mock.calls).toEqual([["9h"], ["8h"], ["9h"]]);
    expect(input.onMove).toHaveBeenCalledExactlyOnceWith("8h", "9h", false);
  });

  it("clears the query when the move callback follows a selection on a restored board", async () => {
    const { view, api } = create(inputHandlers());
    view.setInput({ color: "black", dests: new Map([["8h", ["9h"]]]), selected: "8h" });
    const request = deferResponse();
    api.selectSquare("9h");
    expect(api.state.pieces.get("9h")?.color).toBe("sente");
    // The position is restored before Shogiground delivers select and then after.
    view.setPosition(`${BOARD} b`);
    vi.advanceTimersByTime(1);
    expect(fetchMock).toHaveBeenCalledExactlyOnceWith(BOARD, "9h");

    request.resolve(["9i"]);
    await Promise.resolve();
    expect(api.state.drawable.squares).toEqual([]);
  });

  it("ignores a response after the pieces move but before the deferred callbacks", async () => {
    const { view, api } = create(inputHandlers());
    // Start the inquiry before the game enables move input.
    const request = deferResponse();
    select(api, "8h");
    view.setInput({ color: "black", dests: new Map([["8h", ["8i"]]]), selected: "8h" });
    api.selectSquare("8i");
    expect(api.state.pieces.has("8i")).toBe(true);

    request.resolve(["8i"]);
    await Promise.resolve();
    expect(api.state.drawable.squares).toEqual([]);
  });

  it("queries again only after an unconfirmed human move is redrawn", () => {
    const { view, api } = create(inputHandlers());
    view.setInput({ color: "black", dests: new Map([["8h", ["8i"]]]), selected: "8h" });
    select(api, "8i");
    view.setInput(undefined);
    select(api, "8i");
    select(api, "9h");
    expect(fetchMock).not.toHaveBeenCalled();

    deferResponse();
    view.setPosition(`${BOARD} b`);
    select(api, "8h");
    expect(fetchMock).toHaveBeenCalledExactlyOnceWith(BOARD, "8h");
  });

  it("clears highlights at the start of an engine two-step and only queries again on the final board", async () => {
    const { view, api } = create();
    const request = deferResponse();
    select(api, "8h");
    request.resolve(["8i"]);
    await Promise.resolve();
    expect(highlights(api)).toEqual(LION_HIGHLIGHTS);

    view.setPosition(`${AFTER_TWO_STEP} w`, "8h9h8i");
    expect(api.state.drawable.squares).toEqual([]);
    select(api, "9h");
    expect(fetchMock).toHaveBeenCalledOnce();

    vi.advanceTimersByTime(api.state.animation.duration - 1);
    deferResponse();
    select(api, "8i");
    expect(fetchMock).toHaveBeenNthCalledWith(2, AFTER_TWO_STEP, "8i");
  });

  it("reports a current failure and clears that query, allowing the same piece to be selected again", async () => {
    const errorLog = vi.spyOn(console, "error").mockImplementation(() => {});
    const { api } = create();
    const request = deferResponse();
    select(api, "8h");
    const error = new Error("query failed");
    request.reject(error);
    await Promise.resolve();

    expect(api.state.drawable.squares).toEqual([]);
    expect(errorLog).toHaveBeenCalledExactlyOnceWith(expect.any(String), error);
    expect(fetchMock).toHaveBeenCalledOnce();
    deferResponse();
    select(api, "8h");
    expect(fetchMock).toHaveBeenNthCalledWith(2, BOARD, "8h");
  });
});
