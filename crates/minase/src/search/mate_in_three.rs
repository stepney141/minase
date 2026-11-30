//! Check-only forced-win solver within three plies using full [`Game`] adjudication.
//!
//! The attacking side may play only checks or captures of the opponent's last royal piece, while
//! the defending side considers all legal replies. Positions where the defender has two royal
//! pieces (both King and Crown Prince) are skipped and return [`Verdict::TwoRoyals`]; a defensive
//! reply that promotes a Drunk Elephant into a second royal piece also refutes the attack.
//!
//! This module does not depend on any search algorithm, evaluation function, or the `native`
//! Cargo feature.
//!
//! # Example
//!
//! ```
//! use minase::search::mate_in_three::{Verdict, mate_in_three};
//! use minase_core::{Color, Game, PieceCode, PieceKind, PositionBuilder, Rules, Square};
//!
//! // No forced three-ply checkmate exists from the starting position.
//! let opening = Game::new(Rules::JCSA);
//! assert_eq!(mate_in_three(&opening)?, Verdict::NoWin);
//!
//! // Black's Rook can capture White's lone King immediately.
//! let mut builder = PositionBuilder::new(Color::Black);
//! builder.put(
//!     Square::new(11, 0).unwrap(),
//!     PieceCode::new(Color::Black, PieceKind::King).unwrap(),
//! )?;
//! builder.put(
//!     Square::new(0, 11).unwrap(),
//!     PieceCode::new(Color::White, PieceKind::King).unwrap(),
//! )?;
//! builder.put(
//!     Square::new(0, 5).unwrap(),
//!     PieceCode::new(Color::Black, PieceKind::Rook).unwrap(),
//! )?;
//! let game = Game::from_position(Rules::JCSA, builder.finish()?);
//! assert_eq!(mate_in_three(&game)?, Verdict::Win);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::fmt;

use minase_core::{Color, Game, GameError, GameResult, GameStatus, Move, Square};

/// Result of the check-only three-ply forced-win check for the side to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The side to move can force a win within three plies using only checks and royal captures.
    Win,
    /// No forced win exists within three plies under these attack restrictions.
    NoWin,
    /// The defender currently has two royal pieces, so the check was skipped.
    TwoRoyals,
}

/// Errors returned by [`mate_in_three`] when preconditions or game replay fail.
#[derive(Debug)]
pub enum Error {
    /// The input game has already ended, or [`Game::play`] rejected a generated move.
    Game(GameError),
    /// An ongoing game has a defender royal piece count other than `1` or `2`.
    RoyalCount {
        /// Defending player's color.
        color: Color,
        /// Observed number of defending royal pieces.
        count: u32,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Game(error) => write!(f, "mate-in-three: {error}"),
            Self::RoyalCount { color, count } => {
                write!(
                    f,
                    "mate-in-three: {color:?} has {count} royals in an ongoing game"
                )
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Game(error) => Some(error),
            Self::RoyalCount { .. } => None,
        }
    }
}

impl From<GameError> for Error {
    fn from(error: GameError) -> Self {
        Self::Game(error)
    }
}

/// Checks whether the side to move in an ongoing [`Game`] can force a check-only win within three
/// plies.
///
/// The input `game` is not modified; each branch clones [`Game`] to preserve full repetition and
/// adjudication history.
///
/// # Errors
///
/// Returns [`Error::Game`] if `game` has already finished (with [`GameError::GameAlreadyOver`])
/// or if [`Game::play`] rejects a generated legal move, and [`Error::RoyalCount`] if the defender
/// has zero or more than two royal pieces in an ongoing game.
pub fn mate_in_three(game: &Game) -> Result<Verdict, Error> {
    if game.result().is_some() {
        return Err(GameError::GameAlreadyOver.into());
    }
    let attacker = game.position().side_to_move();
    if sole_defender_royal(game, attacker)?.is_none() {
        return Ok(Verdict::TwoRoyals);
    }
    Ok(if winning_attack(game, attacker, true)? {
        Verdict::Win
    } else {
        Verdict::NoWin
    })
}

/// 受け方の唯一の王駒を返す。2枚なら`None`を返す。
fn sole_defender_royal(game: &Game, attacker: Color) -> Result<Option<Square>, Error> {
    let color = attacker.opposite();
    let royals = game.position().royal_pieces(color);
    match royals.popcount() {
        1 => Ok(royals.lsb()),
        2 => Ok(None),
        count => Err(Error::RoyalCount { color, count }),
    }
}

/// 合法手が最後の王駒の捕獲または王手であるかを調べる。
fn is_attack(game: &Game, mv: Move, attacker: Color, royal: Square) -> bool {
    let mut position = game.position().clone();
    position.make_move_unchecked(mv, game.rules().moves);
    position.royal_pieces(attacker.opposite()).is_empty()
        || !position
            .attackers_to_by(attacker, royal, position.occupied())
            .is_empty()
}

/// m1またはm3を調べる。`read_replies`が真ならm2とm3まで読む。
fn winning_attack(game: &Game, attacker: Color, read_replies: bool) -> Result<bool, Error> {
    let Some(royal) = sole_defender_royal(game, attacker)? else {
        return Ok(false);
    };
    for mv in game.legal_moves() {
        if !is_attack(game, mv, attacker, royal) {
            continue;
        }
        let mut next = game.clone();
        match next.play(mv)? {
            GameStatus::Finished(GameResult::Win { winner, .. }) if winner == attacker => {
                return Ok(true);
            }
            GameStatus::Finished(_) => {}
            GameStatus::Ongoing => {
                if read_replies && all_replies_lose(&next, attacker)? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// m2を全合法手から調べ、受けが1つでもあれば打ち切る。
fn all_replies_lose(game: &Game, attacker: Color) -> Result<bool, Error> {
    let mut replies = game.legal_moves();
    // 王駒の先取り、王駒への利きがない手、その他の順にし、同順位の順序は保つ。
    // 順位は探索順にだけ使い、勝敗は各枝のGame::playで裁定する。
    replies.sort_by_cached_key(|&mv| {
        let mut position = game.position().clone();
        position.make_move_unchecked(mv, game.rules().moves);
        if position.royal_pieces(attacker).is_empty() {
            0
        } else if position
            .royal_pieces(attacker.opposite())
            .iter()
            .all(|royal| {
                position
                    .attackers_to_by(attacker, royal, position.occupied())
                    .is_empty()
            })
        {
            1
        } else {
            2
        }
    });
    for mv in replies {
        let mut next = game.clone();
        match next.play(mv)? {
            GameStatus::Finished(GameResult::Win { winner, .. }) if winner == attacker => {}
            GameStatus::Finished(_) => return Ok(false),
            GameStatus::Ongoing => {
                if !winning_attack(&next, attacker, false)? {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
