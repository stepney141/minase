import type { GameSummary } from "./game-view";
import { seatName, tr } from "./i18n";
import type { Seat } from "./seat";
import type { StartPosition } from "./start-position";
import { formatPositionCommand } from "./usi-commands";

export interface GameCopyData {
  readonly ruleSet: string;
  readonly startPosition: StartPosition;
  readonly engineNames: Readonly<Record<Seat, string>>;
  readonly summary: GameSummary;
  readonly moves: readonly string[];
}

export function formatGameCopyText(data: GameCopyData): string {
  return [
    `RuleSet: ${data.ruleSet}`,
    `${seatName("black")}: ${data.engineNames.black}`,
    `${seatName("white")}: ${data.engineNames.white}`,
    tr({
      ja: `結果: ${data.summary.termination?.result ?? data.summary.heading}`,
      en: `Result: ${data.summary.termination?.result ?? data.summary.heading}`,
    }),
    tr({
      ja: `終局理由: ${data.summary.termination?.reason ?? "未確定"}`,
      en: `Reason: ${data.summary.termination?.reason ?? "Undecided"}`,
    }),
    formatPositionCommand(data.startPosition, data.moves),
  ].join("\n");
}
