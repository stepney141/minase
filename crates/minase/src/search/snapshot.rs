//! 探索開始時の対局の写し。MCTSの経路再生とαβ探索への入力を同じ対局から作る。

use crate::search::error::SearchError;
use crate::search::{DRAW_SCORE, DRAW_VALUE_LIMIT, MULTI_PV_LIMIT};
use minase_core::game::{Game, GameStatus};
use minase_core::mv::Move;
use minase_core::position::Position;
use minase_core::rules::{MoveRules, RepetitionRule};
use std::num::NonZeroUsize;

/// Repetition rule active during search, along with any root-state counters required by that rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchRepetition {
    /// Fourfold repetition adjudication (`repetition:fourfold-draw`), carrying each player's consecutive attacking-move
    /// count at the root.
    FourfoldDraw {
        /// Consecutive attacking moves by each side at the root, indexed by
        /// [`minase_core::Color::index`].
        consecutive_attacking_moves: [u32; 2],
    },
    /// Prohibition on repeating any prior position (`repetition:forbid-any`).
    ForbidAny,
    /// Prohibition on a fourth occurrence of any position (`repetition:forbid-fourth`).
    ForbidFourth,
}

impl SearchRepetition {
    /// 同一局面のキーを作るための反復規則を返す。
    pub(super) const fn rule(self) -> RepetitionRule {
        match self {
            Self::FourfoldDraw { .. } => RepetitionRule::FourfoldDraw,
            Self::ForbidAny => RepetitionRule::ForbidAny,
            Self::ForbidFourth => RepetitionRule::ForbidFourth,
        }
    }
}

/// Immutable game snapshot passed into a search.
///
/// Captures the root [`Position`], [`MoveRules`], repetition history, and filtered root candidate
/// moves. When the `native` feature is enabled, it also retains a clone of the root [`Game`] so
/// PV-MCTS can replay paths through rule adjudication. The draw score from the root side to
/// move's perspective defaults to [`DRAW_SCORE`] and can be adjusted with
/// [`Self::with_draw_value`].
#[derive(Clone)]
pub struct SearchSnapshot {
    /// 根の対局。αβ探索の人工履歴を使う単体試験に限り`None`。
    #[cfg(feature = "native")]
    game: Option<Game>,
    /// MultiPVの設定値。
    multi_pv: NonZeroUsize,
    /// 探索を開始する局面。
    pub(super) position: Position,
    /// 探索内で着手へ適用する規則。
    pub(super) rules: MoveRules,
    /// 採用中の反復規則と、規則が要する根の時点の状態。
    pub(super) repetition: SearchRepetition,
    /// 根の手番側から見た引き分けの値。
    pub(super) draw_value: i32,
    /// 対局開始から現局面までの反復規則のキー。repetition:forbid-any・repetition:forbid-fourthでは成り権保留状態を含めない。
    pub(super) history_keys: Vec<u64>,
    /// 探索の根で調べる候補手。
    pub(super) root_moves: Vec<Move>,
}

impl SearchSnapshot {
    // chu-shogi.md 第31条 repetition:fourfold-draw の反復勝ち・反復負けによる根の候補手の選別。
    /// Constructs an immutable search snapshot from an ongoing [`Game`].
    ///
    /// Under fourfold repetition ([`RepetitionRule::FourfoldDraw`]), if any legal move forces an immediate
    /// repetition win, only those winning moves are retained as root candidates. Otherwise, moves
    /// that immediately lose by repetition (either on the move itself or on the opponent's reply)
    /// are filtered out unless every legal move loses immediately. Candidate ordering from
    /// [`Game::legal_moves`] is preserved, and other repetition rules do not filter root moves.
    /// See [the chu shogi rule book](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md)
    /// for details of repetition adjudication.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::FinishedGame`] if `game` has already finished, or
    /// [`SearchError::NoLegalMoves`] if the ongoing position has no legal moves.
    pub fn from_game(game: &Game) -> Result<Self, SearchError> {
        if matches!(game.status(), GameStatus::Finished(_)) {
            return Err(SearchError::FinishedGame);
        }
        let mut root_moves = game.legal_moves();
        let classified = game.repetition_root_moves();
        if !classified.winning().is_empty() {
            root_moves.retain(|mv| classified.winning().contains(mv));
        } else if classified.losing().len() < root_moves.len() {
            root_moves.retain(|mv| !classified.losing().contains(mv));
        }
        let repetition = match game.rules().repetition {
            RepetitionRule::FourfoldDraw => SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: game
                    .consecutive_attacking_moves()
                    .expect("a fourfold-draw game must track consecutive attacking moves"),
            },
            RepetitionRule::ForbidAny => SearchRepetition::ForbidAny,
            RepetitionRule::ForbidFourth => SearchRepetition::ForbidFourth,
        };
        if root_moves.is_empty() {
            return Err(SearchError::NoLegalMoves);
        }
        Ok(Self {
            #[cfg(feature = "native")]
            game: Some(game.clone()),
            position: game.position().clone(),
            rules: game.rules().moves,
            repetition,
            history_keys: game.repetition_key_history().to_vec(),
            root_moves,
            draw_value: DRAW_SCORE,
            multi_pv: NonZeroUsize::MIN,
        })
    }

    /// MCTSの経路再生に使う根の対局を借用する。
    #[cfg(feature = "native")]
    pub(super) fn game(&self) -> Option<&Game> {
        self.game.as_ref()
    }

    /// Sets the draw score in centipawns from the root side to move's perspective.
    ///
    /// Alpha-beta search applies this value to `repetition:fourfold-draw` repetition draws. PV-MCTS game search applies
    /// it to all draws regardless of rule or reason.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::InvalidDrawValue`] if `draw_value.abs() > DRAW_VALUE_LIMIT` (see
    /// [`DRAW_VALUE_LIMIT`]).
    pub fn with_draw_value(mut self, draw_value: i32) -> Result<Self, SearchError> {
        if !(-DRAW_VALUE_LIMIT..=DRAW_VALUE_LIMIT).contains(&draw_value) {
            return Err(SearchError::InvalidDrawValue { value: draw_value });
        }
        self.draw_value = draw_value;
        Ok(self)
    }

    /// Sets the requested number of principal variations (`MultiPV`).
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::InvalidMultiPv`] if `multi_pv` is outside `1..=MULTI_PV_LIMIT` (see
    /// [`MULTI_PV_LIMIT`]).
    pub fn with_multi_pv(mut self, multi_pv: usize) -> Result<Self, SearchError> {
        let value = NonZeroUsize::new(multi_pv)
            .filter(|value| value.get() <= MULTI_PV_LIMIT)
            .ok_or(SearchError::InvalidMultiPv { value: multi_pv })?;
        self.multi_pv = value;
        Ok(self)
    }

    /// Returns the configured `MultiPV` count.
    ///
    /// The actual number of lines reported is `self.multi_pv().get().min(self.root_moves().len())`.
    pub const fn multi_pv(&self) -> NonZeroUsize {
        self.multi_pv
    }

    /// Returns the draw score in centipawns from the root side to move's perspective.
    pub const fn draw_value(&self) -> i32 {
        self.draw_value
    }

    /// Returns the root [`Position`] to search.
    pub const fn position(&self) -> &Position {
        &self.position
    }

    /// Returns the [`MoveRules`] applied to moves during search.
    pub const fn rules(&self) -> MoveRules {
        self.rules
    }

    /// Returns the active [`SearchRepetition`] rule and root-state counters.
    pub const fn repetition(&self) -> SearchRepetition {
        self.repetition
    }

    /// Returns the sequence of repetition keys from the start of the game through the root
    /// position.
    ///
    /// Under `repetition:forbid-any` and `repetition:forbid-fourth`, deferred promotion state is excluded from these keys.
    pub fn history_keys(&self) -> &[u64] {
        &self.history_keys
    }

    /// Returns the candidate moves to search at the root.
    pub fn root_moves(&self) -> &[Move] {
        &self.root_moves
    }
}

/// 置換表に使う探索局面キーを計算する。repetition:fourfold-drawの反復規則のキーと同じ値である。
///
/// 第24条第1項dが区別する成り権の保留状態は、promotion:one-move-recovery、promotion:zone-with-entry-delay、deferred-pawn-last-rank-onlyでは駒配置だけで決まらず、次の合法手を変える。
/// そのため駒配置と手番の[`Position::zobrist`]に[`Position::rights_zobrist`]を合成する。
/// 先獅子の状態は`zobrist()`側に含まれる。
pub(super) fn search_key(position: &Position) -> u64 {
    position.zobrist() ^ position.rights_zobrist()
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::Rules;

    impl SearchSnapshot {
        /// 人工履歴から構築する。MCTSはこの入力を拒否する。
        pub(in crate::search) fn from_parts(
            position: Position,
            rules: MoveRules,
            repetition: SearchRepetition,
            history_keys: Vec<u64>,
            root_moves: Vec<Move>,
        ) -> Result<Self, SearchError> {
            if root_moves.is_empty() {
                return Err(SearchError::NoLegalMoves);
            }
            Ok(Self {
                #[cfg(feature = "native")]
                game: None,
                position,
                rules,
                repetition,
                history_keys,
                root_moves,
                draw_value: DRAW_SCORE,
                multi_pv: NonZeroUsize::MIN,
            })
        }
    }

    // MultiPVの設定契約: 既定値1、境界を含む1..=35,856。
    #[test]
    fn multi_pv_defaults_and_validates_bounds() {
        let snapshot = SearchSnapshot::from_game(&Game::new(Rules::JCSA)).unwrap();
        assert_eq!(snapshot.multi_pv().get(), 1);
        for value in [1, 35_856] {
            assert_eq!(
                snapshot
                    .clone()
                    .with_multi_pv(value)
                    .unwrap()
                    .multi_pv()
                    .get(),
                value
            );
        }
        for value in [0, 35_857, usize::MAX] {
            assert!(
                matches!(snapshot.clone().with_multi_pv(value), Err(SearchError::InvalidMultiPv { value: rejected }) if rejected == value)
            );
        }
    }
}
