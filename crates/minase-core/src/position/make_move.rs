//! 着手の適用と巻き戻し、およびその記録。

use super::Position;
use super::zobrist::{ZobristKeys, zobrist_keys};
use crate::board::{Bitboard, Square};
use crate::mv::Move;
use crate::piece::{Color, PieceCode, PieceKind};
use crate::promotion::{PromotionChoice, in_promotion_zone};
use crate::rules::{MoveRules, PromotionRule};

/// Record of a piece captured during a move.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CapturedPiece {
    /// Square on which the piece was captured.
    pub square: Square,
    /// Piece code of the captured piece.
    pub piece: PieceCode,
}

/// State required to revert a move applied by [`Position::make_move_unchecked`].
#[derive(PartialEq, Eq, Debug)]
pub struct Undo {
    /// The move that was applied.
    pub mv: Move,
    /// The moving piece before the move (and before any promotion).
    pub moved_piece_before: PieceCode,
    /// Records of up to two pieces captured by the move.
    pub captured: [Option<CapturedPiece>; 2],
    /// Lion capture restriction (*sakijishi*) square before the move.
    pub previous_lion_taken: Option<Square>,
    /// 着手前のzobristハッシュ。
    pub(crate) previous_zobrist: u64,
    /// 着手前の成り権保留中の駒の集合。
    pub(crate) previous_promotion_deferred: Bitboard,
    /// 着手前の成り権保留状態（promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only）のZobristハッシュ。
    pub(crate) previous_rights_zobrist: u64,
}

/// State required to revert a null move applied by [`Position::make_null_move`].
pub struct NullUndo {
    /// 手番パス前の先獅子トリガー。
    previous_lion_taken: Option<Square>,
}

impl Position {
    /// 手番を反転し、zobristハッシュを更新する。
    #[inline]
    fn flip_side_to_move(&mut self, keys: &ZobristKeys) {
        self.side_to_move = self.side_to_move.opposite();
        self.zobrist ^= keys.side_to_move;
    }

    // 先獅子状態は相手の直後の1手だけに適用されるため手番パスで消滅させる（第15条第4・5項）。
    /// Applies a search-only null move (turn pass) and returns a `NullUndo` token.
    ///
    /// Board pieces and deferred promotion rights (promotion:one-move-recovery, promotion:zone-with-entry-delay, deferred-pawn-last-rank-only) remain unchanged. The side to move
    /// flips and any active lion capture restriction trigger (*sakijishi*) is cleared, because
    /// that restriction applies only to the opponent's immediate reply.
    pub fn make_null_move(&mut self) -> NullUndo {
        let previous_lion_taken = self.lion_taken_by_non_lion;
        let keys = zobrist_keys();
        self.flip_side_to_move(keys);
        self.zobrist ^=
            keys.lion_trigger_state(previous_lion_taken) ^ keys.lion_trigger_state(None);
        self.lion_taken_by_non_lion = None;
        #[cfg(feature = "invariants")]
        self.assert_invariants("make null move", None);
        NullUndo {
            previous_lion_taken,
        }
    }

    /// Reverts a null move recorded in `undo`.
    ///
    /// `undo` must have been returned by [`Position::make_null_move`] on this position, and
    /// nested moves must be reverted in strict last-in, first-out order.
    pub fn unmake_null_move(&mut self, undo: NullUndo) {
        let keys = zobrist_keys();
        self.flip_side_to_move(keys);
        self.zobrist ^= keys.lion_trigger_state(self.lion_taken_by_non_lion)
            ^ keys.lion_trigger_state(undo.previous_lion_taken);
        self.lion_taken_by_non_lion = undo.previous_lion_taken;
        #[cfg(feature = "invariants")]
        self.assert_invariants("unmake null move", None);
    }

    /// 手番を指定した複製を返す。
    ///
    /// 先獅子トリガーは意図的にそのまま保持する。対局管理層の利き調査は、
    /// どちらの合法手を問うかが変わるだけで、直前の着手による一時状態は
    /// 変わらないという解釈を採るためである。
    /// 利き調査用の複製には、先獅子トリガーの升に手番側の駒がないという条件を課さない。
    pub(crate) fn clone_with_side_to_move(&self, side_to_move: Color) -> Self {
        let mut position = self.clone();
        if position.side_to_move != side_to_move {
            position.flip_side_to_move(zobrist_keys());
        }
        position
    }

    /// Applies `mv` without checking legality and returns an [`Undo`] token.
    ///
    /// The caller must pass only a move produced by
    /// [`MoveGenerator::generate_moves`](crate::MoveGenerator::generate_moves) for this exact
    /// position under the same `rules`. Passing an illegal move can panic or silently corrupt the
    /// position, including its Zobrist hashes and lion capture trigger. For checked application,
    /// use [`Position::try_make_move`].
    ///
    /// The update sequence is identical to [`Self::make_move_with_captures_unchecked`].
    ///
    /// # Panics
    ///
    /// Panics if `mv.from` is empty, if `mv.promote` is set for an unpromotable piece, if `mv.to`
    /// remains occupied after removing the moving piece and captured opponent pieces, or if an
    /// invariant check fails when the `invariants` feature is enabled.
    pub fn make_move_unchecked(&mut self, mv: Move, rules: MoveRules) -> Undo {
        self.make_move_with_captures_unchecked(mv, rules, self.captured_squares(mv))
    }

    // 第2段階は第1段階の捕獲後の盤面で行う（chu-shogi.md 第7条第8項）。
    // 成りは着手全体の終了時に適用する（第18条第6項）。
    // 麒麟成りによる獅子捕獲（第15条第7項）、獅子による捕獲・非獅子捕獲の消滅（第15条第4項から第6項）。
    // 記録と足の判定を分ける理由は `docs/adr/record-only-the-lion-capture-square-on-move-and-judge-foot-in-movegen.md` にある。
    /// Applies a legal move using precomputed capture squares and returns an [`Undo`] token.
    ///
    /// The legality preconditions are identical to [`Self::make_move_unchecked`]. In addition,
    /// `capture_squares` must equal the result of [`Self::captured_squares`] for `mv` on this
    /// position. Reusing the precomputed array avoids recomputing captures during piece removal
    /// and promotion evaluation.
    ///
    /// The position is updated in five steps:
    ///
    /// 1. Under deferred promotion rules (anything other than promotion:standard without deferred-pawn-last-rank-only), deferred flags on
    ///    the origin and captured squares are cleared; under promotion:zone-with-entry-delay, waiting flags of the moving side
    ///    expire while deferred-pawn-last-rank-only deferred pawns are preserved.
    /// 2. The moving piece is lifted from `mv.from`, then opponent pieces are removed from the
    ///    intermediate capture square and destination capture square in order.
    /// 3. The moving piece is placed on `mv.to`, promoted if `mv.promote` is true.
    /// 4. For non-promoting moves, deferred promotion rights are recorded according to promotion:one-move-recovery, promotion:zone-with-entry-delay,
    ///    or deferred-pawn-last-rank-only.
    /// 5. The side to move flips and the lion capture restriction trigger (*sakijishi*) is
    ///    updated.
    ///
    /// `rules` is used only for deferred promotion tracking; lion trigger recording is independent
    /// of `rules`. A trigger is recorded when a piece that was not a lion before the move captures
    /// an opponent lion, including when a kirin promotes to a lion on that move. If a horned falcon
    /// or soaring eagle captures two lions in one move, the destination capture square is recorded.
    /// Any move by a lion or any move that captures no lion clears the trigger.
    ///
    /// # Panics
    ///
    /// Panics if `mv.from` does not contain a valid piece, if `mv.promote` is set for an
    /// unpromotable piece, if `mv.to` is still occupied when placing the moved piece, or if an
    /// invariant check fails when the `invariants` feature is enabled.
    pub fn make_move_with_captures_unchecked(
        &mut self,
        mv: Move,
        rules: MoveRules,
        capture_squares: [Option<Square>; 2],
    ) -> Undo {
        let keys = zobrist_keys();
        let previous_zobrist = self.zobrist;
        let previous_promotion_deferred = self.promotion_deferred;
        let previous_rights_zobrist = self.rights_zobrist;
        let previous_lion_taken = self.lion_taken_by_non_lion;
        let moving_piece = self.board[mv.from.raw_index()];
        let moving_kind = moving_piece
            .kind()
            .expect("move origin must contain a valid piece");
        let moving_color = self.side_to_move;
        let tracks_promotion_deferred =
            rules.promotion != PromotionRule::Standard || rules.deferred_pawn_last_rank_only;
        let had_promotion_chance = tracks_promotion_deferred
            && rules.promotion_choice_for(
                moving_color,
                moving_kind,
                moving_piece.is_promoted(),
                mv.from,
                mv.to,
                capture_squares.iter().any(Option::is_some),
                self.promotion_deferred.contains(mv.from),
            ) != PromotionChoice::NoPromotion;
        let was_deferred = self.promotion_deferred.contains(mv.from);
        if tracks_promotion_deferred {
            self.clear_promotion_deferred(mv.from, keys);
            for square in capture_squares.into_iter().flatten() {
                self.clear_promotion_deferred(square, keys);
            }
        }
        if rules.promotion == PromotionRule::ZoneWithEntryDelay {
            // 待機はその側の直後の1手番で満了する(第30条promotion:zone-with-entry-delay)。
            // deferred-pawn-last-rank-onlyの保留歩兵は恒久状態なので消さない。
            let expiring = self.promotion_deferred & self.pieces_of(moving_color);
            for square in expiring {
                let is_deferred_pawn_last_rank_only_pawn = rules.deferred_pawn_last_rank_only
                    && self.piece_at(square).and_then(PieceCode::kind) == Some(PieceKind::Pawn);
                if !is_deferred_pawn_last_rank_only_pawn {
                    self.clear_promotion_deferred(square, keys);
                }
            }
        }
        let moved_piece_before = self.remove_piece(mv.from, keys);
        debug_assert_eq!(moved_piece_before.color(), Some(self.side_to_move));

        let mut captured = [None; 2];
        for (index, square) in capture_squares.into_iter().enumerate() {
            if let Some(square) = square {
                let piece = self.remove_piece(square, keys);
                debug_assert_eq!(piece.color(), Some(self.side_to_move.opposite()));
                captured[index] = Some(CapturedPiece { square, piece });
            }
        }

        let moved_piece_after = if mv.promote {
            moved_piece_before
                .promote()
                .expect("promoting move must have a promotable piece")
        } else {
            moved_piece_before
        };
        self.put_piece(mv.to, moved_piece_after, keys)
            .expect("generated move must end on an empty square");
        let to_in_zone = in_promotion_zone(moving_color, mv.to);
        let enters_zone = !in_promotion_zone(moving_color, mv.from) && to_in_zone;
        let defer_for_one_move_recovery = rules.promotion == PromotionRule::OneMoveRecovery
            && had_promotion_chance
            && !mv.promote
            && to_in_zone;
        let defer_for_zone_with_entry_delay = rules.promotion == PromotionRule::ZoneWithEntryDelay
            && had_promotion_chance
            && !mv.promote
            && enters_zone;
        let defer_for_deferred_pawn_last_rank_only = rules.deferred_pawn_last_rank_only
            && moving_kind == PieceKind::Pawn
            && !mv.promote
            && (was_deferred || had_promotion_chance);
        if defer_for_one_move_recovery
            || defer_for_zone_with_entry_delay
            || defer_for_deferred_pawn_last_rank_only
        {
            debug_assert!(self.promotion_deferred_is_valid(mv.to));
            self.set_promotion_deferred(mv.to, keys);
        }
        self.flip_side_to_move(keys);
        self.lion_taken_by_non_lion = (moved_piece_before.kind() != Some(PieceKind::Lion))
            .then(|| {
                captured
                    .into_iter()
                    .flatten()
                    .filter(|captured| captured.piece.kind() == Some(PieceKind::Lion))
                    .map(|captured| captured.square)
                    .next_back()
            })
            .flatten();
        self.zobrist ^= keys.lion_trigger_state(previous_lion_taken)
            ^ keys.lion_trigger_state(self.lion_taken_by_non_lion);

        #[cfg(feature = "invariants")]
        self.assert_invariants("make move", Some(mv));

        Undo {
            mv,
            moved_piece_before,
            captured,
            previous_lion_taken,
            previous_zobrist,
            previous_promotion_deferred,
            previous_rights_zobrist,
        }
    }

    /// Reverts the move recorded in `undo`.
    ///
    /// `undo` must have been returned by [`Position::make_move_unchecked`] or
    /// [`Position::make_move_with_captures_unchecked`] on this position, and nested moves must be
    /// reverted in strict last-in, first-out order. Violating either requirement can panic or
    /// silently corrupt the position.
    ///
    /// # Panics
    ///
    /// Panics if the origin square or any restored capture square is unexpectedly occupied while
    /// restoring the board, or if an invariant check fails when the `invariants` feature is
    /// enabled.
    pub fn unmake_move(&mut self, undo: Undo) {
        self.side_to_move = self.side_to_move.opposite();
        self.remove_piece_without_hash(undo.mv.to);
        self.put_piece_without_hash(undo.mv.from, undo.moved_piece_before)
            .expect("move origin must be empty while unmaking");
        for captured in undo.captured.into_iter().flatten() {
            self.put_piece_without_hash(captured.square, captured.piece)
                .expect("capture square must be empty while unmaking");
        }
        self.lion_taken_by_non_lion = undo.previous_lion_taken;
        self.zobrist = undo.previous_zobrist;
        #[cfg(not(feature = "invariants"))]
        debug_assert_eq!(self.zobrist, self.recompute_zobrist());
        #[cfg(not(feature = "invariants"))]
        debug_assert_eq!(self.rights_zobrist, self.recompute_rights_zobrist());
        self.promotion_deferred = undo.previous_promotion_deferred;
        #[cfg(not(feature = "invariants"))]
        debug_assert_eq!(
            undo.previous_rights_zobrist,
            self.recompute_rights_zobrist()
        );
        self.rights_zobrist = undo.previous_rights_zobrist;
        #[cfg(feature = "invariants")]
        self.assert_invariants("unmake move", Some(undo.mv));
    }
}

#[cfg(feature = "invariants")]
impl Position {
    /// `invariants`フィーチャで着手、ヌルムーブ、および各取り消しの後に不変条件を検査する。
    ///
    /// [`Self::validate`]が失敗したら、操作名、着手、手番、両Zobrist値の増分値と再計算値、
    /// および盤面の生の駒コードを含む診断でパニックする。
    /// 拡張SFEN用の局面を構築できる場合は、その表記も加える。
    fn assert_invariants(&self, operation: &str, mv: Option<Move>) {
        use crate::notation::sfen::{SetupPosition, to_extended_sfen};
        use std::fmt::Write;

        let Err(error) = self.validate() else {
            return;
        };
        let mut diagnostic = format!(
            "position invariant failed after {operation}: {error}\nmove: {mv:?}\nside to move: {:?}\nzobrist: incremental={:#018x}, recomputed={:#018x}\nrights zobrist: incremental={:#018x}, recomputed={:#018x}\nboard raw codes (rank 0..11, file 0..11):\n",
            self.side_to_move,
            self.zobrist,
            self.recompute_zobrist(),
            self.rights_zobrist,
            self.recompute_rights_zobrist(),
        );
        // PieceCodeのDebug表現は内部のu8をそのまま表示する。
        // 空升・番兵も失わないようにpiece_atではなく盤面配列を読む。
        for rank in 0..12 {
            writeln!(diagnostic, "{:?}", &self.board[rank * 16..rank * 16 + 12])
                .expect("writing to a String cannot fail");
        }
        if let Ok(setup) = SetupPosition::new(self.clone(), self.lion_taken_by_non_lion, 1) {
            writeln!(diagnostic, "extended SFEN: {}", to_extended_sfen(&setup))
                .expect("writing to a String cannot fail");
        }
        panic!("{diagnostic}");
    }
}
