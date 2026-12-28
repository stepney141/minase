//! 対局の進行管理。着手の受理と検証、終局裁定の呼出し、対局結果の保持を担う。

use super::adjudication::{
    AdjudicationContext, AdjudicationState, AdjudicationUndo, adjudicate_after_move,
    can_capture_last_royal,
};
use super::repetition::{
    RepetitionHistory, repetition_is_forbidden, repetition_key, retain_repetition_allowed_moves,
};
use crate::movegen::MoveGenerator;
use crate::mv::Move;
use crate::piece::Color;
use crate::position::{Position, Undo};
use crate::rules::Rules;

use super::error::{GameError, IllegalMoveCause};
use super::result::{DrawReason, GameResult, GameStatus, WinReason};

// エンジン側での使い分け: MCTSは根の複製に経路の着手を `Game::play` で再生し、審判状態と終局裁定を共有する。
// αβ探索は探索木でこのAPIを呼ばず、最善手を決めた後に対局管理側が呼ぶ。
/// Stateful referee that manages a single chu shogi game from start to finish.
///
/// Owns the current [`Position`], complete [`Rules`], [`MoveGenerator`], repetition and
/// adjudication state, repetition key history, and optional final [`GameResult`]. Enforces
/// history-dependent legality under repetition rules repetition:forbid-any and repetition:forbid-fourth, performs post-move terminal
/// adjudication (royal capture, repetition, piece exhaustion or bare-king adjudication,
/// stalemate, and mate), and rejects moves after the game has ended.
///
/// [`Position`] and [`MoveGenerator`] intentionally remain history-free.
///
/// # Examples
///
/// ```
/// use minase_core::{
///     Color, Game, GameError, GameResult, GameStatus, Rules, WinReason,
/// };
///
/// let mut game = Game::new(Rules::JCSA);
/// let opening = game.legal_moves()[0];
/// assert_eq!(game.play(opening), Ok(GameStatus::Ongoing));
/// assert_eq!(game.ply_count(), 1);
///
/// assert_eq!(
///     game.resign(Color::White),
///     Ok(GameStatus::Finished(GameResult::Win {
///         winner: Color::Black,
///         reason: WinReason::Resignation,
///     }))
/// );
/// assert_eq!(game.play(opening), Err(GameError::GameAlreadyOver));
/// ```
///
/// ```
/// use minase_core::{Game, GameStatus, Rules};
///
/// let mut game = Game::new(Rules::JCSA);
/// let opening = game.legal_moves()[0];
/// let (status, undo) = game.play_with_undo(opening).unwrap();
/// assert_eq!(status, GameStatus::Ongoing);
/// game.unplay(undo);
/// assert_eq!(game.ply_count(), 0);
/// ```
#[derive(Clone)]
pub struct Game {
    /// 現在の局面。
    position: Position,
    /// 対局で採用している完全な規則集合。
    rules: Rules,
    /// 採用規則に基づく合法手生成器。
    generator: MoveGenerator,
    /// 反復履歴・駒枯れ猶予・手数の裁定用状態。
    adjudication: AdjudicationState,
    /// 対局開始から現在までの反復規則のキー。repetition:forbid-any・repetition:forbid-fourthでは成り権保留状態を含めない。
    repetition_key_history: Vec<u64>,
    /// 終局していれば対局結果。
    result: Option<GameResult>,
}

/// Token for reversing one successful [`Game::play_with_undo`] call.
///
/// Pass it to [`Game::unplay`] on the same game, in reverse move order.
pub struct GameUndo {
    position: Undo,
    adjudication: AdjudicationUndo,
    ply: u32,
    key: u64,
}

impl Game {
    /// Returns whether `self` and `other` have identical complete referee state.
    ///
    /// Compares the current [`Position`], full [`Rules`], repetition history, consecutive
    /// attacking move counts, consecutive reversible plies, piece-exhaustion grace state, ply
    /// count, [`GameResult`], and repetition key history. Because the internal [`MoveGenerator`]
    /// is uniquely determined by [`Rules`], it is not compared separately.
    pub fn same_state(&self, other: &Self) -> bool {
        self.position == other.position
            && self.rules == other.rules
            && self.adjudication == other.adjudication
            && self.repetition_key_history == other.repetition_key_history
            && self.result == other.result
    }

    /// Creates a new game from [`Position::initial`] under `rules`.
    pub fn new(rules: Rules) -> Self {
        Self::from_position(rules, Position::initial())
    }

    /// Validates and applies `mv`, then adjudicates the resulting position.
    ///
    /// Adjudication checks run in priority order: royal capture, repetition (repetition:fourfold-draw), piece
    /// exhaustion or bare-king adjudication, stalemate (no legal moves), and mate.
    ///
    /// # Errors
    ///
    /// Returns [`GameError::GameAlreadyOver`] if the game has already finished. Returns
    /// [`GameError::IllegalMove`] with [`IllegalMoveCause::Movement`] if `mv` is not
    /// position-legal, or [`IllegalMoveCause::Repetition`] if `mv` is forbidden by repetition
    /// rule repetition:forbid-any or repetition:forbid-fourth. On any error, `self` (position, repetition history, ply count, and
    /// piece-exhaustion grace state) is left unchanged.
    pub fn play(&mut self, mv: Move) -> Result<GameStatus, GameError> {
        self.play_with_undo(mv).map(|(status, _)| status)
    }

    /// Validates, applies, and adjudicates `mv` exactly as [`Self::play`] does, returning
    /// the new status and a token for reversing the move.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::play`]. On error, the game is left unchanged
    /// and no undo token is returned.
    pub fn play_with_undo(&mut self, mv: Move) -> Result<(GameStatus, GameUndo), GameError> {
        self.ensure_ongoing()?;

        let mover = self.position.side_to_move();
        let opponent_had_royal = !self.position.royal_pieces(mover.opposite()).is_empty();
        let undo = self.position.try_make_move_with_undo(mv, &self.generator)?;
        if repetition_is_forbidden(self.adjudication.repetition(), &self.position) {
            self.position.unmake_move(undo);
            return Err(GameError::IllegalMove {
                mv,
                cause: IllegalMoveCause::Repetition,
            });
        }
        let adjudication_undo = self.adjudication.undo_state();
        let repetition_result =
            self.adjudication
                .record_move(&self.position, &self.generator, mover, mv, &undo);
        let adjudication = adjudicate_after_move(
            &mut self.position,
            AdjudicationContext::new(self.rules, &self.adjudication, &self.generator),
            mover,
            opponent_had_royal,
            repetition_result,
        );
        self.adjudication
            .set_piece_exhaustion_grace(adjudication.piece_exhaustion_grace());
        let key = repetition_key(self.rules.repetition, &self.position);
        self.repetition_key_history.push(key);

        let status = match adjudication.result() {
            Some(result) => self.finish(result),
            None => GameStatus::Ongoing,
        };
        Ok((
            status,
            GameUndo {
                position: undo,
                adjudication: adjudication_undo,
                ply: self.ply_count(),
                key,
            },
        ))
    }

    /// Restores the complete referee state before a successful move.
    ///
    /// The caller must use a token from the same game and undo successful moves in
    /// reverse order. Do not call this after a resignation or an agreed draw.
    ///
    /// # Panics
    ///
    /// Panics if the current ply or last repetition key does not match the token.
    /// These checks do not detect every violation of the caller's preconditions.
    pub fn unplay(&mut self, undo: GameUndo) {
        assert_eq!(self.ply_count(), undo.ply, "undo ply mismatch");
        assert_eq!(
            self.repetition_key_history.last(),
            Some(&undo.key),
            "undo repetition key mismatch",
        );
        self.position.unmake_move(undo.position);
        self.adjudication.unrecord_move(undo.key, undo.adjudication);
        self.repetition_key_history.pop();
        // A successful move could only have been made in an ongoing game.
        self.result = None;
    }

    // 根拠: chu-shogi.md 第21条第6項。
    /// Ends the game by resignation of `color`, awarding victory to `color.opposite()`.
    ///
    /// Accepted regardless of which side is to move.
    ///
    /// # Errors
    ///
    /// Returns [`GameError::GameAlreadyOver`] if the game has already finished.
    pub fn resign(&mut self, color: Color) -> Result<GameStatus, GameError> {
        self.ensure_ongoing()?;
        Ok(self.finish(GameResult::Win {
            winner: color.opposite(),
            reason: WinReason::Resignation,
        }))
    }

    // 根拠: chu-shogi.md 第21条第7項。
    /// Ends the game as a draw by mutual agreement.
    ///
    /// Accepted regardless of which side is to move.
    ///
    /// # Errors
    ///
    /// Returns [`GameError::GameAlreadyOver`] if the game has already finished.
    pub fn agree_draw(&mut self) -> Result<GameStatus, GameError> {
        self.ensure_ongoing()?;
        Ok(self.finish(GameResult::Draw {
            reason: DrawReason::Agreement,
        }))
    }

    /// Returns the final [`GameResult`] if the game has finished, or `None` while ongoing.
    #[inline]
    pub const fn result(&self) -> Option<GameResult> {
        self.result
    }

    /// Returns the current [`GameStatus`].
    #[inline]
    pub const fn status(&self) -> GameStatus {
        match self.result {
            Some(result) => GameStatus::Finished(result),
            None => GameStatus::Ongoing,
        }
    }

    /// Returns a reference to the current [`Position`].
    #[inline]
    pub const fn position(&self) -> &Position {
        &self.position
    }

    // 根拠: chu-shogi.md 第24条第1項、第31条repetition:forbid-any・repetition:forbid-fourthの補充規定。
    /// Returns the sequence of repetition keys from the initial position through the current
    /// position.
    ///
    /// Each key is computed with [`repetition_key`]. Under repetition rule repetition:fourfold-draw, keys include
    /// deferred promotion state; under repetition:forbid-any and repetition:forbid-fourth, deferred promotion state is excluded.
    #[inline]
    pub fn repetition_key_history(&self) -> &[u64] {
        &self.repetition_key_history
    }

    // 根拠: chu-shogi.md 第31条repetition:fourfold-draw。
    /// Under repetition rule repetition:fourfold-draw, returns each player's count of consecutive attacking moves
    /// indexed by [`Color::index`].
    ///
    /// Returns `None` when the game uses repetition rule repetition:forbid-any or repetition:forbid-fourth.
    pub fn consecutive_attacking_moves(&self) -> Option<[u32; 2]> {
        self.adjudication.consecutive_attacking_moves()
    }

    // 根拠: chu-shogi.md 第8条、第20条、第21条第1項・第5項。
    /// Returns whether the side to move can capture all remaining opponent royal pieces in a
    /// single move from the current position.
    ///
    /// When one opponent royal piece remains, checks pseudo-attacks to its square; when two
    /// remain, requires a single legal move capturing both. Capturing moves cannot recreate a
    /// prior position, so repetition filtering is unnecessary. Does not perform adjudication or
    /// modify game state.
    pub fn can_capture_last_royal(&self) -> bool {
        can_capture_last_royal(&self.position, &self.generator)
    }

    // 根拠: chu-shogi.md 第31条。
    /// Returns all legal moves in the current game state.
    ///
    /// Moves forbidden by repetition rule repetition:forbid-any or repetition:forbid-fourth are excluded. Returns an empty vector if the
    /// game has already finished.
    pub fn legal_moves(&self) -> Vec<Move> {
        if self.result.is_some() {
            return Vec::new();
        }

        let mut moves = Vec::new();
        self.generator.generate_moves(&self.position, &mut moves);
        if matches!(
            self.adjudication.repetition(),
            RepetitionHistory::ForbidAny(_) | RepetitionHistory::ForbidFourth(_)
        ) {
            let mut position = self.position.clone();
            retain_repetition_allowed_moves(
                &mut position,
                &self.generator,
                self.adjudication.repetition(),
                &mut moves,
            );
        }
        moves
    }

    /// Returns the [`Rules`] configured for this game.
    #[inline]
    pub const fn rules(&self) -> Rules {
        self.rules
    }

    /// Returns the number of plies played since the start of this game.
    #[inline]
    pub const fn ply_count(&self) -> u32 {
        self.adjudication.ply()
    }

    /// Creates a game starting from an arbitrary [`Position`], such as one parsed by
    /// [`parse_sfen`](crate::parse_sfen).
    ///
    /// Does not validate rule-level position legality (such as royal piece presence or piece
    /// count limits) and does not adjudicate the starting position even if no royal pieces remain
    /// or an exhaustion condition holds. A side that starts without a royal piece does not lose
    /// by royal capture, because that win requires capturing the last royal piece. Records
    /// `position` as the first occurrence at ply 0
    /// without inferring prior history. To reconstruct history from a move list, replay moves
    /// from the base position via [`Self::play`].
    pub fn from_position(rules: Rules, position: Position) -> Self {
        let adjudication = AdjudicationState::new(rules.repetition, &position);
        let key = repetition_key(rules.repetition, &position);
        Self {
            position,
            rules,
            generator: MoveGenerator::new(rules.moves),
            adjudication,
            repetition_key_history: vec![key],
            result: None,
        }
    }

    /// 対局が継続中であることを検査する(第26条第12項)。
    fn ensure_ongoing(&self) -> Result<(), GameError> {
        if self.result.is_some() {
            Err(GameError::GameAlreadyOver)
        } else {
            Ok(())
        }
    }

    /// 対局結果を確定して終局状態を返す。
    fn finish(&mut self, result: GameResult) -> GameStatus {
        debug_assert!(self.result.is_none());
        self.result = Some(result);
        GameStatus::Finished(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PieceKind;
    use crate::rules::{ExhaustionRule, RepetitionRule};
    use crate::test_util::{position, sq};

    impl Game {
        pub(in crate::game) fn exhaustion_grace_for_test(&self) -> bool {
            self.adjudication.piece_exhaustion_grace()
        }
    }

    #[test]
    fn same_state_compares_the_complete_referee_state() {
        for repetition in [
            RepetitionRule::FourfoldDraw,
            RepetitionRule::ForbidAny,
            RepetitionRule::ForbidFourth,
        ] {
            let game = Game::new(Rules {
                repetition,
                ..Rules::JCSA
            });
            assert!(game.same_state(&game.clone()));
            let mut changed = game.clone();
            changed.rules.royal_capture_only = true;
            assert!(!game.same_state(&changed));
            let mut changed = game.clone();
            changed.rules.exhaustion = ExhaustionRule::None;
            assert!(!game.same_state(&changed));
            let mut changed = game.clone();
            changed.adjudication.set_piece_exhaustion_grace(true);
            assert!(!game.same_state(&changed));
            let mut changed = game.clone();
            changed.repetition_key_history.push(0);
            assert!(!game.same_state(&changed));
            let mut changed = game.clone();
            changed.resign(Color::Black).unwrap();
            assert_eq!(game.position(), changed.position());
            assert!(!game.same_state(&changed));
            let mut advanced = game.clone();
            advanced.play(game.legal_moves()[0]).unwrap();
            assert!(!game.same_state(&advanced));
            // 同じ局面と規則でも、手数と反復の状態を失えば一致しない。
            let fresh = Game::from_position(advanced.rules(), advanced.position().clone());
            assert!(!advanced.same_state(&fresh));
        }
    }

    #[test]
    fn same_state_distinguishes_real_histories_ending_at_the_same_position() {
        let start = Game::from_position(
            Rules::JCSA,
            position(
                Color::Black,
                &[
                    (sq(0, 0), Color::Black, PieceKind::King),
                    (sq(3, 3), Color::Black, PieceKind::Rook),
                    (sq(8, 8), Color::White, PieceKind::Rook),
                    (sq(11, 11), Color::White, PieceKind::King),
                ],
            ),
        );
        let [first, second] =
            [(sq(3, 4), sq(8, 7)), (sq(3, 5), sq(8, 6))].map(|(black_middle, white_middle)| {
                let mut game = start.clone();
                for (from, to) in [
                    (sq(3, 3), black_middle),
                    (sq(8, 8), white_middle),
                    (black_middle, sq(3, 3)),
                    (white_middle, sq(8, 8)),
                ] {
                    assert_eq!(
                        game.play(Move {
                            from,
                            mid: None,
                            to,
                            promote: false
                        }),
                        Ok(GameStatus::Ongoing)
                    );
                }
                assert_eq!(game.position(), start.position());
                assert_eq!(game.ply_count(), 4);
                assert!(game.same_state(&game.clone()));
                game
            });
        assert_eq!(first.rules(), second.rules());
        assert_eq!(first.status(), second.status());
        assert_ne!(
            first.repetition_key_history(),
            second.repetition_key_history()
        );
        assert!(!first.same_state(&second));
    }
}
