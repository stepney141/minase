import { describe, expect, it } from "vitest";
import { INITIAL_BOARD_SFEN } from "./board";
import {
  DEFAULT_BOARD_ORIENTATION,
  appendKifuEntry,
  createKifuFromStartPosition,
  createKifuState,
  flipBoardOrientation,
  getDisplayedBoardSfen,
  getDisplayedLastMove,
  getDisplayedPly,
  isViewingLivePosition,
  viewKifuPly,
  viewLivePosition,
  viewNextPosition,
  viewPreviousPosition,
  viewRecordedSearches,
} from "./kifu";

const CUSTOM_SFEN = "11k/12/12/12/12/12/12/12/12/12/12/K10G w - 41 12l";

describe("recorded searches", () => {
  const empty = { variations: [] };
  const first = { depth: 3, score: "cp 10", variations: [] };
  const second = { depth: 5, score: "cp 20", variations: [] };
  const fourth = { depth: 7, score: "cp 30", variations: [] };
  const twoMoves = appendKifuEntry(
    appendKifuEntry(createKifuState(INITIAL_BOARD_SFEN), "6i6h", INITIAL_BOARD_SFEN),
    "6d6e",
    INITIAL_BOARD_SFEN,
  );

  it("does not select records for the live position", () => {
    expect(viewRecordedSearches([first, second], twoMoves)).toBeUndefined();
  });

  it("shows Black's first and White's second record at ply two", () => {
    expect(viewRecordedSearches([first, second], viewKifuPly(twoMoves, 2))).toEqual({
      ply: 2, searchInfo: { black: first, white: second }, sourcePly: { black: 1, white: 2 },
    });
  });

  it("shows only Black's record at ply one and no records at the origin", () => {
    expect(viewRecordedSearches([first, second], viewKifuPly(twoMoves, 1))).toEqual({
      ply: 1, searchInfo: { black: first, white: empty }, sourcePly: { black: 1 },
    });
    expect(viewRecordedSearches([first, second], viewKifuPly(twoMoves, 0))).toEqual({
      ply: 0, searchInfo: { black: empty, white: empty }, sourcePly: {},
    });
  });

  it("shows White's record at ply one when White starts", () => {
    const kifu = appendKifuEntry(createKifuState(CUSTOM_SFEN), "1a2a", INITIAL_BOARD_SFEN);
    expect(viewRecordedSearches([first], viewKifuPly(kifu, 1))).toEqual({
      ply: 1, searchInfo: { black: empty, white: first }, sourcePly: { white: 1 },
    });
  });

  it("uses total ply for the seats and offsets the records by the loaded ply count", () => {
    const loaded = createKifuFromStartPosition(
      { baseSfen: INITIAL_BOARD_SFEN, moves: ["6i6h"] }, [INITIAL_BOARD_SFEN],
    );
    const kifu = appendKifuEntry(appendKifuEntry(loaded, "6d6e", INITIAL_BOARD_SFEN), "7i7h", INITIAL_BOARD_SFEN);
    expect(viewRecordedSearches([first, second], viewKifuPly(kifu, 1))).toEqual({
      ply: 1, searchInfo: { black: empty, white: empty }, sourcePly: {},
    });
    expect(viewRecordedSearches([first, second], viewKifuPly(kifu, 2))).toEqual({
      ply: 2, searchInfo: { black: empty, white: first }, sourcePly: { white: 2 },
    });
    expect(viewRecordedSearches([first, second], viewKifuPly(kifu, 3))).toEqual({
      ply: 3, searchInfo: { black: second, white: first }, sourcePly: { black: 3, white: 2 },
    });
  });

  it("shows the empty third record rather than looking back to the first", () => {
    const threeMoves = appendKifuEntry(twoMoves, "7i7h", INITIAL_BOARD_SFEN);
    const fourMoves = appendKifuEntry(threeMoves, "7d7e", INITIAL_BOARD_SFEN);
    expect(viewRecordedSearches([first, second, empty, fourth], viewKifuPly(fourMoves, 4))).toEqual({
      ply: 4, searchInfo: { black: empty, white: fourth }, sourcePly: { black: 3, white: 4 },
    });
  });

  it("shows no sources anywhere in a kifu made only of loaded moves", () => {
    const kifu = createKifuFromStartPosition(
      { baseSfen: INITIAL_BOARD_SFEN, moves: ["6i6h", "6d6e"] }, [INITIAL_BOARD_SFEN, INITIAL_BOARD_SFEN],
    );
    for (const ply of [0, 1, 2]) {
      expect(viewRecordedSearches([], viewKifuPly(kifu, ply))).toEqual({
        ply, searchInfo: { black: empty, white: empty }, sourcePly: {},
      });
    }
  });

  it("rejects a missing record in a nonempty game history", () => {
    expect(() => viewRecordedSearches([first], viewKifuPly(twoMoves, 2)))
      .toThrow("missing search record for ply 2");
  });
});

describe("kifu and position navigation", () => {
  it("records loaded moves and their boards from the origin, following the latest board", () => {
    const first = "10k1/12/12/12/12/12/12/12/12/12/12/K10G b";
    const second = "10k1/12/12/12/12/12/12/12/12/12/12/K9G1 w";
    const kifu = createKifuFromStartPosition(
      { baseSfen: CUSTOM_SFEN, moves: ["1a2a", "1l2l"] }, [first, second],
    );
    expect(kifu.initialBoardSfen).toBe(CUSTOM_SFEN);
    expect(kifu.loadedPlyCount).toBe(2);
    expect(kifu.entries).toEqual([
      { move: "1a2a", boardSfen: first },
      { move: "1l2l", boardSfen: second },
    ]);
    expect(isViewingLivePosition(kifu)).toBe(true);
    expect(getDisplayedPly(kifu)).toBe(2);
  });

  it("starts at the origin without any records when there are no loaded moves", () => {
    const kifu = createKifuFromStartPosition({ baseSfen: CUSTOM_SFEN, moves: [] }, []);
    expect(kifu.loadedPlyCount).toBe(0);
    expect(kifu.entries).toEqual([]);
    expect(getDisplayedPly(kifu)).toBe(0);
    expect(getDisplayedBoardSfen(kifu)).toBe(CUSTOM_SFEN);
  });

  it("stores the board after every move and navigates without mutating history", () => {
    const initial = createKifuState("initial-board");
    const afterFirst = appendKifuEntry(initial, "a1a2", "board-after-1");
    const live = appendKifuEntry(afterFirst, "b1b2", "board-after-2");
    const firstPly = viewKifuPly(live, 1);
    const initialPosition = viewPreviousPosition(firstPly);
    const forward = viewNextPosition(initialPosition);

    expect(initial.entries).toEqual([]);
    expect(afterFirst.entries).toEqual([
      { move: "a1a2", boardSfen: "board-after-1" },
    ]);
    expect(live.entries).toHaveLength(2);
    expect(getDisplayedPly(live)).toBe(2);
    expect(getDisplayedBoardSfen(live)).toBe("board-after-2");
    expect(isViewingLivePosition(live)).toBe(true);
    expect(getDisplayedBoardSfen(firstPly)).toBe("board-after-1");
    expect(getDisplayedBoardSfen(initialPosition)).toBe("initial-board");
    expect(getDisplayedBoardSfen(forward)).toBe("board-after-1");
  });

  it("keeps a selected past position fixed when a live move is appended", () => {
    const live = appendKifuEntry(
      createKifuState("initial-board"),
      "a1a2",
      "board-after-1",
    );
    const past = viewKifuPly(live, 1);
    const updated = appendKifuEntry(past, "b1b2", "board-after-2");

    expect(getDisplayedPly(updated)).toBe(1);
    expect(getDisplayedBoardSfen(updated)).toBe("board-after-1");
    expect(isViewingLivePosition(updated)).toBe(false);
    expect(getDisplayedBoardSfen(viewLivePosition(updated))).toBe("board-after-2");
  });

  it("enters live mode after advancing past the latest selected ply", () => {
    const live = appendKifuEntry(
      createKifuState("initial-board"),
      "a1a2",
      "board-after-1",
    );
    const latestPastPosition = viewKifuPly(live, 1);
    const returnedLive = viewNextPosition(latestPastPosition);

    expect(isViewingLivePosition(returnedLive)).toBe(true);
    expect(viewPreviousPosition(returnedLive).viewedPly).toBe(0);
  });

  it("rejects a ply outside the available history", () => {
    expect(() => viewKifuPly(createKifuState("initial-board"), 1)).toThrow(
      RangeError,
    );
  });

  it("returns the move before the displayed position", () => {
    const initial = createKifuState("initial-board");
    const first = appendKifuEntry(initial, "1a1b", "board-after-1");
    const live = appendKifuEntry(first, "2a2b", "board-after-2");

    expect(getDisplayedLastMove(initial)).toBeUndefined();
    expect(getDisplayedLastMove(viewKifuPly(live, 1))).toBe("1a1b");
    expect(getDisplayedLastMove(live)).toBe("2a2b");
  });
});

describe("board orientation", () => {
  it("starts with Black at the bottom and flips in both directions", () => {
    expect(DEFAULT_BOARD_ORIENTATION).toBe("black");
    expect(flipBoardOrientation("black")).toBe("white");
    expect(flipBoardOrientation("white")).toBe("black");
  });
});
