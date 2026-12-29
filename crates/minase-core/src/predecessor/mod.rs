//! Reverse move generation for enumerating one-ply predecessor positions.
//!
//! For move rules `R`, let `Moves_R(p)` be the set of legal moves from position `p` and
//! `Next_R(p, m)` be the position obtained by applying move `m` to `p`. Given a target position
//! `q`, [`PredecessorGenerator::generate_predecessors`] returns the exact set
//! `{ p in A | exists m in Moves_R(p) such that Next_R(p, m) = q }`, where equality compares all
//! fields of [`Position`].
//!
//! The domain `A` consists of all positions satisfying three groups of local conditions:
//!
//! 1. [`Position::validate`] succeeds, including consistency of both Zobrist hashes.
//! 2. For each player, the count of pieces grouped by origin kind does not exceed the initial
//!    starting stock. The origin of an unpromoted piece is its own kind, and the origin of a
//!    promoted piece is [`PieceKind::unpromoted`].
//! 3. Transient states for deferred promotion and lion capture restrictions (*sakijishi*) satisfy
//!    the local consistency rules below.
//!
//! For deferred promotion flags, every set square must hold an unpromoted, promotable piece inside
//! its owner's promotion zone. Under `promotion:standard` without `deferred-pawn-last-rank-only`, the set must be empty; under `promotion:standard` with
//! `deferred-pawn-last-rank-only`, only pawns may be marked; under `promotion:zone-with-entry-delay`, each side may have at most one waiting piece
//! excluding `deferred-pawn-last-rank-only` deferred pawns.
//!
//! When a lion capture trigger square is recorded, all three conditions must hold:
//!
//! 1. The recorded square is either empty or holds a non-lion piece or promoted lion belonging to
//!    the side that just moved.
//! 2. The side to move is missing at least one lion-origin or kirin-origin piece from its initial
//!    starting stock.
//! 3. If the recorded square is empty, the side that just moved has at least one horned falcon or
//!    soaring eagle on the board.
//!
//! Completeness is guaranteed relative to `A`; reachability from [`Position::initial`] is not
//! tested.

// 順方向生成器で候補を検証する理由は
// `docs/adr/verify-predecessor-candidates-with-forward-movegen.md` にある。

mod material;
mod reverse;
mod transient;

use std::fmt;

use crate::board::Bitboard;
use crate::movegen::MoveGenerator;
use crate::piece::{Color, PieceKind};
use crate::position::{Position, PositionError};
use crate::rules::{MoveRules, PromotionRule};

/// Generator that enumerates all one-ply predecessor positions under a given [`MoveRules`].
///
/// The generator holds no mutable state across calls and implements [`Send`] and [`Sync`]. It
/// accepts only [`MoveRules`] because repetition and bare-king / exhaustion rules do not change
/// single-position move legality.
///
/// # Examples
///
/// ```
/// use minase_core::{MoveGenerator, MoveRules, Position, PredecessorGenerator};
///
/// let initial = Position::initial();
/// let mut moves = Vec::new();
/// MoveGenerator::standard().generate_moves(&initial, &mut moves);
///
/// let mut target = initial.clone();
/// target.make_move_unchecked(moves[0], MoveRules::standard());
///
/// let predecessors = PredecessorGenerator::standard().generate_predecessors(&target)?;
/// assert!(predecessors.contains(&initial));
/// # Ok::<(), minase_core::PredecessorError>(())
/// ```
#[derive(Clone)]
pub struct PredecessorGenerator {
    /// 候補着手の合法性と再適用を検証する順方向生成器。
    forward: MoveGenerator,
}

impl PredecessorGenerator {
    /// Creates a generator using the standard move rules (`lion-counter:protected` and `promotion:standard`).
    pub fn standard() -> Self {
        Self::new(MoveRules::standard())
    }

    /// Creates a generator using the specified `rules`.
    pub fn new(rules: MoveRules) -> Self {
        Self {
            forward: MoveGenerator::new(rules),
        }
    }

    /// Enumerates all distinct predecessor positions that reach `target` in one legal move.
    ///
    /// The returned order is unspecified and `target` is left unmodified. All movement forms
    /// (including lion power, *igui*, *jitto*, and two-piece captures), promotions, and transient
    /// states are reversed. A predecessor that can reach `target` via multiple distinct moves
    /// (such as *jitto* moves by different pieces) is returned only once. If `target` is valid
    /// and has no predecessor in domain `A`, `Ok(Vec::new())` is returned.
    ///
    /// # Errors
    ///
    /// Validates `target` against all domain `A` conditions documented in the
    /// [`predecessor`](crate::predecessor) module and returns the corresponding
    /// [`PredecessorError`] on violation.
    pub fn generate_predecessors(
        &self,
        target: &Position,
    ) -> Result<Vec<Position>, PredecessorError> {
        membership(self.forward.rules(), target)?;
        Ok(reverse::generate(&self.forward, target))
    }
}

/// Error returned when a target position violates the input preconditions of
/// [`PredecessorGenerator::generate_predecessors`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PredecessorError {
    /// The position failed internal invariant checks in [`Position::validate`].
    InvalidPosition(
        /// The underlying invariant violation.
        PositionError,
    ),
    /// A player has more pieces of a given origin kind than exist in the starting position.
    MaterialExceedsInitial {
        /// The player whose piece count exceeded the starting stock.
        color: Color,
        /// The unpromoted origin piece kind.
        origin: PieceKind,
        /// The number of pieces of this origin found on the board.
        found: u8,
        /// The maximum allowed count from the starting position.
        maximum: u8,
    },
    // 成り権保留集合の不整合（第30条 promotion:standard・promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only）。
    /// The deferred promotion set is inconsistent with the active [`MoveRules`].
    ///
    /// Returned when the set is non-empty under `promotion:standard` without `deferred-pawn-last-rank-only`, contains a non-pawn under
    /// `promotion:standard` with `deferred-pawn-last-rank-only`, or has two or more non-`deferred-pawn-last-rank-only`-pawn waiting pieces for one side under `promotion:zone-with-entry-delay`.
    RuleStateMismatch,
    // 先獅子の記録升の局所条件違反（第15条）。
    /// The recorded lion capture trigger square violates one of the three local conditions
    /// documented in [`predecessor`](crate::predecessor).
    InvalidLionState,
}

impl fmt::Display for PredecessorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPosition(error) => write!(formatter, "invalid position: {error}"),
            Self::MaterialExceedsInitial {
                color,
                origin,
                found,
                maximum,
            } => write!(
                formatter,
                "material exceeds initial stock: {color:?} {origin:?}: {found} > {maximum}"
            ),
            Self::RuleStateMismatch => {
                write!(formatter, "promotion state does not match move rules")
            }
            Self::InvalidLionState => write!(formatter, "invalid lion-capture state"),
        }
    }
}

impl std::error::Error for PredecessorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidPosition(error) => Some(error),
            _ => None,
        }
    }
}

/// [`predecessor`](crate::predecessor)で定める集合Aへの所属を検査する。
fn membership(rules: MoveRules, position: &Position) -> Result<(), PredecessorError> {
    let found = base_membership(rules, position)?;
    lion_membership(position, lion_missing(&found, position.side_to_move()))
}

/// 記録升に依存しない盤面・在庫・成り権保留の条件を基底候補で検査する。
fn base_membership(
    rules: MoveRules,
    position: &Position,
) -> Result<material::Inventory, PredecessorError> {
    position
        .validate()
        .map_err(PredecessorError::InvalidPosition)?;
    let found = material::count(position);
    let initial = material::initial();
    for color in Color::ALL {
        for origin in PieceKind::ALL {
            let found = found[color.index()][origin.index()];
            let maximum = initial[color.index()][origin.index()];
            if found > maximum {
                return Err(PredecessorError::MaterialExceedsInitial {
                    color,
                    origin,
                    found,
                    maximum,
                });
            }
        }
    }

    let mut waiting = [0; 2];
    for square in position.promotion_deferred().iter() {
        let piece = position.piece_at(square).expect("validated deferred piece");
        let pawn = piece.kind() == Some(PieceKind::Pawn);
        match rules.promotion {
            PromotionRule::Standard if !rules.deferred_pawn_last_rank_only || !pawn => {
                return Err(PredecessorError::RuleStateMismatch);
            }
            PromotionRule::ZoneWithEntryDelay if !(rules.deferred_pawn_last_rank_only && pawn) => {
                let count = &mut waiting[piece.color().expect("validated owner").index()];
                *count += 1;
                if *count > 1 {
                    return Err(PredecessorError::RuleStateMismatch);
                }
            }
            _ => {}
        }
    }

    Ok(found)
}

/// 手番側の獅子由来または麒麟由来の駒が初期在庫から欠けているかを返す。
fn lion_missing(found: &material::Inventory, side: Color) -> bool {
    [PieceKind::Lion, PieceKind::Kirin].iter().any(|kind| {
        found[side.index()][kind.index()] < material::initial()[side.index()][kind.index()]
    })
}

/// [`predecessor`](crate::predecessor)の局所条件を満たす先獅子の記録升の集合を返す。
///
/// 記録升は、直前着手側(`side_to_move().opposite()`)の非獅子駒または麒麟由来の
/// 成獅子がある升か、直前着手側に角鷹または飛鷲がある場合の空升である(第15条)。
/// 手番側の獅子在庫の条件は含めず、呼び出し側が[`lion_missing`]で判定する。
fn lion_record_squares(position: &Position) -> Bitboard {
    let previous = position.side_to_move().opposite();
    let mut squares = Bitboard::EMPTY;
    for square in position.pieces_of(previous).iter() {
        let piece = position.piece_at(square).expect("own square has a piece");
        if piece.kind() != Some(PieceKind::Lion) || piece.is_promoted() {
            squares.set(square);
        }
    }
    let lion_like = position.pieces_of_kind(previous, PieceKind::HornedFalcon)
        | position.pieces_of_kind(previous, PieceKind::SoaringEagle);
    if !lion_like.is_empty() {
        squares |= !position.occupied();
    }
    squares
}

/// 先獅子の記録升だけに依存する集合Aの条件を検査する。
///
/// 盤面・在庫・保留集合を検査済みの局面では、この検査だけを再適用する。
fn lion_membership(position: &Position, missing: bool) -> Result<(), PredecessorError> {
    match position.lion_capture_square() {
        None => Ok(()),
        Some(square) if missing && lion_record_squares(position).contains(square) => Ok(()),
        Some(_) => Err(PredecessorError::InvalidLionState),
    }
}

/// 生成器の共有に必要な自動トレイトを常時検査する。
const fn assert_send_sync<T: Send + Sync>() {}
const _: () = assert_send_sync::<PredecessorGenerator>();

#[cfg(test)]
mod tests;
