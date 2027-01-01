import type { Evaluation } from "../../crates/engine/web/protocol";
import { tr } from "@stepney141/minase-chushogi-ui/i18n";
import type { Seat } from "@stepney141/minase-chushogi-ui/seat";

export interface EngineEntry {
  readonly name: string;
  readonly protocol: "usi";
  readonly evaluation: Evaluation;
}

export type EngineAssignment = Readonly<Partial<Record<Seat, string>>>;

export async function fetchEngines(): Promise<EngineEntry[]> {
  return [
    { name: tr({ ja: "A型NNUE", en: "Type-A NNUE" }), protocol: "usi", evaluation: "nnue" },
    { name: tr({ ja: "PST＋FM", en: "PST+FM" }), protocol: "usi", evaluation: "pst" },
  ];
}
