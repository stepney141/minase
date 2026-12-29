//! Promotion eligibility and promotion-zone checks.
//!
//! Promotion evaluation is kept separate from ruleset configuration in [`rules`](crate::rules) so
//! that move generation, move application, quiescence capture generation, and static exchange
//! evaluation share the same rule logic.

use crate::board::{BOARD_RANKS, Square};
use crate::mv::Move;
use crate::piece::{Color, PieceKind};
use crate::position::Position;
use crate::rules::{MoveRules, PromotionRule};

/// Promotion options available for a move.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PromotionChoice {
    /// The moving piece cannot promote on this move.
    NoPromotion,
    // 規則参照: chu-shogi.md 第18条第5項
    /// The player may choose either to promote or to remain unpromoted.
    PromotionOptional,
    // 規則参照: chu-shogi.md 第30条 deferred-pawn-last-rank-only・forced-last-rank-promotion
    /// The piece must promote; leaving it unpromoted is illegal under the active promotion rules
    /// (such as [`MoveRules::deferred_pawn_last_rank_only`] or [`MoveRules::forced_last_rank_promotion`]).
    PromotionForced,
}

// 規則参照: chu-shogi.md 第3条（敵陣＝相手側の最奥4段）
/// Returns `true` if `square` lies inside `color`'s promotion zone (the four furthest ranks on the
/// opponent's side).
///
/// For [`Color::Black`] this covers ranks `8..12`; for [`Color::White`] it covers ranks `0..4`.
///
/// # Examples
///
/// ```
/// use minase_core::{Color, Square, promotion::in_promotion_zone};
///
/// assert!(in_promotion_zone(Color::Black, Square::new(0, 8).unwrap()));
/// assert!(!in_promotion_zone(Color::Black, Square::new(0, 7).unwrap()));
/// assert!(in_promotion_zone(Color::White, Square::new(0, 3).unwrap()));
/// assert!(!in_promotion_zone(Color::White, Square::new(0, 4).unwrap()));
/// ```
#[inline]
pub const fn in_promotion_zone(color: Color, square: Square) -> bool {
    match color {
        Color::Black => square.rank() >= BOARD_RANKS - 4,
        Color::White => square.rank() < 4,
    }
}

impl MoveRules {
    /// 着手で成りを選択できるかどうかを判定して返す(第18条・第19条・第30条)。
    pub(crate) fn promotion_choice(
        self,
        position: &Position,
        mv: &Move,
        moving_kind: PieceKind,
    ) -> PromotionChoice {
        let Some(piece) = position.piece_at(mv.from) else {
            return PromotionChoice::NoPromotion;
        };
        let Some(color) = piece.color() else {
            return PromotionChoice::NoPromotion;
        };
        let has_capture = position
            .captured_squares(*mv)
            .into_iter()
            .any(|capture| capture.is_some());
        let deferred = position.promotion_deferred().contains(mv.from);

        self.promotion_choice_for(
            color,
            moving_kind,
            piece.is_promoted(),
            mv.from,
            mv.to,
            has_capture,
            deferred,
        )
    }

    // 規則参照: chu-shogi.md 第18条・第19条・第30条 promotion:one-move-recovery〜forced-last-rank-promotion
    /// Determines the [`PromotionChoice`] for a move from explicit piece and endpoint state.
    ///
    /// This method does not require a full [`Position`], so it can also be used for hypothetical
    /// exchange sequences. It applies the standard chu shogi promotion rules together with the
    /// configured local promotion variants ([`Self::promotion`], [`Self::lance_last_rank_rescue`], [`Self::go_between_last_rank_rescue`],
    /// [`Self::deferred_pawn_last_rank_only`], and [`Self::forced_last_rank_promotion`]).
    ///
    /// Promotion-zone entry and exit are checked from `from` and `to` alone without inspecting a
    /// two-step intermediate square, because all pieces with two-step movement
    /// ([`PieceKind::Lion`], [`PieceKind::HornedFalcon`], and [`PieceKind::SoaringEagle`]) cannot
    /// promote. Set `deferred` to `true` when the moving piece on `from` currently has deferred
    /// promotion status (applicable under [`PromotionRule::OneMoveRecovery`], [`PromotionRule::ZoneWithEntryDelay`], and
    /// [`Self::deferred_pawn_last_rank_only`]). For full rule definitions, see the
    /// [chu shogi rules specification](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md).
    #[expect(
        clippy::too_many_arguments,
        reason = "公開APIでは成り済み・捕獲・成り保留の状態を移動元と移動先とは別に指定できる"
    )]
    pub fn promotion_choice_for(
        self,
        color: Color,
        moving_kind: PieceKind,
        is_promoted: bool,
        from: Square,
        to: Square,
        has_capture: bool,
        deferred: bool,
    ) -> PromotionChoice {
        if is_promoted || !moving_kind.can_promote() {
            return PromotionChoice::NoPromotion;
        }

        let from_in_zone = in_promotion_zone(color, from);
        let to_in_zone = in_promotion_zone(color, to);
        let enters_zone = !from_in_zone && to_in_zone;
        let capture_in_or_from_zone = has_capture && (from_in_zone || to_in_zone);
        let reaches_last_rank = match color {
            Color::Black => to.rank() == BOARD_RANKS - 1,
            Color::White => to.rank() == 0,
        };

        if self.deferred_pawn_last_rank_only && moving_kind == PieceKind::Pawn && deferred {
            // 保留歩兵は、採用中の成り規則で成れる着手のうち到達升が最奥段である
            // 着手でのみ、必ず成る(第30条deferred-pawn-last-rank-only)。標準規則では敵陣内の捕獲着手に
            // 限られ、promotion:zone-with-entry-delayでは非捕獲着手も該当する。
            let promotable = capture_in_or_from_zone
                || (self.promotion == PromotionRule::ZoneWithEntryDelay
                    && !has_capture
                    && (from_in_zone || to_in_zone));
            return if promotable && reaches_last_rank {
                PromotionChoice::PromotionForced
            } else {
                PromotionChoice::NoPromotion
            };
        }

        let piece_reaches_last_rank_without_capture = !has_capture
            && reaches_last_rank
            && match moving_kind {
                PieceKind::Pawn => !self.deferred_pawn_last_rank_only,
                PieceKind::Lance => self.lance_last_rank_rescue,
                PieceKind::GoBetween => self.go_between_last_rank_rescue,
                _ => false,
            };
        let zone_delay_promotion = self.promotion == PromotionRule::ZoneWithEntryDelay
            && !has_capture
            && (from_in_zone || to_in_zone)
            && !deferred;
        let recovered_promotion = self.promotion == PromotionRule::OneMoveRecovery
            && from_in_zone
            && to_in_zone
            && !has_capture
            && !deferred;

        if enters_zone
            || capture_in_or_from_zone
            || piece_reaches_last_rank_without_capture
            || zone_delay_promotion
            || recovered_promotion
        {
            if self.forced_last_rank_promotion
                && matches!(moving_kind, PieceKind::Pawn | PieceKind::Lance)
                && reaches_last_rank
            {
                PromotionChoice::PromotionForced
            } else {
                PromotionChoice::PromotionOptional
            }
        } else {
            PromotionChoice::NoPromotion
        }
    }
}
