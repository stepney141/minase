//! Legal move generation, legality checks, and search-oriented capture utilities.

#[cfg(test)]
pub(crate) mod tests;

mod checked;
mod control;
mod expand;
mod generate;
mod gives_check;
mod lion;
mod lion_capture;
mod lion_like;
mod search_captures;
mod virtual_board;

pub use checked::IllegalMove;
pub use gives_check::CheckContext;
pub use search_captures::{CaptureCache, CaptureCandidate, OrdinaryCapturer};

use crate::attacks::{AttackTables, attack_tables};
use crate::board::{Bitboard, Square};
use crate::mv::Move;
use crate::piece::PieceKind;
use crate::position::Position;
use crate::promotion::PromotionChoice;
use crate::rules::MoveRules;

/// 特殊移動を持たない駒種を、公開生成と同じ順序で並べる。
const ORDINARY_KINDS: [PieceKind; 26] = [
    PieceKind::Pawn,
    PieceKind::GoBetween,
    PieceKind::Lance,
    PieceKind::ReverseChariot,
    PieceKind::SideMover,
    PieceKind::VerticalMover,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::DragonHorse,
    PieceKind::DragonKing,
    PieceKind::FreeKing,
    PieceKind::King,
    PieceKind::DrunkElephant,
    PieceKind::FerociousLeopard,
    PieceKind::BlindTiger,
    PieceKind::CopperGeneral,
    PieceKind::SilverGeneral,
    PieceKind::GoldGeneral,
    PieceKind::Kirin,
    PieceKind::Phoenix,
    PieceKind::CrownPrince,
    PieceKind::WhiteHorse,
    PieceKind::Whale,
    PieceKind::FlyingOx,
    PieceKind::FreeBoar,
    PieceKind::FlyingStag,
];

// 根拠: 獅子の捕獲制限（chu-shogi.md 第13条〜第16条）、王手放置の許容（第8条第3項〜第5項）。
// 履歴を分離する理由: docs/adr/keep-game-history-out-of-position-and-movegen.md
/// Generator of position-legal chu shogi moves.
///
/// Generates moves that satisfy piece movement, captures, promotion rules, lion capture
/// restrictions, and the configured [`MoveRules`]. Because chu shogi allows moving into or
/// remaining in check (royal safety is not a legality condition; see the
/// [chu shogi rules](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md)),
/// no post-move royal-safety filter is applied. History-dependent prohibitions under repetition
/// rules repetition:forbid-any and repetition:forbid-fourth are handled separately by [`Game::legal_moves`](crate::Game::legal_moves).
///
/// Holds only a `'static` reference to precomputed attack tables and a `Copy` [`MoveRules`]
/// value, so it is `Send + Sync` and cheap to clone.
///
/// # Examples
///
/// ```
/// use minase_core::{MoveGenerator, Position};
///
/// let position = Position::initial();
/// let generator = MoveGenerator::standard();
///
/// let mut moves = Vec::new();
/// generator.generate_moves(&position, &mut moves);
/// assert!(!moves.is_empty());
///
/// let mut base_moves = Vec::new();
/// let mut scratch = Vec::new();
/// assert!(generator.is_legal_move(&position, moves[0], &mut base_moves, &mut scratch));
/// ```
#[derive(Clone)]
pub struct MoveGenerator {
    /// 利きの前計算テーブル。
    tables: &'static AttackTables,
    /// 採用しているローカルルールの集合。
    rules: MoveRules,
}

impl MoveGenerator {
    /// Creates a generator configured with [`MoveRules::standard`].
    pub fn standard() -> Self {
        Self::new(MoveRules::standard())
    }

    /// Creates a generator configured with the given [`MoveRules`].
    pub fn new(rules: MoveRules) -> Self {
        Self {
            tables: attack_tables(),
            rules,
        }
    }

    /// Appends all position-legal moves for the side to move in `position` to `output`.
    ///
    /// Pieces are visited in [`PieceKind::ALL`] order and, within each piece kind, in ascending
    /// raw square order. For each piece, destinations reachable by fixed steps, slides, or the
    /// first step of a special movement are emitted first in ascending square order. A lion then
    /// emits two-step moves capturing on an intermediate square (ordered by intermediate square,
    /// then destination square), direct jumps in ascending destination order, and finally at most
    /// one *jitto* (adjacent round-trip non-capturing move). A horned falcon or soaring eagle
    /// emits *igui* (stationary capture of an adjacent piece), direct jumps, and two-step
    /// captures in each allowed direction's defined order, followed by at most one *jitto* after
    /// all directions. Promotion choices emit the unpromoted move before the promoted move, or
    /// only the promoted move when promotion is forced.
    ///
    /// Every emitted [`Move`] is in canonical form, never lands on a friendly piece unless
    /// returning to the origin square, and contains no duplicates. [`Self::generate_captures`]
    /// and [`Self::generate_quiets`] preserve the exact relative order of the corresponding moves
    /// in this sequence.
    pub fn generate_moves(&self, position: &Position, output: &mut Vec<Move>) {
        generate::generate_moves::<false, false, false>(
            self,
            position,
            Bitboard::FULL,
            &mut Vec::new(),
            output,
        );
    }

    /// Appends the position-legal moves that capture all remaining opponent royals or give check.
    ///
    /// The appended moves preserve the order and uniqueness of [`Self::generate_moves`].
    /// Check is defined by [`Position::gives_check`]. If the opponent has no royal pieces,
    /// no moves are appended. `base_moves` is reusable scratch storage; its contents after
    /// the call are unspecified.
    pub fn generate_checking_moves(
        &self,
        position: &Position,
        base_moves: &mut Vec<Move>,
        output: &mut Vec<Move>,
    ) {
        let mover = position.side_to_move();
        let royals = position.royal_pieces(mover.opposite());
        if royals.is_empty() {
            return;
        }
        let start = output.len();
        let mut checks = CheckContext::default();
        let dependencies = if royals.popcount() == 1 {
            let royal = royals.lsb().expect("one royal must have a square");
            let attacked = !position
                .attackers_to_by(mover, royal, position.occupied())
                .is_empty();
            checks = CheckContext::with_royal_attack(royal, attacked);
            // If the royal is not attacked, only changes in this set can create an attack.
            (!attacked).then(|| self.tables.attack_dependencies(royal) | royals)
        } else {
            None
        };
        if let Some(dep) = dependencies {
            generate::generate_moves::<false, false, true>(self, position, dep, base_moves, output);
        } else {
            generate::generate_moves::<false, false, false>(
                self,
                position,
                Bitboard::FULL,
                base_moves,
                output,
            );
        }
        output
            .extract_if(start.., |&mut mv| {
                !checks.check_after_move::<true>(position, self, mv, royals)
            })
            .for_each(|_| {});
    }

    /// `from`にある手番側の駒1枚の合法手を`output`へ追記する。
    ///
    /// 追記する列は、[`Self::generate_moves`]の出力から移動元が`from`の手を
    /// 抜き出した列と、要素、重複、順序まで一致する。
    /// `base_moves`は生成開始時に消去する作業領域であり、消去と再利用の契約は
    /// [`Self::generate_captures_with_scratch`]と同じである。呼び出し後の内容を結果として使わない。
    ///
    /// # Panics
    ///
    /// 呼び出し側は`from`に手番側の駒があることを保証する。駒がないか、色が違えばパニックする。
    pub(crate) fn generate_moves_from(
        &self,
        position: &Position,
        from: Square,
        base_moves: &mut Vec<Move>,
        output: &mut Vec<Move>,
    ) {
        self.generate_from::<false>(position, from, base_moves, output);
    }

    // 同じ整列値の手は安定ソートで生成順を保つため、生成順の違いで探索の総ノード数が変わり得る。
    /// Appends all position-legal capturing moves for the side to move in `position` to `output`.
    ///
    /// The appended sequence matches filtering [`Self::generate_moves`] to moves for which
    /// [`Position::captured_squares`] returns at least one square, preserving elements,
    /// uniqueness, and relative order. In canonical form, every move with `mid` captures on the
    /// intermediate square (including *igui*), while moves without `mid` are included only when
    /// an enemy piece occupies `to`, excluding non-capturing *jitto*. Lion capture restrictions
    /// and promotion expansion are identical to [`Self::generate_moves`].
    pub fn generate_captures(&self, position: &Position, output: &mut Vec<Move>) {
        self.generate_captures_with_scratch(position, &mut Vec::new(), output);
    }

    /// Appends the same capturing moves as [`Self::generate_captures`], reusing `base_moves` as
    /// scratch storage to avoid repeated allocations.
    ///
    /// `base_moves` is cleared at the start of each piece's generation and is not touched if the
    /// side to move has no pieces. Callers must treat its contents after the call as unspecified.
    pub fn generate_captures_with_scratch(
        &self,
        position: &Position,
        base_moves: &mut Vec<Move>,
        output: &mut Vec<Move>,
    ) {
        generate::generate_moves::<true, false, false>(
            self,
            position,
            Bitboard::FULL,
            base_moves,
            output,
        );
    }

    /// `from`にある手番側の駒1枚の捕獲を伴う合法手を`output`へ追記する。
    ///
    /// 追記する列は、[`Self::generate_captures`]の出力から移動元が`from`の手を
    /// 抜き出した列と、要素、重複、順序まで一致する。
    /// `base_moves`は生成開始時に消去する作業領域であり、消去と再利用の契約は
    /// [`Self::generate_captures_with_scratch`]と同じである。呼び出し後の内容を結果として使わない。
    ///
    /// # Panics
    ///
    /// 呼び出し側は`from`に手番側の駒があることを保証する。駒がないか、色が違えばパニックする。
    pub(crate) fn generate_captures_from(
        &self,
        position: &Position,
        from: Square,
        base_moves: &mut Vec<Move>,
        output: &mut Vec<Move>,
    ) {
        self.generate_from::<true>(position, from, base_moves, output);
    }

    /// 指定した駒と手番の前提を検査し、捕獲限定か全手かを選んで生成する。
    fn generate_from<const CAPTURES_ONLY: bool>(
        &self,
        position: &Position,
        from: Square,
        base_moves: &mut Vec<Move>,
        output: &mut Vec<Move>,
    ) {
        let piece = position.piece_at(from).expect("from must contain a piece");
        let color = position.side_to_move();
        assert!(
            piece.color() == Some(color),
            "from must contain a side-to-move piece"
        );
        let kind = piece.kind().expect("board piece must have a valid kind");
        generate::generate_piece_moves::<CAPTURES_ONLY, false, false>(
            self,
            position,
            kind,
            from,
            Bitboard::FULL,
            base_moves,
            output,
        );
    }

    /// Appends all position-legal non-capturing moves from [`Self::generate_moves`] to `output`
    /// in the same relative order.
    ///
    /// Quiet moves consist of single-step and sliding moves to empty squares, direct jumps to
    /// empty squares, and *jitto* (adjacent round-trip non-capturing moves). Jumps do not capture
    /// pieces on skipped squares, and two-step moves capturing on an intermediate square
    /// (including *igui*) are excluded. `base_moves` follows the same scratch-buffer contract as
    /// [`Self::generate_captures_with_scratch`].
    pub fn generate_quiets(
        &self,
        position: &Position,
        base_moves: &mut Vec<Move>,
        output: &mut Vec<Move>,
    ) {
        generate::generate_moves::<false, true, false>(
            self,
            position,
            Bitboard::FULL,
            base_moves,
            output,
        );
    }

    /// Returns whether `candidate` is a position-legal move for the side to move in `position`.
    ///
    /// Accepts the exact same set of moves emitted by [`Self::generate_moves`]. For ordinary
    /// pieces, movement reach, lion capture restrictions, and promotion rules are checked
    /// directly. For pieces with two-step special movement ([`PieceKind::Lion`],
    /// [`PieceKind::HornedFalcon`], and [`PieceKind::SoaringEagle`]), the legal moves for the
    /// origin square are generated to also verify canonical form.
    ///
    /// Both `base_moves` and `moves` are caller-supplied scratch buffers (`moves` is cleared at
    /// entry) whose contents after the call should not be relied upon.
    pub fn is_legal_move(
        &self,
        position: &Position,
        candidate: Move,
        base_moves: &mut Vec<Move>,
        moves: &mut Vec<Move>,
    ) -> bool {
        moves.clear();
        let Some(piece) = position.piece_at(candidate.from) else {
            return false;
        };
        let color = position.side_to_move();
        if piece.color() != Some(color) {
            return false;
        }
        let kind = piece.kind().expect("board piece must have a valid kind");
        if matches!(
            kind,
            PieceKind::Lion | PieceKind::HornedFalcon | PieceKind::SoaringEagle
        ) {
            self.generate_moves_from(position, candidate.from, base_moves, moves);
            return moves.contains(&candidate);
        }
        if candidate.mid.is_some()
            || candidate.from == candidate.to
            || position.pieces_of(color).contains(candidate.to)
            || !control::reaches_without_special(
                self.tables,
                position.occupied(),
                color,
                kind,
                candidate.from,
                candidate.to,
            )
        {
            return false;
        }
        if position
            .pieces_of_kind(color.opposite(), PieceKind::Lion)
            .contains(candidate.to)
            && !self.rules.special_move_is_legal(position, candidate)
        {
            return false;
        }
        match self.rules.promotion_choice_for(
            color,
            kind,
            piece.is_promoted(),
            candidate.from,
            candidate.to,
            position.pieces_of(color.opposite()).contains(candidate.to),
            position.promotion_deferred().contains(candidate.from),
        ) {
            PromotionChoice::NoPromotion => !candidate.promote,
            PromotionChoice::PromotionOptional => true,
            PromotionChoice::PromotionForced => candidate.promote,
        }
    }

    /// 利きの前計算テーブルを返す。
    pub(crate) const fn tables(&self) -> &AttackTables {
        self.tables
    }

    /// Returns the [`MoveRules`] configured for this generator.
    pub const fn rules(&self) -> MoveRules {
        self.rules
    }
}
