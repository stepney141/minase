import { describe, expect, it } from "vitest";

import type { GameView } from "./game-view";
import { activityLabel, describeGame } from "./game-summary";

function snapshot(overrides: Partial<GameView>): GameView {
  return {
    phase: "idle",
    ponderingSeats: [],
    ...overrides,
  };
}

describe("game summary", () => {
  it("shows the pre-game heading before the first snapshot", () => {
    expect(describeGame(undefined)).toEqual({ heading: "対局前" });
  });

  it.each([
    ["idle", "対局前"],
    ["handshake", "エンジン接続中"],
    ["ready", "開始可能"],
    ["starting", "対局準備中"],
    ["playing", "対局中"],
    ["finished", "対局終了"],
  ] as const)("shows %s without termination information", (phase, heading) => {
    expect(describeGame(snapshot({ phase }))).toEqual({ heading });
  });

  it.each([
    ["black", "先手勝ち"],
    ["white", "後手勝ち"],
  ] as const)("shows the %s winner and the termination reason", (winner, result) => {
    expect(describeGame(snapshot({
      phase: "finished",
      outcome: { kind: "win", winner, reason: "投了" },
    }))).toEqual({
      heading: "対局終了",
      termination: { result, reason: "投了" },
    });
  });

  it("shows a draw and its termination reason", () => {
    expect(describeGame(snapshot({
      phase: "finished",
      outcome: { kind: "draw", reason: "repetition" },
    }))).toEqual({
      heading: "対局終了",
      termination: { result: "引き分け", reason: "repetition" },
    });
  });

  it.each(["finished", "handshake", "ready"] as const)("retains cancellation information during %s", (phase) => {
    expect(describeGame(snapshot({
      phase,
      outcome: { kind: "cancelled", reason: "利用者が中止しました。" },
    }))).toEqual({
      heading: "中止",
      termination: { result: "中止", reason: "利用者が中止しました。" },
    });
  });

  it.each([
    "エンジンの読み込みに失敗しました。",
    "ランチャーとの接続が切れました。",
  ])("shows an abnormal stop with the reason %s", (terminationReason) => {
    expect(describeGame(snapshot({
      phase: "stopped",
      terminationReason,
    }))).toEqual({
      heading: "異常停止",
      termination: { result: "異常停止", reason: terminationReason },
    });
  });

  it("reports an unknown reason when an abnormal stop has none", () => {
    expect(describeGame(snapshot({ phase: "stopped" }))).toEqual({
      heading: "異常停止",
      termination: { result: "異常停止", reason: "不明" },
    });
  });

  it.each([
    "エンジンが終了しました。",
    "再起動に失敗しました。",
  ])("prioritizes an abnormal stop after a cancellation: %s", (terminationReason) => {
    expect(describeGame(snapshot({
      phase: "stopped",
      outcome: { kind: "cancelled", reason: "利用者が中止しました。" },
      terminationReason,
    }))).toEqual({
      heading: "異常停止",
      termination: { result: "異常停止", reason: terminationReason },
    });
  });
});

describe("turn activity labels", () => {
  it.each([
    ["checking-position", "局面確認中"],
    ["awaiting-human-move", "入力待ち"],
    ["searching", "思考中"],
    ["pondering", "先読み中"],
  ] as const)("describes %s", (activity, label) => {
    expect(activityLabel(activity)).toBe(label);
  });
});
