use std::fmt;

use minase_core::{
    BOARD_FILES, BOARD_RANKS, Game, GameError, GameResult, GameStatus, PieceCode, PositionError,
    Rules, Square,
    notation::{
        sfen::{
            SetupPosition, SfenError, parse_extended_sfen, parse_sfen, square_to_text,
            to_extended_sfen, to_sfen,
        },
        usi::{self, UsiError},
    },
    rules::{RuleSetParseError, RulesError, parse_rule_set},
};

#[derive(Debug)]
pub(super) enum DestinationError {
    InvalidBoard(SfenError),
    InvalidSquare,
}

impl fmt::Display for DestinationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBoard(error) => write!(formatter, "invalid board field: {error}"),
            Self::InvalidSquare => {
                formatter.write_str("square does not name a square on the board")
            }
        }
    }
}

impl std::error::Error for DestinationError {}

fn parse_origin(square: &str) -> Option<Square> {
    let (file, rank) = match square.as_bytes() {
        [file @ b'1'..=b'9', rank] => (file - b'0', *rank),
        [b'1', units @ b'0'..=b'2', rank] => (10 + units - b'0', *rank),
        _ => return None,
    };
    let rank = rank.checked_sub(b'a').filter(|&rank| rank < BOARD_RANKS)?;
    Square::new(BOARD_FILES - file, BOARD_RANKS - 1 - rank)
}

pub(super) fn destination_squares(board: &str, square: &str) -> Result<Vec<String>, DestinationError> {
    // Destinations are independent of whose turn it is.
    let position = parse_sfen(&format!("{board} b")).map_err(DestinationError::InvalidBoard)?;
    let origin = parse_origin(square).ok_or(DestinationError::InvalidSquare)?;
    let Some(color) = position.piece_at(origin).and_then(PieceCode::color) else {
        return Ok(Vec::new());
    };
    let destinations = position.piece_control(origin) & !position.pieces_of(color);
    Ok(destinations.into_iter().map(square_to_text).collect())
}

#[derive(Debug)]
pub(super) struct PositionResponse {
    pub(super) sfen: String,
    pub(super) boards: Vec<String>,
    pub(super) canonical_moves: Vec<String>,
}

#[derive(Debug)]
pub(super) enum PositionPreviewError<'a> {
    InvalidRuleSet(RuleSetParseError),
    InvalidRules(RulesError),
    InvalidBase(SfenError),
    InvalidRestoredPosition(PositionError),
    MoveNumberOverflow,
    InvalidMove(&'a str, UsiError),
    IllegalMove(&'a str, GameError),
    GameEnded(&'a str, GameResult),
    InvalidResult(SfenError),
}

impl fmt::Display for PositionPreviewError<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRuleSet(error) => write!(formatter, "invalid rule set: {error}"),
            Self::InvalidRules(error) => write!(formatter, "invalid rule set: {error}"),
            Self::InvalidBase(error) => write!(formatter, "invalid base SFEN: {error}"),
            Self::InvalidRestoredPosition(error) => {
                write!(formatter, "cannot restore the base position: {error}")
            }
            Self::MoveNumberOverflow => formatter.write_str("next move number exceeds 9999"),
            Self::InvalidMove(token, error) => {
                write!(formatter, "invalid USI move '{token}': {error}")
            }
            Self::IllegalMove(token, error) => write!(formatter, "illegal move '{token}': {error}"),
            Self::GameEnded(token, result) => {
                write!(formatter, "game ended after move '{token}': {result:?}")
            }
            Self::InvalidResult(error) => {
                write!(formatter, "cannot write the result as SFEN: {error}")
            }
        }
    }
}

impl std::error::Error for PositionPreviewError<'_> {}

pub(super) fn position_preview<'a>(
    base: &str,
    moves: impl Iterator<Item = &'a str> + Clone,
    rules: &str,
) -> Result<PositionResponse, PositionPreviewError<'a>> {
    let codes = parse_rule_set(rules).map_err(PositionPreviewError::InvalidRuleSet)?;
    let rules = Rules::from_codes(&codes).map_err(PositionPreviewError::InvalidRules)?;
    let setup = parse_extended_sfen(base, rules.moves).map_err(PositionPreviewError::InvalidBase)?;
    let move_count = u32::try_from(moves.clone().count())
        .map_err(|_| PositionPreviewError::MoveNumberOverflow)?;
    let next_move_number = setup
        .next_move_number()
        .checked_add(move_count)
        .filter(|&number| number <= 9_999)
        .ok_or(PositionPreviewError::MoveNumberOverflow)?;
    let mut boards = Vec::with_capacity(move_count as usize);
    let mut canonical_moves = Vec::with_capacity(move_count as usize);
    if move_count == 0 {
        return Ok(PositionResponse {
            sfen: to_extended_sfen(&setup),
            boards,
            canonical_moves,
        });
    }

    let position = setup
        .restore_position()
        .map_err(PositionPreviewError::InvalidRestoredPosition)?;
    let mut game = Game::from_position(rules, position);
    for token in moves {
        let played = usi::parse(game.position(), token)
            .map_err(|error| PositionPreviewError::InvalidMove(token, error))?;
        let before = game.position().clone();
        if let GameStatus::Finished(result) = game
            .play(played)
            .map_err(|error| PositionPreviewError::IllegalMove(token, error))?
        {
            return Err(PositionPreviewError::GameEnded(token, result));
        }
        canonical_moves.push(usi::text_generated(&before, played));
        boards.push(to_sfen(game.position()));
    }

    let position = game.position();
    let setup = SetupPosition::new(
        position.clone(),
        position.lion_capture_square(),
        next_move_number,
    )
    .map_err(PositionPreviewError::InvalidResult)?;
    Ok(PositionResponse {
        sfen: to_extended_sfen(&setup),
        boards,
        canonical_moves,
    })
}

#[cfg(test)]
mod tests;
