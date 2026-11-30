//! 静止探索で必要な捕獲だけを直接出力する生成経路。
//!
//! 通常駒は[`MoveGenerator::collect_ordinary_capturers`]で利きをノードの初期化時に1回だけ求め、
//! 取る駒の価値の群ごとに[`MoveGenerator::emit_ordinary_captures`]で対象升との積を出力する。
//! この出力は、公開の[`MoveGenerator::generate_captures`]から通常駒による対象升への手を
//! 抜き出した部分列と、要素、順序、および捕獲升まで一致する。
//! 獅子、角鷹、飛鷲は経由升でも取るので、到達升だけで選別せず、
//! [`MoveGenerator::generate_special_captures`]で全捕獲を別に生成する。
//! 方式を採る理由は`docs/adr/generate-qsearch-captures-by-value-group-per-piece.md`にある。

use super::control::{
    capture_targets_without_special, piece_control_without_special, special_step_destinations,
};
use super::expand::promoting_variant;
use super::generate::single_step_origins;
use super::lion::generate_lion_double_and_jumps;
use super::lion_like::generate_lion_like_double_and_jumps;
use super::{MoveGenerator, ORDINARY_KINDS};
use crate::attacks::{SpecialMovement, movement_profile, movement_profile_data};
use crate::board::{Bitboard, Square};
use crate::mv::Move;
use crate::piece::{PieceCode, PieceKind};
use crate::position::Position;
use crate::promotion::PromotionChoice;

/// A search-oriented capture candidate carrying its moving piece code and captured squares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureCandidate {
    /// Canonical capturing [`Move`].
    pub mv: Move,
    /// Moving piece code before promotion expansion.
    pub piece: PieceCode,
    /// Captured square at each movement stage (`None` when a stage does not capture).
    pub captured: [Option<Square>; 2],
}

/// Precomputed capture targets for an ordinary piece (one without two-step special movement).
///
/// Built once per node by [`MoveGenerator::collect_ordinary_capturers`] and consumed by
/// [`MoveGenerator::emit_ordinary_captures`].
#[derive(Clone, Copy)]
pub struct OrdinaryCapturer {
    pub(crate) from: Square,
    pub(crate) kind: PieceKind,
    pub(crate) piece: PieceCode,
    pub(crate) captures: Bitboard,
}

/// Reusable scratch buffer for validating special-piece captures in
/// [`MoveGenerator::is_legal_capture`].
#[derive(Default)]
pub struct CaptureCache {
    captures: Vec<CaptureCandidate>,
}

impl MoveGenerator {
    // 理由: docs/adr/probe-the-tt-before-the-qsearch-stand-pat-and-blend-fail-highs-toward-beta.md
    /// Returns whether `mv` is a lion hit-and-run capture excluded from quiescence search and
    /// transposition-table capture validation.
    ///
    /// Returns `true` only when the moving piece is a [`PieceKind::Lion`], `mv.mid` contains an
    /// enemy piece, `mv.to` is empty before the move, and `mv.to != mv.from`. Stationary captures
    /// (*igui*), double captures, single-step captures, direct jump captures, and all moves by
    /// [`PieceKind::HornedFalcon`] or [`PieceKind::SoaringEagle`] return `false`.
    pub fn is_excluded_lion_capture(position: &Position, mv: Move) -> bool {
        position
            .piece_at(mv.from)
            .is_some_and(|piece| piece.kind() == Some(PieceKind::Lion))
            && mv.mid.is_some_and(|mid| {
                position
                    .piece_at(mid)
                    .is_some_and(|piece| piece.color() == Some(position.side_to_move().opposite()))
            })
            && position.piece_at(mv.to).is_none()
            && mv.to != mv.from
    }

    /// Emits all legal captures by special pieces ([`PieceKind::Lion`],
    /// [`PieceKind::HornedFalcon`], and [`PieceKind::SoaringEagle`]) in the same relative order
    /// as [`Self::generate_captures`].
    ///
    /// Because special pieces can capture on intermediate squares, they are not filtered by
    /// destination mask. Callers that want quiescence-search filtering must apply
    /// [`Self::is_excluded_lion_capture`] themselves.
    pub fn generate_special_captures(
        &self,
        position: &Position,
        output: &mut impl FnMut(CaptureCandidate),
    ) {
        let color = position.side_to_move();
        for kind in [
            PieceKind::Lion,
            PieceKind::HornedFalcon,
            PieceKind::SoaringEagle,
        ] {
            for from in position.pieces_of_kind(color, kind) {
                let piece = position.piece_at(from).expect("capture origin has a piece");
                self.generate_special_piece_captures(position, from, piece, output);
            }
        }
    }

    /// 特殊駒1枚の捕獲を生成し、置換表の手の検査にも使う。
    fn generate_special_piece_captures(
        &self,
        position: &Position,
        from: Square,
        piece: PieceCode,
        output: &mut impl FnMut(CaptureCandidate),
    ) {
        let color = position.side_to_move();
        let kind = piece.kind().expect("capture origin has a kind");
        let enemy = position.pieces_of(color.opposite());
        let lions = position.pieces_of_kind(color.opposite(), PieceKind::Lion);
        let special = movement_profile_data(movement_profile(kind)).special;
        let mut emit = |mv: Move| {
            let captured = mv
                .capture_candidates()
                .map(|s| s.filter(|&s| enemy.contains(s)));
            self.push_capture(
                position,
                kind,
                piece,
                lions,
                CaptureCandidate {
                    mv,
                    piece,
                    captured,
                },
                output,
            );
        };
        let steps =
            (piece_control_without_special(self.tables(), position.occupied(), color, kind, from)
                | special_step_destinations(self.tables(), color, from, special))
                & enemy;
        for to in steps {
            emit(Move {
                from,
                mid: None,
                to,
                promote: false,
            });
        }
        match special {
            SpecialMovement::Lion => generate_lion_double_and_jumps::<true, false>(
                self.tables(),
                position,
                color,
                from,
                &mut emit,
            ),
            SpecialMovement::LionLike(profile) => {
                generate_lion_like_double_and_jumps::<true, false>(
                    position, color, from, profile, &mut emit,
                )
            }
            SpecialMovement::None => {
                unreachable!("special capture generator requires a special piece")
            }
        }
    }

    /// Collects ordinary pieces able to capture squares in `allowed` and returns the union of
    /// pseudo-attacked target squares.
    ///
    /// `allowed` must be a subset of enemy-occupied squares in `position`. Capturers are appended
    /// to `output` in the same piece-kind and origin order as [`Self::generate_moves`], allowing
    /// [`Self::emit_ordinary_captures`] to reuse the computed attack sets across value groups.
    pub fn collect_ordinary_capturers(
        &self,
        position: &Position,
        allowed: Bitboard,
        output: &mut Vec<OrdinaryCapturer>,
    ) -> Bitboard {
        let mut targets = Bitboard::EMPTY;
        if allowed.is_empty() {
            return targets;
        }
        let color = position.side_to_move();
        for kind in ORDINARY_KINDS {
            let origins = if matches!(kind, PieceKind::Pawn | PieceKind::GoBetween) {
                single_step_origins(position, kind, allowed)
            } else {
                position.pieces_of_kind(color, kind)
            };
            for from in origins {
                if let Some(capturer) = self.ordinary_capturer(position, from, kind, allowed) {
                    targets |= capturer.captures;
                    output.push(capturer);
                }
            }
        }
        targets
    }

    /// 通常駒1枚の捕獲可能升を求め、候補がある場合だけ駒コードを読む。
    /// 到達範囲と各方向の最初の遮蔽を調べるので、全利きと対象升の積に一致する。
    fn ordinary_capturer(
        &self,
        position: &Position,
        from: Square,
        kind: PieceKind,
        allowed: Bitboard,
    ) -> Option<OrdinaryCapturer> {
        let captures = capture_targets_without_special(
            self.tables(),
            position.occupied(),
            position.side_to_move(),
            kind,
            from,
            allowed,
        );
        (!captures.is_empty()).then(|| OrdinaryCapturer {
            from,
            kind,
            piece: position.piece_at(from).expect("capture origin has a piece"),
            captures,
        })
    }

    /// Emits legal ordinary-piece captures to `targets` from precomputed `capturers`.
    ///
    /// `capturers` must preserve the order produced by [`Self::collect_ordinary_capturers`] for
    /// the same `position`, and `targets` must be a subset of the `allowed` mask passed to that
    /// call. The emitted sequence matches filtering [`Self::generate_captures`] to ordinary-piece
    /// captures landing on `targets` in elements, relative order, and captured squares.
    pub fn emit_ordinary_captures(
        &self,
        position: &Position,
        capturers: &[OrdinaryCapturer],
        targets: Bitboard,
        output: &mut impl FnMut(CaptureCandidate),
    ) {
        let lions = position.pieces_of_kind(position.side_to_move().opposite(), PieceKind::Lion);
        for capturer in capturers {
            for to in capturer.captures & targets {
                self.push_capture(
                    position,
                    capturer.kind,
                    capturer.piece,
                    lions,
                    CaptureCandidate {
                        mv: Move {
                            from: capturer.from,
                            mid: None,
                            to,
                            promote: false,
                        },
                        piece: capturer.piece,
                        captured: [None, Some(to)],
                    },
                    output,
                );
            }
        }
    }

    // 探索での検査はノードの初期化の後に行うので、ここで求めた利きを初期化へ引き継がない。
    /// Returns whether `mv` is a legal capture accepted by quiescence search.
    ///
    /// Equivalent to checking whether `mv` appears in [`Self::generate_captures`] and is not
    /// excluded by [`Self::is_excluded_lion_capture`]. Uses `cache` as scratch storage for
    /// special pieces (cleared at entry).
    pub fn is_legal_capture(
        &self,
        position: &Position,
        mv: Move,
        cache: &mut CaptureCache,
    ) -> bool {
        cache.clear();
        let Some(piece) = position.piece_at(mv.from) else {
            return false;
        };
        if Self::is_excluded_lion_capture(position, mv)
            || piece.color() != Some(position.side_to_move())
            || position
                .captured_squares(mv)
                .into_iter()
                .all(|s| s.is_none())
        {
            return false;
        }
        let kind = piece.kind().expect("capture origin has a kind");
        if matches!(
            movement_profile_data(movement_profile(kind)).special,
            SpecialMovement::None
        ) {
            if mv.mid.is_some() {
                return false;
            }
            let enemy = position.pieces_of(position.side_to_move().opposite());
            if let Some(capturer) = self.ordinary_capturer(position, mv.from, kind, enemy)
                && capturer.captures.contains(mv.to)
            {
                let mut legal = false;
                self.emit_ordinary_captures(
                    position,
                    &[capturer],
                    Bitboard::from_squares([mv.to]),
                    &mut |candidate| legal |= candidate.mv == mv,
                );
                return legal;
            }
            false
        } else {
            self.generate_special_piece_captures(position, mv.from, piece, &mut |candidate| {
                cache.captures.push(candidate)
            });
            cache.captures.iter().any(|candidate| candidate.mv == mv)
        }
    }

    /// 獅子捕獲のときだけ規則を検査し、成りを展開して直接出力する。
    /// 生成済みの駒コードと捕獲升を使い、捕獲升に相手の獅子がある場合だけ捕獲制限を調べる。
    /// 成駒と成れない駒では成りの判定を省く。
    fn push_capture(
        &self,
        position: &Position,
        kind: PieceKind,
        piece: PieceCode,
        lions: Bitboard,
        candidate: CaptureCandidate,
        output: &mut impl FnMut(CaptureCandidate),
    ) {
        if candidate
            .captured
            .into_iter()
            .flatten()
            .any(|s| lions.contains(s))
            && !self.rules().special_move_is_legal(position, candidate.mv)
        {
            return;
        }
        let choice = if piece.is_promoted() || !kind.can_promote() {
            PromotionChoice::NoPromotion
        } else {
            self.rules().promotion_choice_for(
                position.side_to_move(),
                kind,
                piece.is_promoted(),
                candidate.mv.from,
                candidate.mv.to,
                candidate.captured.iter().any(Option::is_some),
                position.promotion_deferred().contains(candidate.mv.from),
            )
        };
        if !matches!(choice, PromotionChoice::PromotionForced) {
            output(candidate);
        }
        if !matches!(choice, PromotionChoice::NoPromotion) {
            output(CaptureCandidate {
                mv: promoting_variant(candidate.mv),
                ..candidate
            });
        }
    }
}

impl CaptureCache {
    /// Clears buffered capture candidates while retaining allocated capacity.
    pub fn clear(&mut self) {
        self.captures.clear();
    }

    /// 試験で領域の再利用を確認するため、候補を保持できる容量を返す。
    #[cfg(any(test, feature = "test-util"))]
    #[doc(hidden)]
    pub fn capacity(&self) -> usize {
        self.captures.capacity()
    }
}
