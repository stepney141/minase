import type { PositionPreview } from "@stepney141/minase-chushogi-ui/position-preview";
import { tr } from "@stepney141/minase-chushogi-ui/i18n";
import { position_preview } from "../wasm/rules.js";
import { initializeRules } from "./rules-wasm";

export async function fetchPositionPreview(
  base: string,
  moves: readonly string[],
  rules: string,
): Promise<PositionPreview> {
  await initializeRules();
  // The binding splits its string arguments on ASCII whitespace.
  const preview = position_preview(base, [moves.join(" ")], rules);
  if (preview.boards.length !== moves.length || preview.canonicalMoves.length !== moves.length) {
    throw new Error(tr({
      ja: "入力した着手数と盤面照会の結果が一致しません。",
      en: "The position preview does not match the number of supplied moves.",
    }));
  }
  return preview;
}
