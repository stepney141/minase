//! Shogiops-compatible SFEN and extended SFEN parsing and formatting.
//!
//! Two-field SFEN ([`parse_sfen`] and [`to_sfen`]) encodes the 12×12 board and side to move.
//! Extended SFEN ([`parse_extended_sfen`] and [`to_extended_sfen`]) adds the lion-capture
//! square for lion capture restrictions, the next move number, and optional deferred promotion
//! squares used by promotion rules `promotion:one-move-recovery`, `promotion:zone-with-entry-delay`, and `deferred-pawn-last-rank-only`.
//!
//! # Examples
//!
//! ```
//! use minase_core::{MoveRules, Position};
//! use minase_core::notation::sfen::{
//!     SetupPosition, parse_extended_sfen, parse_sfen, to_extended_sfen, to_sfen,
//! };
//!
//! let initial = Position::initial();
//! let sfen = to_sfen(&initial);
//! assert_eq!(parse_sfen(&sfen)?, initial);
//!
//! let setup = SetupPosition::new(initial, None, 1)?;
//! let extended = to_extended_sfen(&setup);
//! assert_eq!(parse_extended_sfen(&extended, MoveRules::standard())?, setup);
//! # Ok::<(), minase_core::SfenError>(())
//! ```

use core::fmt;

use crate::board::{BOARD_FILES, BOARD_RANKS, Square};
use crate::piece::{Color, PieceCode, PieceKind};
use crate::position::{Position, PositionBuildError, PositionBuilder};
use crate::rules::{MoveRules, PromotionRule};

/// Starting game position represented by an extended SFEN string.
///
/// Combines a validated [`Position`] with the optional lion-capture square from the preceding
/// move and the 1-based move number of the next ply.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SetupPosition {
    // 盤面、手番および成り権保留状態(promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only)。
    position: Position,
    // 直前の非獅子による獅子捕獲升。先獅子(第15条)の復元に使う。
    lion_capture: Option<Square>,
    // 次の着手の手数。表記だけに保持し、裁定には使わない。
    next_move_number: u32,
}

impl SetupPosition {
    /// Creates a validated starting position for extended SFEN.
    ///
    /// # Errors
    ///
    /// Returns [`SfenError::PositionBuild`] if `position` fails [`Position::validate`],
    /// [`SfenError::InvalidMoveNumber`] if `next_move_number` is outside `1..=9999`, or
    /// [`SfenError::LionCaptureOccupiedBySideToMove`] if `lion_capture` is occupied by a piece of
    /// the side to move.
    pub fn new(
        position: Position,
        lion_capture: Option<Square>,
        next_move_number: u32,
    ) -> Result<Self, SfenError> {
        position.validate().map_err(|error| {
            SfenError::PositionBuild(PositionBuildError::InvalidPosition(error))
        })?;
        if !(1..=9999).contains(&next_move_number) {
            return Err(SfenError::InvalidMoveNumber);
        }
        if let Some(square) = lion_capture
            && position
                .piece_at(square)
                .is_some_and(|piece| piece.color() == Some(position.side_to_move()))
        {
            return Err(SfenError::LionCaptureOccupiedBySideToMove { square });
        }
        Ok(Self {
            position,
            lion_capture,
            next_move_number,
        })
    }

    /// Returns the board position, side to move, and deferred promotion state.
    pub fn position(&self) -> &Position {
        &self.position
    }

    /// Returns the square where a non-lion piece captured a lion on the previous move, if any.
    pub fn lion_capture(&self) -> Option<Square> {
        self.lion_capture
    }

    /// Returns the 1-based move number of the next ply.
    pub fn next_move_number(&self) -> u32 {
        self.next_move_number
    }

    /// Restores a [`Position`] ready for move generation, applying both the lion-capture state
    /// and deferred promotion rights.
    ///
    /// # Errors
    ///
    /// Returns [`PositionError`](crate::position::PositionError) if restoring the lion-capture
    /// state violates position invariants.
    pub fn restore_position(&self) -> Result<Position, crate::position::PositionError> {
        let mut position = self.position.clone();
        position.set_lion_capture(self.lion_capture)?;
        Ok(position)
    }

    /// Decomposes this setup into its position, optional lion-capture square, and next move
    /// number.
    pub fn into_parts(self) -> (Position, Option<Square>, u32) {
        (self.position, self.lion_capture, self.next_move_number)
    }
}

/// Errors returned while parsing SFEN or constructing a [`SetupPosition`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SfenError {
    /// The board field is missing.
    MissingBoard,
    /// The side-to-move field is missing.
    MissingSideToMove,
    /// The side-to-move field is neither `"b"` nor `"w"`.
    InvalidSideToMove,
    /// Unexpected extra fields follow the side-to-move field in two-field SFEN.
    UnexpectedFields,
    /// Extended SFEN does not contain 4 or 5 whitespace-separated fields.
    InvalidExtendedFieldCount {
        /// Number of fields found in the input.
        found: usize,
    },
    /// The lion-capture field does not name a valid board square.
    InvalidLionCaptureSquare,
    /// The lion-capture square is occupied by a piece of the side to move, which cannot occur
    /// immediately after the opponent captured a lion there.
    LionCaptureOccupiedBySideToMove {
        /// Offending lion-capture square.
        square: Square,
    },
    /// The move number is not an unsigned decimal integer in `1..=9999`.
    InvalidMoveNumber,
    /// A deferred-promotion square (`promotion:one-move-recovery`, `promotion:zone-with-entry-delay`, or `deferred-pawn-last-rank-only`) does not name a valid board square.
    InvalidPromotionDeferredSquare,
    /// Deferred-promotion squares (`promotion:one-move-recovery`, `promotion:zone-with-entry-delay`, or `deferred-pawn-last-rank-only`) are not ordered by strictly ascending
    /// [`Square::dense_index`].
    PromotionDeferredNotStrictlyAscending {
        /// Previously parsed square.
        previous: Square,
        /// Square that violated strictly ascending order.
        current: Square,
    },
    /// A non-empty deferred-promotion field requires promotion rule `promotion:one-move-recovery`, `promotion:zone-with-entry-delay`, or `deferred-pawn-last-rank-only`.
    PromotionDeferredRequiresRule,
    /// The board field does not contain 12 ranks.
    WrongRowCount {
        /// Number of ranks found in the input.
        found: usize,
    },
    /// An empty-square run count is zero or overflows.
    InvalidEmptyCount {
        /// 1-based rank index in SFEN order (top to bottom).
        row: usize,
    },
    /// A rank does not span 12 squares.
    WrongRowWidth {
        /// 1-based rank index in SFEN order (top to bottom).
        row: usize,
        /// Number of squares counted in that rank.
        found: usize,
    },
    /// A promotion prefix (`+`) is not followed by a piece letter.
    MissingPromotedPiece {
        /// 1-based rank index in SFEN order (top to bottom).
        row: usize,
        /// 1-based file index in SFEN order (left to right).
        column: usize,
    },
    /// A piece letter is not recognized in chu shogi SFEN.
    UnsupportedPiece {
        /// 1-based rank index in SFEN order (top to bottom).
        row: usize,
        /// 1-based file index in SFEN order (left to right).
        column: usize,
        /// Unrecognized piece letter.
        letter: char,
    },
    /// A promotion prefix (`+`) was attached to a piece that has no promoted form.
    UnpromotablePiece {
        /// 1-based rank index in SFEN order (top to bottom).
        row: usize,
        /// 1-based file index in SFEN order (left to right).
        column: usize,
        /// Piece letter that cannot be promoted.
        letter: char,
    },
    /// Building the resulting [`Position`] violated a position invariant.
    PositionBuild(PositionBuildError),
}

impl fmt::Display for SfenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingBoard => formatter.write_str("SFEN is missing the board field"),
            Self::MissingSideToMove => {
                formatter.write_str("SFEN is missing the side-to-move field")
            }
            Self::InvalidSideToMove => {
                formatter.write_str("invalid SFEN side to move; expected \"b\" or \"w\"")
            }
            Self::UnexpectedFields => {
                formatter.write_str("unexpected SFEN field after the side to move")
            }
            Self::InvalidExtendedFieldCount { found } => write!(
                formatter,
                "extended SFEN has {found} fields; expected 4 or 5"
            ),
            Self::InvalidLionCaptureSquare => {
                formatter.write_str("invalid extended SFEN lion-capture square")
            }
            Self::LionCaptureOccupiedBySideToMove { square } => write!(
                formatter,
                "extended SFEN lion-capture square {square:?} is occupied by the side to move"
            ),
            Self::InvalidMoveNumber => formatter
                .write_str("invalid extended SFEN move number; expected an integer from 1 to 9999"),
            Self::InvalidPromotionDeferredSquare => {
                formatter.write_str("invalid extended SFEN promotion-deferred square")
            }
            Self::PromotionDeferredNotStrictlyAscending { previous, current } => write!(
                formatter,
                "extended SFEN promotion-deferred squares are not strictly ascending: {previous:?}, {current:?}"
            ),
            Self::PromotionDeferredRequiresRule => formatter
                .write_str("extended SFEN promotion-deferred squares require promotion:one-move-recovery, promotion:zone-with-entry-delay, or deferred-pawn-last-rank-only"),
            Self::WrongRowCount { found } => write!(
                formatter,
                "SFEN board has {found} rows; expected {BOARD_RANKS}"
            ),
            Self::InvalidEmptyCount { row } => {
                write!(
                    formatter,
                    "SFEN row {row} has an invalid empty-square count"
                )
            }
            Self::WrongRowWidth { row, found } => write!(
                formatter,
                "SFEN row {row} has width {found}; expected {BOARD_FILES}"
            ),
            Self::MissingPromotedPiece { row, column } => write!(
                formatter,
                "SFEN promotion marker at row {row}, column {column} has no piece"
            ),
            Self::UnsupportedPiece {
                row,
                column,
                letter,
            } => write!(
                formatter,
                "unsupported SFEN piece letter {letter:?} at row {row}, column {column}"
            ),
            Self::UnpromotablePiece {
                row,
                column,
                letter,
            } => write!(
                formatter,
                "SFEN piece {letter:?} at row {row}, column {column} has no promoted form"
            ),
            Self::PositionBuild(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SfenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::PositionBuild(error) => Some(error),
            Self::MissingBoard
            | Self::MissingSideToMove
            | Self::InvalidSideToMove
            | Self::UnexpectedFields
            | Self::InvalidExtendedFieldCount { .. }
            | Self::InvalidLionCaptureSquare
            | Self::LionCaptureOccupiedBySideToMove { .. }
            | Self::InvalidMoveNumber
            | Self::InvalidPromotionDeferredSquare
            | Self::PromotionDeferredNotStrictlyAscending { .. }
            | Self::PromotionDeferredRequiresRule
            | Self::WrongRowCount { .. }
            | Self::InvalidEmptyCount { .. }
            | Self::WrongRowWidth { .. }
            | Self::MissingPromotedPiece { .. }
            | Self::UnsupportedPiece { .. }
            | Self::UnpromotablePiece { .. } => None,
        }
    }
}

impl From<PositionBuildError> for SfenError {
    fn from(error: PositionBuildError) -> Self {
        Self::PositionBuild(error)
    }
}

/// Formats a position's board and side to move as a two-field SFEN string.
///
/// Use [`to_extended_sfen`] to include the lion-capture square, move number, and deferred
/// promotion squares.
pub fn to_sfen(position: &Position) -> String {
    let mut sfen = String::new();

    for rank in (0..BOARD_RANKS).rev() {
        if rank != BOARD_RANKS - 1 {
            sfen.push('/');
        }

        let mut empty_count = 0;
        for file in 0..BOARD_FILES {
            let square = Square::new(file, rank).expect("board coordinates must be valid");
            let Some(piece) = position.piece_at(square) else {
                empty_count += 1;
                continue;
            };

            if empty_count != 0 {
                sfen.push_str(&empty_count.to_string());
                empty_count = 0;
            }
            sfen.push_str(&piece_text(piece));
        }

        if empty_count != 0 {
            sfen.push_str(&empty_count.to_string());
        }
    }

    sfen.push(' ');
    sfen.push(match position.side_to_move() {
        Color::Black => 'b',
        Color::White => 'w',
    });
    sfen
}

/// 駒コードをSFENの駒記号へ変換する。検証済み局面の駒に使う。
pub(crate) fn piece_text(piece: PieceCode) -> String {
    let mut text = String::new();
    if piece.is_promoted() {
        text.push('+');
    }

    let kind = piece.kind().expect("a board piece must have a kind");
    let base_kind = if piece.is_promoted() {
        kind.unpromoted()
            .expect("a promoted piece must have an unpromoted kind")
    } else {
        kind
    };
    let mut letter = match base_kind {
        PieceKind::King => 'K',
        PieceKind::Pawn => 'P',
        PieceKind::Lance => 'L',
        PieceKind::SilverGeneral => 'S',
        PieceKind::GoldGeneral => 'G',
        PieceKind::Bishop => 'B',
        PieceKind::Rook => 'R',
        PieceKind::FerociousLeopard => 'F',
        PieceKind::CopperGeneral => 'C',
        PieceKind::DrunkElephant => 'E',
        PieceKind::ReverseChariot => 'A',
        PieceKind::BlindTiger => 'T',
        PieceKind::Kirin => 'O',
        PieceKind::Phoenix => 'X',
        PieceKind::SideMover => 'M',
        PieceKind::VerticalMover => 'V',
        PieceKind::DragonHorse => 'H',
        PieceKind::DragonKing => 'D',
        PieceKind::Lion => 'N',
        PieceKind::FreeKing => 'Q',
        PieceKind::GoBetween => 'I',
        PieceKind::CrownPrince
        | PieceKind::WhiteHorse
        | PieceKind::Whale
        | PieceKind::FlyingOx
        | PieceKind::FreeBoar
        | PieceKind::FlyingStag
        | PieceKind::HornedFalcon
        | PieceKind::SoaringEagle => {
            unreachable!("an unpromoted piece must have an SFEN letter")
        }
    };
    if piece.color() == Some(Color::White) {
        letter = letter.to_ascii_lowercase();
    }
    text.push(letter);
    text
}

/// Formats a [`SetupPosition`] as a five-field extended SFEN string carrying lion-capture state
/// and deferred promotion squares (`promotion:one-move-recovery`, `promotion:zone-with-entry-delay`, `deferred-pawn-last-rank-only`).
///
/// Always emits all five fields. See [`parse_extended_sfen`] for the field grammar.
pub fn to_extended_sfen(setup: &SetupPosition) -> String {
    let lion_capture = setup
        .lion_capture
        .map_or_else(|| "-".to_owned(), square_to_text);
    let promotion_deferred = Square::all()
        .filter(|&square| setup.position().promotion_deferred().contains(square))
        .map(square_to_text)
        .collect::<Vec<_>>();
    let promotion_deferred = if promotion_deferred.is_empty() {
        "-".to_owned()
    } else {
        promotion_deferred.join(",")
    };

    format!(
        "{} {lion_capture} {} {promotion_deferred}",
        to_sfen(setup.position()),
        setup.next_move_number()
    )
}

// 先獅子状態の復元は chu-shogi.md 第15条に基づく。

/// Parses a four- or five-field extended SFEN string into a [`SetupPosition`].
///
/// Fields are separated by whitespace in the order `<board> <side_to_move> <lion_capture>
/// <next_move_number> [<promotion_deferred>]`:
///
/// - `<board>` and `<side_to_move>` follow the two-field syntax of [`parse_sfen`].
/// - `<lion_capture>` is `"-"` or a single square formatted as in [`square_to_text`]; an empty
///   square is accepted, whereas a square occupied by a piece of the side to move is rejected.
/// - `<next_move_number>` is an unsigned ASCII decimal integer in `1..=9999` with no sign or
///   decimal point.
/// - `<promotion_deferred>` is `"-"` or a comma-separated list of square names in strictly
///   ascending [`Square::dense_index`] order. A four-field input treats this field as `"-"`. A
///   non-empty list requires promotion rule `promotion:one-move-recovery`, `promotion:zone-with-entry-delay`, or `deferred-pawn-last-rank-only`, and each listed square must hold
///   an unpromoted promotable piece inside its owner's promotion zone. Per-rule limits on count
///   or piece kind are not checked here.
///
/// The validated lion-capture square is stored in [`SetupPosition::lion_capture`]. Call
/// [`SetupPosition::restore_position`] to build a [`Position`] with lion-capture state applied.
///
/// # Errors
///
/// Returns [`SfenError`] if the field count, syntax, square names, rule requirements, or
/// [`PositionBuilder`] invariants are violated.
pub fn parse_extended_sfen(sfen: &str, rules: MoveRules) -> Result<SetupPosition, SfenError> {
    let fields: Vec<_> = sfen.split_whitespace().collect();
    if !matches!(fields.len(), 4 | 5) {
        return Err(SfenError::InvalidExtendedFieldCount {
            found: fields.len(),
        });
    }

    let side_to_move = parse_side_to_move(fields[1])?;
    let lion_capture = if fields[2] == "-" {
        None
    } else {
        Some(parse_square(fields[2]).ok_or(SfenError::InvalidLionCaptureSquare)?)
    };
    // 手数欄は数字列だけを受理する。u32のFromStrは先頭の`+`を受理するため、
    // この関数の文法が要求する符号なしの数字列かを事前に検査する。
    let next_move_number = Some(fields[3])
        .filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse::<u32>().ok())
        .filter(|number| (1..=9999).contains(number))
        .ok_or(SfenError::InvalidMoveNumber)?;
    let promotion_deferred =
        parse_promotion_deferred(fields.get(4).copied().unwrap_or("-"), rules)?;
    let position = parse_position(fields[0], side_to_move, &promotion_deferred)?;

    SetupPosition::new(position, lion_capture, next_move_number)
}

/// Formats a [`Square`] as a file number (`1..=12`) followed by a rank letter (`a..=l`), such as
/// `"6f"`.
///
/// No leading zero is emitted for single-digit files. Internal file `0` corresponds to file `12`,
/// and internal rank `11` corresponds to rank `a`.
pub fn square_to_text(square: Square) -> String {
    let file = BOARD_FILES - square.file();
    let rank = char::from(b'a' + (BOARD_RANKS - 1 - square.rank()));
    format!("{file}{rank}")
}

/// 筋数字と段英字の表記を升へ変換する。盤外や先行ゼロは`None`を返す。
pub(super) fn parse_square(text: &str) -> Option<Square> {
    if !text.is_ascii() || !(2..=3).contains(&text.len()) {
        return None;
    }
    let (file_text, rank_text) = text.split_at(text.len() - 1);
    if file_text.starts_with('0') || !file_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let file_name = file_text.parse::<u8>().ok()?;
    if !(1..=BOARD_FILES).contains(&file_name) {
        return None;
    }
    let rank_name = rank_text.as_bytes()[0];
    if !(b'a'..b'a' + BOARD_RANKS).contains(&rank_name) {
        return None;
    }

    Square::new(
        BOARD_FILES - file_name,
        BOARD_RANKS - 1 - (rank_name - b'a'),
    )
}

/// 手番欄(`b`または`w`)を解析する。
fn parse_side_to_move(field: &str) -> Result<Color, SfenError> {
    match field {
        "b" => Ok(Color::Black),
        "w" => Ok(Color::White),
        _ => Err(SfenError::InvalidSideToMove),
    }
}

/// [`parse_extended_sfen`]の成り権保留欄を解析する。
fn parse_promotion_deferred(field: &str, rules: MoveRules) -> Result<Vec<Square>, SfenError> {
    if field == "-" {
        return Ok(Vec::new());
    }
    if rules.promotion == PromotionRule::Standard && !rules.deferred_pawn_last_rank_only {
        return Err(SfenError::PromotionDeferredRequiresRule);
    }

    let mut squares: Vec<Square> = Vec::new();
    for text in field.split(',') {
        let square = parse_square(text).ok_or(SfenError::InvalidPromotionDeferredSquare)?;
        if let Some(&previous) = squares.last()
            && previous.dense_index() >= square.dense_index()
        {
            return Err(SfenError::PromotionDeferredNotStrictlyAscending {
                previous,
                current: square,
            });
        }
        squares.push(square);
    }
    Ok(squares)
}

/// Parses a two-field shogiops-compatible SFEN string into a [`Position`].
///
/// Ranks proceed from internal rank `11` down to `0`, and files from internal file `0` to `11`.
/// All 21 base piece letters are accepted (uppercase for Black, lowercase for White), with a
/// leading `+` denoting promoted pieces. Use [`parse_extended_sfen`] to parse lion-capture state,
/// move numbers, and deferred promotion squares (`promotion:one-move-recovery`, `promotion:zone-with-entry-delay`, `deferred-pawn-last-rank-only`).
///
/// Only syntax and [`PositionBuilder`] invariants are validated; game-level legality checks such
/// as royal presence or per-kind piece count limits are left to the caller.
///
/// # Errors
///
/// Returns [`SfenError`] if the input has missing or extra fields, malformed rows, unrecognized
/// or unpromotable piece letters, or violates [`PositionBuilder`] invariants. Never panics on
/// malformed input.
pub fn parse_sfen(sfen: &str) -> Result<Position, SfenError> {
    let mut fields = sfen.split_whitespace();
    let board = fields.next().ok_or(SfenError::MissingBoard)?;
    let side_to_move = parse_side_to_move(fields.next().ok_or(SfenError::MissingSideToMove)?)?;
    if fields.next().is_some() {
        return Err(SfenError::UnexpectedFields);
    }

    parse_position(board, side_to_move, &[])
}

/// 盤面欄を解析し、手番と成り権保留升とあわせて局面を構築する。
fn parse_position(
    board: &str,
    side_to_move: Color,
    promotion_deferred: &[Square],
) -> Result<Position, SfenError> {
    let rows: Vec<_> = board.split('/').collect();
    if rows.len() != BOARD_RANKS as usize {
        return Err(SfenError::WrongRowCount { found: rows.len() });
    }

    let mut builder = PositionBuilder::new(side_to_move);
    for (row_index, row) in rows.into_iter().enumerate() {
        let display_row = row_index + 1;
        let rank = BOARD_RANKS as usize - 1 - row_index;
        let mut file = 0_usize;
        let mut characters = row.chars().peekable();

        while let Some(character) = characters.next() {
            if character.is_ascii_digit() {
                let mut empty = (character as u8 - b'0') as usize;
                while let Some(next) = characters.peek().copied() {
                    if !next.is_ascii_digit() {
                        break;
                    }
                    characters.next();
                    let digit = (next as u8 - b'0') as usize;
                    empty = empty
                        .checked_mul(10)
                        .and_then(|count| count.checked_add(digit))
                        .ok_or(SfenError::InvalidEmptyCount { row: display_row })?;
                }
                if empty == 0 {
                    return Err(SfenError::InvalidEmptyCount { row: display_row });
                }
                file = file
                    .checked_add(empty)
                    .ok_or(SfenError::InvalidEmptyCount { row: display_row })?;
                if file > BOARD_FILES as usize {
                    return Err(SfenError::WrongRowWidth {
                        row: display_row,
                        found: file,
                    });
                }
                continue;
            }

            let column = file + 1;
            let (promote, letter) = if character == '+' {
                (
                    true,
                    characters.next().filter(char::is_ascii_alphabetic).ok_or(
                        SfenError::MissingPromotedPiece {
                            row: display_row,
                            column,
                        },
                    )?,
                )
            } else {
                (false, character)
            };
            let color = if letter.is_ascii_uppercase() {
                Color::Black
            } else {
                Color::White
            };
            let kind = match letter.to_ascii_uppercase() {
                'K' => PieceKind::King,
                'P' => PieceKind::Pawn,
                'L' => PieceKind::Lance,
                'S' => PieceKind::SilverGeneral,
                'G' => PieceKind::GoldGeneral,
                'B' => PieceKind::Bishop,
                'R' => PieceKind::Rook,
                'F' => PieceKind::FerociousLeopard,
                'C' => PieceKind::CopperGeneral,
                'E' => PieceKind::DrunkElephant,
                'A' => PieceKind::ReverseChariot,
                'T' => PieceKind::BlindTiger,
                'O' => PieceKind::Kirin,
                'X' => PieceKind::Phoenix,
                'M' => PieceKind::SideMover,
                'V' => PieceKind::VerticalMover,
                'H' => PieceKind::DragonHorse,
                'D' => PieceKind::DragonKing,
                'N' => PieceKind::Lion,
                'Q' => PieceKind::FreeKing,
                'I' => PieceKind::GoBetween,
                _ => {
                    return Err(SfenError::UnsupportedPiece {
                        row: display_row,
                        column,
                        letter,
                    });
                }
            };
            let unpromoted = PieceCode::new(color, kind)
                .expect("SFEN letters denote unpromoted-capable piece kinds");
            let piece = if promote {
                unpromoted.promote().ok_or(SfenError::UnpromotablePiece {
                    row: display_row,
                    column,
                    letter,
                })?
            } else {
                unpromoted
            };
            let square = Square::new(file as u8, rank as u8).ok_or(SfenError::WrongRowWidth {
                row: display_row,
                found: file + 1,
            })?;
            builder.put(square, piece)?;
            file += 1;
        }

        if file != BOARD_FILES as usize {
            return Err(SfenError::WrongRowWidth {
                row: display_row,
                found: file,
            });
        }
    }

    for &square in promotion_deferred {
        builder.mark_promotion_deferred(square)?;
    }
    builder.finish().map_err(SfenError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Bitboard;
    use crate::position::PositionError;
    use crate::test_util::sq;

    const EMPTY_BOARD: &str = "12/12/12/12/12/12/12/12/12/12/12/12";

    // lishogi正準4欄の初期局面SFENはdocs/research/usi-lishogi.md「SFENの全体構文」に従う。
    // 盤面部はdocs/research/cecp.md第7章のHaChu内蔵FENと文字列が一致する。
    const LISHOGI_INITIAL_SFEN: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1";

    fn board(rows: [&str; 12]) -> String {
        rows.join("/")
    }

    #[test]
    fn promotion_marker_requires_a_piece_letter() {
        for (row, expected) in [
            (
                "+111",
                SfenError::MissingPromotedPiece { row: 1, column: 1 },
            ),
            ("+", SfenError::MissingPromotedPiece { row: 1, column: 1 }),
            (
                "+Z11",
                SfenError::UnsupportedPiece {
                    row: 1,
                    column: 1,
                    letter: 'Z',
                },
            ),
        ] {
            let sfen = format!("{} b", board_with_row(0, row));
            assert_eq!(parse_sfen(&sfen), Err(expected), "{row}");
        }
    }

    fn board_with_row(row_index: usize, row: &str) -> String {
        let mut rows = ["12"; 12];
        rows[row_index] = row;
        rows.join("/")
    }

    // 升名は筋数字1〜12と段英字a〜lを連結し、
    // docs/research/usi-lishogi.md「座標系」の変換式に従う。
    #[test]
    fn square_names_follow_lishogi_coordinates_and_round_trip_all_144_squares() {
        let empty = Position::empty(Color::Black);
        for (square, name) in [
            (sq(0, 0), "12l"),
            (sq(11, 0), "1l"),
            (sq(0, 11), "12a"),
            (sq(11, 11), "1a"),
            (sq(5, 5), "7g"),
            (sq(8, 8), "4d"),
            (sq(2, 0), "10l"),
        ] {
            let setup = SetupPosition::new(empty.clone(), Some(square), 1).unwrap();
            let expected = format!("{EMPTY_BOARD} b {name} 1 -");
            assert_eq!(to_extended_sfen(&setup), expected);
            assert_eq!(
                parse_extended_sfen(&expected, MoveRules::standard()),
                Ok(setup)
            );
        }

        // 先手の左下から右、上へ進む順にlishogiの筋名と段名を照合する。
        let files = [
            "12", "11", "10", "9", "8", "7", "6", "5", "4", "3", "2", "1",
        ];
        let ranks = ['l', 'k', 'j', 'i', 'h', 'g', 'f', 'e', 'd', 'c', 'b', 'a'];
        for rank in 0..12 {
            for file in 0..12 {
                let square = sq(file, rank);
                let setup = SetupPosition::new(empty.clone(), Some(square), 1).unwrap();
                let file_name = files[usize::from(file)];
                let rank_name = ranks[usize::from(rank)];
                let expected = format!("{EMPTY_BOARD} b {file_name}{rank_name} 1 -");
                assert_eq!(to_extended_sfen(&setup), expected, "{square:?}");
                assert_eq!(
                    parse_extended_sfen(&expected, MoveRules::standard()),
                    Ok(setup),
                    "{expected}"
                );
            }
        }

        // 筋0・筋13以上・段m以降などは升名として不正。
        for invalid in ["0a", "13a", "7m", "a1", "7", "01a", "--"] {
            assert_eq!(
                parse_extended_sfen(
                    &format!("{EMPTY_BOARD} b {invalid} 1 -"),
                    MoveRules::standard()
                ),
                Err(SfenError::InvalidLionCaptureSquare),
                "{invalid}"
            );
        }
        // 空の欄は空白で分割されて消えるため、公開構文では欄数不足となる。
        assert_eq!(
            parse_extended_sfen(&format!("{EMPTY_BOARD} b  1"), MoveRules::standard()),
            Err(SfenError::InvalidExtendedFieldCount { found: 3 })
        );
    }

    // 基底駒21文字と先後の大小文字を検査する
    // （docs/research/usi-lishogi.md「駒種の文字表記」、docs/research/hachu.md第11節）。
    #[test]
    fn all_21_base_piece_letters_parse_and_round_trip_in_both_cases() {
        let letters = [
            ('p', PieceKind::Pawn),
            ('i', PieceKind::GoBetween),
            ('l', PieceKind::Lance),
            ('a', PieceKind::ReverseChariot),
            ('f', PieceKind::FerociousLeopard),
            ('c', PieceKind::CopperGeneral),
            ('s', PieceKind::SilverGeneral),
            ('g', PieceKind::GoldGeneral),
            ('t', PieceKind::BlindTiger),
            ('e', PieceKind::DrunkElephant),
            ('x', PieceKind::Phoenix),
            ('o', PieceKind::Kirin),
            ('m', PieceKind::SideMover),
            ('v', PieceKind::VerticalMover),
            ('b', PieceKind::Bishop),
            ('r', PieceKind::Rook),
            ('h', PieceKind::DragonHorse),
            ('d', PieceKind::DragonKing),
            ('k', PieceKind::King),
            ('n', PieceKind::Lion),
            ('q', PieceKind::FreeKing),
        ];

        for (letter, kind) in letters {
            // 大文字が先手、小文字が後手（docs/research/usi-lishogi.md「駒種の文字表記」）。
            for (text, color) in [
                (letter.to_ascii_uppercase(), Color::Black),
                (letter, Color::White),
            ] {
                let sfen = format!("{} b", board_with_row(0, &format!("{text}11")));
                let position = parse_sfen(&sfen).unwrap();
                assert_eq!(
                    position.piece_at(sq(0, 11)),
                    PieceCode::new(color, kind),
                    "{text}"
                );
                assert_eq!(to_sfen(&position), sfen, "{text}");
            }
        }

        // J・U・W・Y・Zは未割当であり拒否する（docs/research/hachu.md第11節）。
        for letter in ['j', 'u', 'w', 'y', 'z', 'J', 'U', 'W', 'Y', 'Z'] {
            let sfen = format!("{} b", board_with_row(0, &format!("{letter}11")));
            assert!(
                matches!(parse_sfen(&sfen), Err(SfenError::UnsupportedPiece { .. })),
                "{letter}"
            );
        }
    }

    // 成駒18種の`+`前置と出自保存、成れない3種k・n・qへの`+`の拒否
    // （docs/research/usi-lishogi.md「駒種の文字表記」、chu-shogi.md第17条）。引き継ぎ資産の駒文字表。
    #[test]
    fn promoted_prefix_covers_18_kinds_and_unpromotable_pieces_reject_it() {
        let promoted = [
            ('p', PieceKind::GoldGeneral),
            ('i', PieceKind::DrunkElephant),
            ('l', PieceKind::WhiteHorse),
            ('a', PieceKind::Whale),
            ('f', PieceKind::Bishop),
            ('c', PieceKind::SideMover),
            ('s', PieceKind::VerticalMover),
            ('g', PieceKind::Rook),
            ('t', PieceKind::FlyingStag),
            ('e', PieceKind::CrownPrince),
            ('x', PieceKind::FreeKing),
            ('o', PieceKind::Lion),
            ('m', PieceKind::FreeBoar),
            ('v', PieceKind::FlyingOx),
            ('b', PieceKind::DragonHorse),
            ('r', PieceKind::DragonKing),
            ('h', PieceKind::HornedFalcon),
            ('d', PieceKind::SoaringEagle),
        ];

        for (letter, kind) in promoted {
            for (text, color) in [
                (letter.to_ascii_uppercase(), Color::Black),
                (letter, Color::White),
            ] {
                let sfen = format!("{} b", board_with_row(0, &format!("+{text}11")));
                let position = parse_sfen(&sfen).unwrap();
                assert_eq!(
                    position.piece_at(sq(0, 11)),
                    PieceCode::new_promoted(color, kind),
                    "+{text}"
                );
                assert_eq!(to_sfen(&position), sfen, "+{text}");
            }
        }

        // 成らない駒への`+`の拒否（chu-shogi.md第17条第1項）。
        for letter in ['k', 'n', 'q', 'K', 'N', 'Q'] {
            let sfen = format!("{} b", board_with_row(0, &format!("+{letter}11")));
            assert!(
                matches!(parse_sfen(&sfen), Err(SfenError::UnpromotablePiece { .. })),
                "+{letter}"
            );
        }

        // `+`の直後に駒文字が続かない入力の拒否。
        for row in ["11+", "+111", "++p10", "+"] {
            assert!(
                parse_sfen(&format!("{} b", board_with_row(0, row))).is_err(),
                "{row}"
            );
        }
    }

    // 盤面欄の走査順（段a→段l、12筋→1筋）と空升の10進圧縮
    // （docs/research/usi-lishogi.md「SFENの全体構文」第1項）。
    #[test]
    fn board_scan_order_and_empty_run_compression_follow_shogiops() {
        // 先頭行の左端は12a（内部file 0・rank 11）、最終行の右端は1l（内部file 11・rank 0）。
        let corners = parse_sfen(&format!(
            "{} b",
            board([
                "P11", "12", "12", "12", "12", "12", "12", "12", "12", "12", "12", "11p"
            ])
        ))
        .unwrap();
        assert_eq!(
            corners.piece_at(sq(0, 11)),
            PieceCode::new(Color::Black, PieceKind::Pawn)
        );
        assert_eq!(
            corners.piece_at(sq(11, 0)),
            PieceCode::new(Color::White, PieceKind::Pawn)
        );

        // 連続する数字トークンの累積解釈: 3i4i3は3空＋仲人＋4空＋仲人＋3空。
        let go_betweens = parse_sfen(&format!("{} b", board_with_row(0, "3i4i3"))).unwrap();
        assert_eq!(
            go_betweens.piece_at(sq(3, 11)),
            PieceCode::new(Color::White, PieceKind::GoBetween)
        );
        assert_eq!(
            go_betweens.piece_at(sq(8, 11)),
            PieceCode::new(Color::White, PieceKind::GoBetween)
        );

        // `1`の直後の`2`は12と解釈される（`12`のみ＝全空の段の受理）。
        let empty = parse_sfen(&format!("{EMPTY_BOARD} b")).unwrap();
        assert!(Square::all().all(|square| empty.piece_at(square).is_none()));

        // 書き出しは最長連続をひとつの数字で圧縮する（非圧縮の`111`等を生成しない）。
        assert_eq!(
            to_sfen(&go_betweens),
            format!("{} b", board_with_row(0, "3i4i3"))
        );
        assert_eq!(to_sfen(&empty), format!("{EMPTY_BOARD} b"));

        // 段数・升数の不一致、空升数0の拒否。
        assert!(matches!(
            parse_sfen("12/12/12/12/12/12/12/12/12/12/12 b"),
            Err(SfenError::WrongRowCount { .. })
        ));
        assert!(matches!(
            parse_sfen(&format!("{} b", board_with_row(0, "11"))),
            Err(SfenError::WrongRowWidth { .. })
        ));
        assert!(matches!(
            parse_sfen(&format!("{} b", board_with_row(0, "13"))),
            Err(SfenError::WrongRowWidth { .. })
        ));
        assert!(matches!(
            parse_sfen(&format!("{} b", board_with_row(0, "0P11"))),
            Err(SfenError::InvalidEmptyCount { .. })
        ));
    }

    // 手番欄はbが先手、wが後手（docs/research/usi-lishogi.md「SFENの全体構文」第2項）。
    #[test]
    fn side_to_move_letter_maps_b_to_black_and_w_to_white() {
        assert_eq!(
            parse_sfen(&format!("{EMPTY_BOARD} b"))
                .unwrap()
                .side_to_move(),
            Color::Black
        );
        assert_eq!(
            parse_sfen(&format!("{EMPTY_BOARD} w"))
                .unwrap()
                .side_to_move(),
            Color::White
        );
        assert!(to_sfen(&Position::empty(Color::Black)).ends_with(" b"));
        assert!(to_sfen(&Position::empty(Color::White)).ends_with(" w"));

        for invalid in ["B", "W", "x"] {
            assert_eq!(
                parse_sfen(&format!("{EMPTY_BOARD} {invalid}")),
                Err(SfenError::InvalidSideToMove),
                "{invalid}"
            );
        }
    }

    // lishogi正準4欄構文と初期局面SFENの厳密一致を検査する
    // （docs/research/usi-lishogi.md「SFENの全体構文」、chu-shogi.md第5条、
    // docs/research/cecp.md第7章）。
    #[test]
    fn lishogi_initial_four_field_sfen_matches_the_initial_position() {
        let setup = parse_extended_sfen(LISHOGI_INITIAL_SFEN, MoveRules::standard()).unwrap();
        assert_eq!(setup.position(), &Position::initial());
        assert_eq!(setup.lion_capture(), None);
        assert_eq!(setup.next_move_number(), 1);

        // 書き出しの4欄導出形（5欄から第5欄を落とす）が初期SFEN文字列と一致する。
        assert_eq!(
            to_extended_sfen(&setup),
            format!("{LISHOGI_INITIAL_SFEN} -")
        );
    }

    /// [`to_sfen`]と[`parse_sfen`]の2欄基本形の契約を検査する。
    #[test]
    fn basic_form_reads_and_writes_exactly_two_fields() {
        let position = Position::initial();
        let sfen = to_sfen(&position);
        assert_eq!(sfen.split_whitespace().count(), 2);
        assert_eq!(parse_sfen(&sfen).unwrap(), position);

        // 獅子捕獲升欄への部分対応（`-`だけの受理）は行わない。3欄以上と1欄は拒否する。
        for extra in [format!("{sfen} -"), format!("{sfen} - 1")] {
            assert_eq!(parse_sfen(&extra), Err(SfenError::UnexpectedFields));
        }
        assert_eq!(parse_sfen(EMPTY_BOARD), Err(SfenError::MissingSideToMove));

        // 2欄形式は成り権保留を運ばない（仕様上の制限）。盤面と手番は往復で保存される。
        let deferred_square = sq(7, 9);
        let mut builder = PositionBuilder::new(Color::White);
        builder
            .put(
                deferred_square,
                PieceCode::new(Color::Black, PieceKind::SilverGeneral).unwrap(),
            )
            .unwrap();
        builder.mark_promotion_deferred(deferred_square).unwrap();
        let with_deferred = builder.finish().unwrap();
        let restored = parse_sfen(&to_sfen(&with_deferred)).unwrap();
        assert!(restored.promotion_deferred().is_empty());
        assert_eq!(restored.side_to_move(), with_deferred.side_to_move());
        assert!(
            Square::all().all(|square| restored.piece_at(square) == with_deferred.piece_at(square))
        );
    }

    /// [`parse_sfen`]の契約に従い、不正入力をパニックせずに拒否する。
    /// エラーの細分類は固定せず、拒否だけを検査する。
    #[test]
    fn malformed_inputs_are_rejected_without_panicking() {
        let inputs = [
            String::new(),
            "   ".to_owned(),
            "b".to_owned(),
            // 2桁数字の途中で行が終わる。
            "12/12/12/12/12/12/12/12/12/12/12/1 b".to_owned(),
            // 段区切りの連続と末尾の段区切り。
            "12/12//12/12/12/12/12/12/12/12/12 b".to_owned(),
            format!("{EMPTY_BOARD}/ b"),
            // 非ASCII文字。
            "１2/12/12/12/12/12/12/12/12/12/12/12 b".to_owned(),
            format!("{} b", board_with_row(0, "11＋p")),
            // 空升数の桁あふれ。
            format!("{} b", board_with_row(0, &"9".repeat(30))),
        ];
        for input in inputs {
            assert!(parse_sfen(&input).is_err(), "{input:.40}");
        }
        // 拡張形式も共通盤面パーサの拒否を伝える。
        assert!(
            parse_extended_sfen(
                "１2/12/12/12/12/12/12/12/12/12/12/12 b - 1",
                MoveRules::standard(),
            )
            .is_err()
        );
    }

    /// [`parse_extended_sfen`]の獅子捕獲升の受理条件を検査する。
    #[test]
    fn lion_capture_field_accepts_dash_empty_and_non_mover_squares_only() {
        let rules = MoveRules::standard();
        // 7f = 内部(5, 6)。
        let capture_square = sq(5, 6);
        let occupied_board = board_with_row(5, "5p6");

        // `-`は獅子捕獲なし。
        assert_eq!(
            parse_extended_sfen(&format!("{occupied_board} b - 1"), rules)
                .unwrap()
                .lion_capture(),
            None
        );
        // 非手番側の駒がいる升（通常の到達升捕獲）。
        let occupied = parse_extended_sfen(&format!("{occupied_board} b 7f 1"), rules).unwrap();
        assert_eq!(occupied.lion_capture(), Some(capture_square));
        for (row, expected) in [
            (
                "5+o6",
                PieceCode::new_promoted(Color::White, PieceKind::Lion),
            ),
            ("5n6", PieceCode::new(Color::White, PieceKind::Lion)),
        ] {
            let setup =
                parse_extended_sfen(&format!("{} b 7f 1", board_with_row(5, row)), rules).unwrap();
            assert_eq!(setup.lion_capture(), Some(capture_square));
            assert_eq!(setup.position().piece_at(capture_square), expected);
        }
        // 飛鷲・角鷹の経由升で獅子を取るとその升が空になるため、空升も受理する。
        let empty = parse_extended_sfen(&format!("{EMPTY_BOARD} b 7f 1"), rules).unwrap();
        assert_eq!(empty.lion_capture(), Some(capture_square));

        // 書き出し⇒解析の往復で捕獲升が保存される。
        assert_eq!(
            parse_extended_sfen(&to_extended_sfen(&occupied), rules).unwrap(),
            occupied
        );

        // 手番側の駒がある升は、直前の着手の結果として成立しないため拒否する。
        let own_board = board_with_row(5, "5P6");
        assert_eq!(
            parse_extended_sfen(&format!("{own_board} b 7f 1"), rules),
            Err(SfenError::LionCaptureOccupiedBySideToMove {
                square: capture_square,
            })
        );
    }

    /// [`parse_extended_sfen`]の手数欄の範囲と数字列の契約を検査する。
    #[test]
    fn move_number_field_accepts_one_through_9999_and_round_trips() {
        let rules = MoveRules::standard();
        for valid in [1_u32, 9999] {
            let setup = parse_extended_sfen(&format!("{EMPTY_BOARD} b - {valid}"), rules).unwrap();
            assert_eq!(setup.next_move_number(), valid);
            // 受理した手数は書き出しで保存される（往復一致）。
            assert_eq!(
                to_extended_sfen(&setup),
                format!("{EMPTY_BOARD} b - {valid} -")
            );
        }
        // `+1`はu32のFromStrが受理するが、この文法では符号を認めないため拒否する。
        for invalid in ["0", "10000", "4294967296", "-1", "+1", "1.5", "x"] {
            assert_eq!(
                parse_extended_sfen(&format!("{EMPTY_BOARD} b - {invalid}"), rules),
                Err(SfenError::InvalidMoveNumber),
                "{invalid}"
            );
        }
    }

    // 公開コンストラクタは解析器と同じ手数・先獅子条件を課す。
    #[test]
    fn setup_position_constructor_rejects_values_the_parser_cannot_produce() {
        for invalid in [0, 10_000] {
            assert_eq!(
                SetupPosition::new(Position::initial(), None, invalid),
                Err(SfenError::InvalidMoveNumber)
            );
        }

        let occupied_by_side_to_move = sq(5, 0);
        assert_eq!(
            SetupPosition::new(Position::initial(), Some(occupied_by_side_to_move), 1),
            Err(SfenError::LionCaptureOccupiedBySideToMove {
                square: occupied_by_side_to_move
            })
        );
    }

    /// [`parse_extended_sfen`]の保留升の順序と往復保存を検査する。
    /// 升は[`Square::dense_index`]の昇順で記す。
    #[test]
    fn deferred_field_is_a_strictly_ordered_comma_list_that_round_trips() {
        let recovery = MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            ..MoveRules::standard()
        };
        // 黒銀8c＝内部(4, 9)、白銀7j＝内部(5, 2)。どちらも自軍から見た敵陣内の未成駒。
        let mut rows = ["12"; 12];
        rows[2] = "4S7";
        rows[9] = "5s6";
        let board = rows.join("/");

        // 7j (29) が 8c (112) より先に来る。
        let text = format!("{board} b - 1 7j,8c");
        let accepted = parse_extended_sfen(&text, recovery).unwrap();
        assert_eq!(
            accepted.position().promotion_deferred(),
            Bitboard::from_squares([sq(5, 2), sq(4, 9)])
        );
        assert_eq!(to_extended_sfen(&accepted), text);
        assert_eq!(
            parse_extended_sfen(&format!("{board} b - 1 8c,7j"), recovery),
            Err(SfenError::PromotionDeferredNotStrictlyAscending {
                previous: sq(4, 9),
                current: sq(5, 2),
            })
        );

        // 重複・空要素・不正升名の拒否。
        assert_eq!(
            parse_extended_sfen(&format!("{board} b - 1 8c,8c"), recovery),
            Err(SfenError::PromotionDeferredNotStrictlyAscending {
                previous: sq(4, 9),
                current: sq(4, 9),
            })
        );
        for invalid in ["7j,,8c", ",8c", "8c,", "13a"] {
            assert_eq!(
                parse_extended_sfen(&format!("{board} b - 1 {invalid}"), recovery),
                Err(SfenError::InvalidPromotionDeferredSquare),
                "{invalid}"
            );
        }

        // 同じ段でも 8c (112) が 7c (113) より先に来る。
        let board = board_with_row(2, "4SS6");
        let text = format!("{board} b - 1 8c,7c");
        let accepted = parse_extended_sfen(&text, recovery).unwrap();
        assert_eq!(
            accepted.position().promotion_deferred(),
            Bitboard::from_squares([sq(4, 9), sq(5, 9)])
        );
        assert_eq!(to_extended_sfen(&accepted), text);
        assert_eq!(
            parse_extended_sfen(&format!("{board} b - 1 7c,8c"), recovery),
            Err(SfenError::PromotionDeferredNotStrictlyAscending {
                previous: sq(5, 9),
                current: sq(4, 9),
            })
        );
    }

    // 第30条promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only: 第5欄は3規則のいずれかを採用するときだけ受理する。
    #[test]
    fn article_30_deferred_field_requires_one_move_recovery_zone_with_entry_delay_or_deferred_pawn_last_rank_only_and_round_trips_for_each()
     {
        let mut rows = ["12"; 12];
        rows[2] = "4S7";
        let board = rows.join("/");

        // 第30条promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only: いずれもなければ、構文が正しい升名列も拒否する。
        assert!(parse_extended_sfen(&format!("{board} b - 1 -"), MoveRules::standard()).is_ok());
        assert_eq!(
            parse_extended_sfen(&format!("{board} b - 1 8c"), MoveRules::standard()),
            Err(SfenError::PromotionDeferredRequiresRule)
        );

        // 第30条promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only: 各規則の単独採用で第5欄を受理し、そのまま往復する。
        let text = format!("{board} b - 1 8c");
        for rules in [
            MoveRules {
                promotion: PromotionRule::OneMoveRecovery,
                ..MoveRules::standard()
            },
            MoveRules {
                promotion: PromotionRule::ZoneWithEntryDelay,
                ..MoveRules::standard()
            },
            MoveRules {
                deferred_pawn_last_rank_only: true,
                ..MoveRules::standard()
            },
        ] {
            let setup = parse_extended_sfen(&text, rules).unwrap();
            assert!(setup.position().promotion_deferred().contains(sq(4, 9)));
            assert_eq!(to_extended_sfen(&setup), text, "{rules:?}");
        }
    }

    /// [`parse_extended_sfen`]の契約に従い、保留升には成れる不成駒を要する。
    /// 成れる駒種はchu-shogi.md第17条第1項による。
    #[test]
    fn deferred_squares_must_hold_an_unpromoted_promotable_piece() {
        let recovery = MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            ..MoveRules::standard()
        };
        // 段c（内部rank 9）: 空升・王将・成銀・歩兵・獅子・奔王を並べる。
        let mut rows = ["12"; 12];
        rows[2] = "1K+SPNQ6";
        let board = rows.join("/");

        // 未成の歩兵がいる升（9c）は受理する。
        let ok = parse_extended_sfen(&format!("{board} b - 1 9c"), recovery).unwrap();
        assert_eq!(
            ok.position().promotion_deferred(),
            Bitboard::from_square(sq(3, 9))
        );

        // 空升12c・王将11c・成駒10c・獅子8c・奔王7cはいずれも拒否する。
        for (invalid, file) in [("12c", 0), ("11c", 1), ("10c", 2), ("8c", 4), ("7c", 5)] {
            assert_eq!(
                parse_extended_sfen(&format!("{board} b - 1 {invalid}"), recovery),
                Err(SfenError::PositionBuild(
                    PositionBuildError::InvalidPosition(PositionError::InvalidPromotionDeferred {
                        square: sq(file, 9)
                    })
                )),
                "{invalid}"
            );
        }
    }

    /// [`parse_extended_sfen`]の欄数と第5欄省略時の契約を検査する。
    #[test]
    fn extended_parser_accepts_only_four_or_five_fields() {
        let rules = MoveRules::standard();
        // 4欄入力は第5欄`-`を明示した5欄入力と同じ解析結果になる。
        let four = parse_extended_sfen(&format!("{EMPTY_BOARD} b - 1"), rules).unwrap();
        let five = parse_extended_sfen(&format!("{EMPTY_BOARD} b - 1 -"), rules).unwrap();
        assert_eq!(four, five);

        // 1〜3欄と6欄以上は拒否する。2欄基本形も拡張解析では拒否される。
        for invalid in [
            EMPTY_BOARD.to_owned(),
            format!("{EMPTY_BOARD} b"),
            format!("{EMPTY_BOARD} b -"),
            format!("{EMPTY_BOARD} b - 1 - extra"),
        ] {
            assert!(matches!(
                parse_extended_sfen(&invalid, rules),
                Err(SfenError::InvalidExtendedFieldCount { .. })
            ));
        }
    }

    /// [`to_extended_sfen`]は常に5欄を出力し、全欄の情報が往復で一致する。
    /// lishogi互換4欄は第5欄を落とした形である。
    #[test]
    fn extended_output_always_writes_five_fields_and_round_trips_all_state() {
        // 盤面・手番・獅子捕獲升・手数・保留集合のすべてが往復で一致する。
        let recovery = MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            ..MoveRules::standard()
        };
        let mut builder = PositionBuilder::new(Color::White);
        let black_silver = sq(4, 9);
        let white_silver = sq(5, 2);
        for (square, color) in [(black_silver, Color::Black), (white_silver, Color::White)] {
            builder
                .put(
                    square,
                    PieceCode::new(color, PieceKind::SilverGeneral).unwrap(),
                )
                .unwrap();
        }
        builder.mark_promotion_deferred(white_silver).unwrap();
        let position = builder.finish().unwrap();
        let setup = SetupPosition::new(position.clone(), Some(black_silver), 4321).unwrap();
        let text = "12/12/4S7/12/12/12/12/12/12/5s6/12/12 w 8c 4321 7j";
        assert_eq!(to_extended_sfen(&setup), text);

        let parsed = parse_extended_sfen(text, recovery).unwrap();
        assert_eq!(parsed.next_move_number(), 4321);
        let mut expected = position;
        expected.set_lion_capture(Some(black_silver)).unwrap();
        assert_eq!(parsed.restore_position().unwrap(), expected);
    }
}
