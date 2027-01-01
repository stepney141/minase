/** The extended SFEN after the moves, the board at each ply, and the canonical move sequence. */
export interface PositionPreview {
  readonly sfen: string;
  readonly boards: readonly string[];
  readonly canonicalMoves: readonly string[];
}

/**
 * Applies `moves` to the extended SFEN `base` using the canonical rule expression `rules` and returns the preview.
 * Each app supplies its own implementation; the start position editor calls it before applying a start position.
 */
export type PositionPreviewQuery = (
  base: string,
  moves: readonly string[],
  rules: string,
) => Promise<PositionPreview>;
