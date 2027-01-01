// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import type { GameView } from "./game-view";
import { boardPanelTemplate } from "./board-panel";
import { createStatusCard } from "./status-card";

afterEach(() => document.body.replaceChildren());

describe("ponder activity", () => {
  it.each([
    { activity: "awaiting-human-move", engine: "あなた", label: "手番 · 入力待ち" },
    { activity: "searching", engine: "HaChu", label: "手番 · 思考中" },
  ] as const)("shows pondering alongside $activity and clears it after the search ends", ({ activity, engine, label }) => {
    document.body.innerHTML = boardPanelTemplate();
    const card = createStatusCard(document.body);
    const snapshot: GameView = {
      phase: "playing",
      activeSeat: "white",
      turnActivity: activity,
      ponderingSeats: ["black"],
    };
    const engineNames = { black: "Minase", white: engine };
    card.render({ snapshot, engineNames });
    expect(document.querySelector("#black-activity")?.textContent).toBe("先読み中");
    expect(document.querySelector("#white-activity")?.textContent).toBe(label);
    expect(document.querySelector("#black-seat")?.classList.contains("active")).toBe(false);
    expect(document.querySelector("#white-seat")?.classList.contains("active")).toBe(true);
    card.render({ snapshot: { ...snapshot, ponderingSeats: [] }, engineNames });
    expect(document.querySelector("#black-activity")?.textContent).toBe("");
    card.render({ snapshot: { ...snapshot, phase: "finished", ponderingSeats: [] }, engineNames });
    expect(document.querySelector("#black-activity")?.textContent).toBe("");
    expect(document.querySelector("#white-activity")?.textContent).toBe("");
  });
});
