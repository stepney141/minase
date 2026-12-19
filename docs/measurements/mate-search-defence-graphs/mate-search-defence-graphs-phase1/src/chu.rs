use std::hash::{Hash, Hasher};

use minase_core::movegen::CheckContext;
use minase_core::{
    BOARD_RANKS, BOARD_SQUARE_COUNT, Bitboard, Color, Game, GameResult, GameStatus, Move,
    MoveGenerator, PieceCode, PieceKind, Position, PositionBuilder, Rules, Square, WinReason,
    repetition_key,
};

use crate::graph::{Board, Outcome, Role, Stop};
use crate::profile::{Work, time};

pub(crate) const AUDIT_ATTACKER: Color = Color::Black;
pub(crate) const RULES: Rules = Rules::JCSA;

#[derive(Clone)]
pub(crate) struct Key {
    pieces: [PieceCode; BOARD_SQUARE_COUNT],
    deferred: Bitboard,
    side: Color,
    lion_capture: Option<Square>,
    hash: u64,
}

impl Key {
    pub(crate) fn from_position(position: &Position) -> Self {
        let mut pieces = [PieceCode::EMPTY; BOARD_SQUARE_COUNT];
        for square in position.occupied() {
            pieces[square.dense_index()] = position.piece_at(square).expect("occupied square");
        }
        Self {
            pieces,
            deferred: position.promotion_deferred(),
            side: position.side_to_move(),
            lion_capture: position.lion_capture_square(),
            hash: repetition_key(RULES.repetition, position),
        }
    }

    pub(crate) fn audit_identity(&self) -> ([PieceCode; BOARD_SQUARE_COUNT], Color) {
        (self.pieces, self.side)
    }

    pub(crate) fn position(&self) -> Position {
        let mut builder = PositionBuilder::new(self.side);
        for (square, code) in Square::all().zip(self.pieces.iter().copied()) {
            if !code.is_empty() {
                builder.put(square, code).expect("recorded board square");
            }
        }
        for square in self.deferred {
            builder
                .mark_promotion_deferred(square)
                .expect("recorded promotion state");
        }
        let mut position = builder.finish().expect("recorded position is valid");
        position
            .set_lion_capture(self.lion_capture)
            .expect("recorded lion capture state");
        position
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.pieces == other.pieces
            && self.side == other.side
            && self.lion_capture == other.lion_capture
            && self.deferred == other.deferred
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        hasher.write_u64(self.hash);
    }
}

pub(crate) struct Chu {
    generator: MoveGenerator,
    attacker: Color,
}

impl Chu {
    pub(crate) fn new(attacker: Color) -> Self {
        Self {
            generator: MoveGenerator::new(RULES.moves),
            attacker,
        }
    }

    pub(crate) fn initial_game(position: Position) -> Game {
        time(Work::CreateGame, || Game::from_position(RULES, position))
    }

    // Order only; adjudication is still done when the reply is actually visited.
    fn partition_evasions(&self, game: &Game, moves: &mut [Move]) -> usize {
        let mut position = game.position().clone();
        let mut evasions = 0;
        for index in 0..moves.len() {
            let undo = position.make_move_unchecked(moves[index], RULES.moves);
            let royals = position.royal_pieces(position.side_to_move().opposite());
            let still_checked = match royals.popcount() {
                1 => !position
                    .attackers_to_by(
                        position.side_to_move(),
                        royals.lsb().expect("one royal"),
                        position.occupied(),
                    )
                    .is_empty(),
                2 => {
                    let mut captures = Vec::new();
                    self.generator.generate_captures(&position, &mut captures);
                    captures
                        .into_iter()
                        .any(|mv| captures_all_royals(&position, royals, mv))
                }
                _ => false,
            };
            position.unmake_move(undo);
            if !still_checked {
                moves[evasions..=index].rotate_right(1);
                evasions += 1;
            }
        }
        evasions
    }

    // A real R1 history may prevent an attacker mate from being adjudicated because of a
    // drawing move. Check that any allowed attack that continues still admits a royal capture.
    fn check_attacker_mated(
        &self,
        position: &Position,
        charge: &mut impl FnMut() -> Result<(), Stop>,
    ) -> Result<(), Stop> {
        let mut probe = Self::initial_game(position.clone());
        for attack in self.attacks(&probe) {
            charge()?;
            let (status, undo) = probe
                .play_with_undo(attack)
                .map_err(|_| Stop::RefereeState)?;
            match status {
                GameStatus::Finished(GameResult::Win { winner, .. }) if winner == self.attacker => {
                    return Err(Stop::RefereeState);
                }
                GameStatus::Finished(_) => {}
                GameStatus::Ongoing => {
                    let board = probe.position();
                    let royals = board.royal_pieces(self.attacker);
                    let capture = probe
                        .legal_moves()
                        .into_iter()
                        .find(|&mv| captures_all_royals(board, royals, mv))
                        .ok_or(Stop::RefereeState)?;
                    charge()?;
                    let (captured, undo_capture) = probe
                        .play_with_undo(capture)
                        .map_err(|_| Stop::RefereeState)?;
                    if captured
                        != GameStatus::Finished(GameResult::Win {
                            winner: self.attacker.opposite(),
                            reason: WinReason::RoyalCapture,
                        })
                    {
                        return Err(Stop::RefereeState);
                    }
                    probe.unplay(undo_capture);
                }
            }
            probe.unplay(undo);
        }
        Ok(())
    }
}

impl Board for Chu {
    type Key = Key;
    type Move = Move;
    type Cursor = Game;

    fn role(&self, key: &Key) -> Role {
        if key.side == self.attacker {
            Role::Attack
        } else {
            Role::Defend
        }
    }

    fn key(&self, game: &Game) -> Key {
        time(Work::Key, || Key::from_position(game.position()))
    }

    fn has_grace(&self, game: &Game) -> bool {
        grace_after_ongoing(game.position())
    }

    fn resume(&self, key: &Key, grace: Option<&Game>) -> Game {
        match grace {
            Some(game) => game.clone(),
            None => Self::initial_game(time(Work::RebuildPosition, || key.position())),
        }
    }

    fn attacks(&self, game: &Game) -> Vec<Move> {
        let position = game.position();
        let royals = position.royal_pieces(self.attacker.opposite());
        let mut checks = CheckContext::default();
        let mut moves = time(Work::Moves, || game.legal_moves());
        time(Work::Checks, || {
            moves.retain(|&mv| {
                captures_all_royals(position, royals, mv)
                    || checks.gives_check(position, &self.generator, mv)
            });
        });
        moves
    }

    fn replies(&self, game: &Game) -> Vec<Move> {
        time(Work::Moves, || game.legal_moves())
    }

    fn can_capture_last_royal(&self, game: &Game) -> bool {
        time(Work::Checks, || game.can_capture_last_royal())
    }

    fn order_evasions(&self, game: &Game, moves: &mut [Move]) -> usize {
        time(Work::OrderReplies, || self.partition_evasions(game, moves))
    }

    fn royal_capture(&self, game: &Game) -> Option<Move> {
        if !self.can_capture_last_royal(game) {
            return None;
        }
        let position = game.position();
        let royals = position.royal_pieces(position.side_to_move().opposite());
        let mut moves = Vec::new();
        time(Work::Moves, || {
            self.generator.generate_captures(position, &mut moves)
        });
        moves
            .into_iter()
            .find(|&mv| captures_all_royals(position, royals, mv))
    }

    fn visit<T, C>(
        &self,
        game: &mut Game,
        mv: Move,
        context: &mut C,
        charge: impl Fn(&mut C) -> Result<(), Stop>,
        ongoing: impl FnOnce(&mut Game, &mut C) -> Result<T, Stop>,
    ) -> Result<Outcome<T>, Stop> {
        let (status, undo) =
            time(Work::PlayGame, || game.play_with_undo(mv)).map_err(|_| Stop::IllegalMove)?;
        let result = match status {
            GameStatus::Ongoing => ongoing(game, context).map(Outcome::Ongoing),
            GameStatus::Finished(GameResult::Win { winner, .. }) if winner == self.attacker => {
                Ok(Outcome::AttackerWin)
            }
            GameStatus::Finished(GameResult::Win {
                reason: WinReason::Mate,
                ..
            }) => self
                .check_attacker_mated(game.position(), &mut || charge(context))
                .map(|()| Outcome::SafeTerminal),
            GameStatus::Finished(_) => Ok(Outcome::SafeTerminal),
        };
        time(Work::PlayGame, || game.unplay(undo));
        result
    }
}

fn captures_all_royals(position: &Position, royals: Bitboard, mv: Move) -> bool {
    !royals.is_empty() && {
        let captured = position.captured_squares(mv);
        royals
            .into_iter()
            .all(|square| captured.contains(&Some(square)))
    }
}

// JCSA exposes no grace flag. For an already adjudicated ongoing position, the
// qualifying E0 material either started grace or would have finished the game.
// Do not use this predicate on an arbitrary start position or to decide a result.
fn grace_after_ongoing(position: &Position) -> bool {
    let royals = Color::ALL.map(|side| position.royal_pieces(side));
    if royals.iter().any(|pieces| pieces.is_empty()) {
        return false;
    }
    let living = Color::ALL.map(|side| {
        let last = if side == Color::Black {
            BOARD_RANKS - 1
        } else {
            0
        };
        let dead = Bitboard::from_squares(
            (position.pieces_of_kind(side, PieceKind::Pawn)
                | position.pieces_of_kind(side, PieceKind::Lance))
            .into_iter()
            .filter(|square| square.rank() == last),
        );
        position.pieces_of(side) & !dead
    });
    let extra = match living.map(|pieces| pieces.popcount()) {
        [2, 1] => Color::Black.index(),
        [1, 2] => Color::White.index(),
        _ => return false,
    };
    if let Some(square) = (living[extra] & !royals[extra]).lsb() {
        let piece = position.piece_at(square).expect("extra piece");
        if !piece.is_promoted()
            && matches!(piece.kind(), Some(PieceKind::Pawn | PieceKind::GoBetween))
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests;
