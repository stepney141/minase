import type { GameSummary, GameView } from "./game-view";
import { seatName, tr } from "./i18n";

export function describeGame(snapshot: GameView | undefined): GameSummary {
  if (snapshot?.phase === "stopped") {
    return {
      heading: tr({ ja: "異常停止", en: "Stopped by error" }),
      termination: {
        result: tr({ ja: "異常停止", en: "Stopped by error" }),
        reason: snapshot.terminationReason ?? tr({ ja: "不明", en: "Unknown" }),
      },
    };
  }
  if (snapshot?.outcome?.kind === "cancelled") {
    return {
      heading: tr({ ja: "中止", en: "Aborted" }),
      termination: { result: tr({ ja: "中止", en: "Aborted" }), reason: snapshot.outcome.reason },
    };
  }
  if (snapshot?.outcome?.kind === "win") {
    return {
      heading: tr({ ja: "対局終了", en: "Game over" }),
      termination: {
        result: tr({
          ja: `${seatName(snapshot.outcome.winner)}勝ち`,
          en: `${seatName(snapshot.outcome.winner)} wins`,
        }),
        reason: snapshot.outcome.reason,
      },
    };
  }
  if (snapshot?.outcome?.kind === "draw") {
    return {
      heading: tr({ ja: "対局終了", en: "Game over" }),
      termination: { result: tr({ ja: "引き分け", en: "Draw" }), reason: snapshot.outcome.reason },
    };
  }
  if (snapshot === undefined) return { heading: tr({ ja: "対局前", en: "Before the game" }) };
  switch (snapshot.phase) {
    case "idle":
      return { heading: tr({ ja: "対局前", en: "Before the game" }) };
    case "handshake":
      return { heading: tr({ ja: "エンジン接続中", en: "Connecting to engine" }) };
    case "ready":
      return { heading: tr({ ja: "開始可能", en: "Ready to start" }) };
    case "starting":
      return { heading: tr({ ja: "対局準備中", en: "Preparing game" }) };
    case "playing":
      return { heading: tr({ ja: "対局中", en: "Game in progress" }) };
    case "finished":
      return { heading: tr({ ja: "対局終了", en: "Game over" }) };
  }
}

export function activityLabel(
  activity: NonNullable<GameView["turnActivity"]> | "pondering",
): string {
  switch (activity) {
    case "checking-position":
      return tr({ ja: "局面確認中", en: "Checking position" });
    case "awaiting-human-move":
      return tr({ ja: "入力待ち", en: "Waiting for your move" });
    case "searching":
      return tr({ ja: "思考中", en: "Thinking" });
    case "pondering":
      return tr({ ja: "先読み中", en: "Pondering" });
  }
}
