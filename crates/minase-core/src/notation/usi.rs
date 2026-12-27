//! Lishogi-style extended USI (Universal Shogi Interface) move notation.
//!
//! Moves are written as two or three concatenated square names (file `1..=12` and rank `a..=l`,
//! as produced by [`crate::notation::sfen::square_to_text`]), with an optional trailing `+` for
//! promotion. Three-square moves represent two-stage moves, stationary captures (*igui*), and
//! pass-like adjacent round-trip moves (*jitto*).
//!
//! # Examples
//!
//! ```
//! use minase_core::{MoveGenerator, Position};
//! use minase_core::notation::usi;
//!
//! let pos = Position::initial();
//! let generator = MoveGenerator::standard();
//! let mv = usi::parse(&pos, "7i7h")?;
//! assert_eq!(usi::text(&pos, mv, &generator)?, "7i7h");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use core::fmt;

use crate::board::Direction;
use crate::board::Square;
use crate::movegen::{IllegalMove, MoveGenerator};
use crate::mv::Move;
use crate::piece::{Color, PieceKind};
use crate::position::Position;

use super::sfen::{parse_square, square_to_text};

/// Errors returned while parsing a lishogi-style extended USI move string.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UsiError {
    /// Input contains non-ASCII characters not permitted in USI move grammar.
    NonAscii,
    /// A square field does not name a valid board square.
    InvalidSquare {
        /// 1-based position of the invalid square field.
        field: usize,
    },
    /// The move does not contain 2 or 3 square fields.
    InvalidFieldCount {
        /// Number of square fields found in the input.
        found: usize,
    },
    /// The trailing suffix is invalid, or a promotion/non-promotion marker appears before the end.
    InvalidSuffix,
    /// A zero-distance move (identical origin and destination) was written with only 2 squares.
    InvalidJittoForm,
}

impl fmt::Display for UsiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonAscii => formatter.write_str("USI move must contain only ASCII characters"),
            Self::InvalidSquare { field } => {
                write!(formatter, "invalid USI square in field {field}")
            }
            Self::InvalidFieldCount { found } => write!(
                formatter,
                "USI move has {found} square fields; expected 2 or 3"
            ),
            Self::InvalidSuffix => formatter.write_str("invalid USI move suffix"),
            Self::InvalidJittoForm => {
                formatter.write_str("USI jitto must contain an intermediate square")
            }
        }
    }
}

impl std::error::Error for UsiError {}

/// Validates `mv` against `generator` and formats it in lishogi-style extended USI notation.
///
/// # Errors
///
/// Returns [`IllegalMove`] if `mv` is not in the legal move set generated for `position` by
/// `generator`.
pub fn text(
    position: &Position,
    mv: Move,
    generator: &MoveGenerator,
) -> Result<String, IllegalMove> {
    let mut moves = Vec::new();
    generator.generate_moves(position, &mut moves);
    if !moves.contains(&mv) {
        return Err(IllegalMove(mv));
    }
    Ok(text_generated(position, mv))
}

// 正準じっとの補完方向は chu-shogi.md 第11条・第12条による。

/// Formats an already-generated legal [`Move`] in lishogi-style extended USI notation.
///
/// Concatenates the origin, optional intermediate square, and destination formatted by
/// [`square_to_text`], appending `+` for promotion and no suffix for non-promotion.
///
/// Because a canonical pass-like adjacent round-trip move (*jitto*) stores `mid: None` and
/// `to == from`, this function supplies the empty legal first-step square with the smallest
/// [`Square::dense_index`]. The caller must ensure that a canonical *jitto* was generated as a
/// legal move for `position` (or use [`text`] to validate first).
///
/// # Panics
///
/// Panics if `mv` is a canonical *jitto* (`mid.is_none() && to == from`) whose origin does not
/// hold a lion, horned falcon, or soaring eagle, or has no empty adjacent first-step square in
/// that piece's legal *jitto* directions.
pub fn text_generated(position: &Position, mv: Move) -> String {
    let mid = if mv.mid.is_none() && mv.to == mv.from {
        Some(jitto_intermediate(position, mv.from))
    } else {
        mv.mid
    };

    let mut output = square_to_text(mv.from);
    if let Some(mid) = mid {
        output.push_str(&square_to_text(mid));
    }
    output.push_str(&square_to_text(mv.to));
    if mv.promote {
        output.push('+');
    }
    output
}

/// Parses a lishogi-style extended USI move string into a canonical [`Move`].
///
/// Accepts 2 or 3 concatenated ASCII square names (as produced by [`square_to_text`]) with no
/// separators. A trailing `+` indicates promotion, while `=`, `?`, or no suffix indicates
/// non-promotion. Piece-drop syntax is not accepted, and a two-square move whose origin equals
/// its destination is rejected.
///
/// For a three-square move whose intermediate square does not hold an opponent's piece in
/// `position`, `mid` is normalized to `None` regardless of destination (producing a canonical
/// *jitto* when `to == from`, or a direct two-step move otherwise). Only canonical normalization
/// is performed; full move legality is not checked.
///
/// # Errors
///
/// Returns [`UsiError`] if the input contains non-ASCII characters, invalid square names, fewer
/// than 2 or more than 3 squares, an invalid suffix, or a two-square zero-distance move.
pub fn parse(position: &Position, input: &str) -> Result<Move, UsiError> {
    if !input.is_ascii() {
        return Err(UsiError::NonAscii);
    }
    let (body, promote) = split_suffix(input)?;
    let squares = parse_squares(body)?;
    if !matches!(squares.len(), 2 | 3) {
        return Err(UsiError::InvalidFieldCount {
            found: squares.len(),
        });
    }

    let from = squares[0];
    let (mid, to) = if squares.len() == 2 {
        (None, squares[1])
    } else {
        (Some(squares[1]), squares[2])
    };
    if mid.is_none() && to == from {
        return Err(UsiError::InvalidJittoForm);
    }
    let mid = mid.filter(|&square| {
        position
            .piece_at(square)
            .is_some_and(|piece| piece.color() == Some(position.side_to_move().opposite()))
    });

    Ok(Move {
        from,
        mid,
        to,
        promote,
    })
}

/// 末尾の接尾辞を切り離し、升名部分と成りの選択を返す。
///
/// `+`は成り、`=`と`?`は不成を表す。接尾辞が末尾以外に現れる入力は拒否する。
fn split_suffix(input: &str) -> Result<(&str, bool), UsiError> {
    let Some(last) = input.as_bytes().last().copied() else {
        return Ok((input, false));
    };
    let body = if matches!(last, b'+' | b'=' | b'?') {
        &input[..input.len() - 1]
    } else {
        input
    };
    if body.bytes().any(|byte| matches!(byte, b'+' | b'=' | b'?')) {
        Err(UsiError::InvalidSuffix)
    } else {
        Ok((body, last == b'+'))
    }
}

/// 区切りなしで連結された升名列を先頭から順に解析する。
///
/// 各升名は筋の数字1〜2桁と段の英字1文字からなる。
fn parse_squares(mut input: &str) -> Result<Vec<Square>, UsiError> {
    let mut squares = Vec::new();
    while !input.is_empty() {
        if !input.as_bytes()[0].is_ascii_digit() {
            return if squares.len() >= 2 {
                Err(UsiError::InvalidSuffix)
            } else {
                Err(UsiError::InvalidSquare {
                    field: squares.len() + 1,
                })
            };
        }

        let rank_index = input
            .bytes()
            .take(3)
            .position(|byte| !byte.is_ascii_digit())
            .ok_or(UsiError::InvalidSquare {
                field: squares.len() + 1,
            })?;
        if !(1..=2).contains(&rank_index) || input.len() <= rank_index {
            return Err(UsiError::InvalidSquare {
                field: squares.len() + 1,
            });
        }
        let end = rank_index + 1;
        let square = parse_square(&input[..end]).ok_or(UsiError::InvalidSquare {
            field: squares.len() + 1,
        })?;
        squares.push(square);
        input = &input[end..];
    }
    Ok(squares)
}

/// 正準じっとの表記へ補う中間升を返す。
///
/// 駒種と手番に応じた第1段階の方向のうち、空升で内部密番号が最小の升を選ぶ。
///
/// # Panics
///
/// 移動元にじっとが可能な駒(獅子・角鷹・飛鷲)がない場合、または第1段階に
/// 使える空升がない場合にパニックする。
fn jitto_intermediate(position: &Position, from: Square) -> Square {
    let piece = position
        .piece_at(from)
        .expect("a canonical jitto origin must contain a piece");
    let kind = piece.kind().expect("a board piece must have a piece kind");
    let color = piece.color().expect("a board piece must have a color");

    let directions: &[Direction] = match (kind, color) {
        (PieceKind::Lion, _) => &Direction::ALL,
        (PieceKind::HornedFalcon, Color::Black) => &[Direction::North],
        (PieceKind::HornedFalcon, Color::White) => &[Direction::South],
        (PieceKind::SoaringEagle, Color::Black) => &[Direction::NorthEast, Direction::NorthWest],
        (PieceKind::SoaringEagle, Color::White) => &[Direction::SouthEast, Direction::SouthWest],
        _ => panic!("a canonical jitto must move a lion, horned falcon, or soaring eagle"),
    };

    directions
        .iter()
        .filter_map(|direction| from.offset(direction.file_delta(), direction.rank_delta()))
        .filter(|&square| position.piece_at(square).is_none())
        .min_by_key(|square| square.dense_index())
        .expect("a canonical jitto must have an empty first-step square")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movegen::MoveGenerator;
    use crate::piece::PieceCode;
    use crate::test_util::{position, position_from_codes, sq};

    #[test]
    fn suffix_is_rejected_inside_the_move_even_with_a_final_suffix() {
        let position = Position::empty(Color::Black);
        for inside in ['+', '=', '?'] {
            for final_suffix in ['+', '=', '?'] {
                let input = format!("7g{inside}7d{final_suffix}");
                assert_eq!(
                    parse(&position, &input),
                    Err(UsiError::InvalidSuffix),
                    "{input}"
                );
            }
        }
    }

    fn generated(pos: &Position) -> Vec<Move> {
        let mut moves = Vec::new();
        MoveGenerator::standard().generate_moves(pos, &mut moves);
        moves
    }

    fn single_piece_position(color: Color, kind: PieceKind, from: Square) -> Position {
        position(color, &[(from, color, kind)])
    }

    fn single_promoted_piece_position(color: Color, kind: PieceKind, from: Square) -> Position {
        position_from_codes(
            color,
            &[(from, PieceCode::new_promoted(color, kind).unwrap())],
        )
    }

    fn canonical_jitto(from: Square) -> Move {
        Move {
            from,
            mid: None,
            to: from,
            promote: false,
        }
    }

    // 監査「非ASCIIのUSI着手文字列」: 外部入力の構文誤りはUsiErrorであり、
    // UTF-8文字境界に依存するpanicでプロセスを停止してはならない。
    #[test]
    fn non_ascii_move_text_is_rejected_as_a_parse_error() {
        let empty = Position::empty(Color::Black);

        for invalid in ["1あ", "7gあ", "あ7g", "7g7あ+"] {
            assert_eq!(parse(&empty, invalid), Err(UsiError::NonAscii), "{invalid}");
        }
    }

    /// [`parse`]の升名の連結と駒打ち形式を認めない契約を検査する。
    #[test]
    fn move_strings_concatenate_square_names_without_separators() {
        let empty = Position::empty(Color::Black);

        // 2桁筋を含む指し手の正しい切り出し。
        assert_eq!(
            parse(&empty, "12a12b"),
            Ok(Move {
                from: sq(0, 11),
                mid: None,
                to: sq(0, 10),
                promote: false,
            })
        );
        assert_eq!(
            parse(&empty, "1a12b"),
            Ok(Move {
                from: sq(11, 11),
                mid: None,
                to: sq(0, 10),
                promote: false,
            })
        );

        for (invalid, expected) in [
            ("", UsiError::InvalidFieldCount { found: 0 }),
            ("7g", UsiError::InvalidFieldCount { found: 1 }),
            ("7g7d7e7f", UsiError::InvalidFieldCount { found: 4 }),
            ("7m7d", UsiError::InvalidSquare { field: 1 }),
            ("13a1a", UsiError::InvalidSquare { field: 1 }),
            ("0a1a", UsiError::InvalidSquare { field: 1 }),
            ("7g7m", UsiError::InvalidSquare { field: 2 }),
            ("7gf9", UsiError::InvalidSquare { field: 2 }),
            ("7g7d#", UsiError::InvalidSuffix),
        ] {
            assert_eq!(parse(&empty, invalid), Err(expected), "{invalid}");
        }
        // 駒打ち形式、区切り文字、USIコマンドなどは指し手として受理しない。
        for invalid in ["P*3d", "7g 7d", "7g-7d", "resign", "@@@@"] {
            assert!(parse(&empty, invalid).is_err(), "{invalid}");
        }
    }

    // 1歩停止も2升跳び直行も2升連結で書き、mid: Noneの移動に対応する
    // （docs/research/usi-lishogi.md「指し手の文字列表記」第1項・第3項、[`Move`]の正準形の契約）。
    #[test]
    fn two_square_form_maps_to_mid_none_and_rejects_zero_distance() {
        let empty = Position::empty(Color::Black);
        let step = Move {
            from: sq(6, 6),
            mid: None,
            to: sq(7, 7),
            promote: false,
        };
        let jump = Move {
            from: sq(6, 6),
            mid: None,
            to: sq(5, 8),
            promote: false,
        };

        assert_eq!(parse(&empty, "6f5e"), Ok(step));
        assert_eq!(parse(&empty, "6f7d"), Ok(jump));
        assert_eq!(text_generated(&empty, step), "6f5e");
        assert_eq!(text_generated(&empty, jump), "6f7d");

        // 距離0の2升連結は不合法であり、じっとは必ず3升連結で表す
        // （docs/research/usi-lishogi.md「指し手の文字列表記」第4項）。
        assert_eq!(parse(&empty, "6f6f"), Err(UsiError::InvalidJittoForm));
    }

    // 3升連結の具体例（二段捕獲6f5e6d・居喰い6i5h6i・じっと6f6g6f）が
    // 実際の合法手として存在する（docs/research/usi-lishogi.md「指し手の文字列表記」第3項、
    // chu-shogi.md第3条・第12条）。
    #[test]
    fn lishogi_documented_three_square_examples_are_legal_moves() {
        // 6fの獅子が5eの相手駒を取って6dへ達する二段捕獲。
        let capture_position = position(
            Color::Black,
            &[
                (sq(6, 6), Color::Black, PieceKind::Lion),
                (sq(7, 7), Color::White, PieceKind::Pawn),
            ],
        );
        let capture = parse(&capture_position, "6f5e6d").unwrap();
        assert_eq!(
            capture,
            Move {
                from: sq(6, 6),
                mid: Some(sq(7, 7)),
                to: sq(6, 8),
                promote: false,
            }
        );
        assert!(generated(&capture_position).contains(&capture));
        assert_eq!(text_generated(&capture_position, capture), "6f5e6d");

        // 5hの相手駒を取って6iへ戻る居喰い（chu-shogi.md第3条第14項・第12条第8項）。
        let igui_position = position(
            Color::Black,
            &[
                (sq(6, 3), Color::Black, PieceKind::Lion),
                (sq(7, 4), Color::White, PieceKind::Pawn),
            ],
        );
        let igui = parse(&igui_position, "6i5h6i").unwrap();
        assert_eq!(
            igui,
            Move {
                from: sq(6, 3),
                mid: Some(sq(7, 4)),
                to: sq(6, 3),
                promote: false,
            }
        );
        assert!(generated(&igui_position).contains(&igui));
        assert_eq!(text_generated(&igui_position, igui), "6i5h6i");

        // 空の中間升6gを経て元の升へ戻るじっと（chu-shogi.md第3条第13項・第12条第9項）。
        let jitto_position = single_piece_position(Color::Black, PieceKind::Lion, sq(6, 6));
        let jitto = parse(&jitto_position, "6f6g6f").unwrap();
        assert_eq!(jitto, canonical_jitto(sq(6, 6)));
        assert!(generated(&jitto_position).contains(&jitto));
    }

    /// [`text_generated`]と[`parse`]の成り・不成の接尾辞の契約を検査する。
    // `?`の用途の一次資料は未確認のため、shogiops互換の受理を実装上の契約として固定する。
    #[test]
    fn promotion_suffix_writes_plus_and_reads_equals_and_question_as_non_promotion() {
        let empty = Position::empty(Color::Black);
        let plain = Move {
            from: sq(5, 5),
            mid: None,
            to: sq(5, 8),
            promote: false,
        };
        let promoted = Move {
            promote: true,
            ..plain
        };

        assert_eq!(parse(&empty, "7g7d"), Ok(plain));
        assert_eq!(parse(&empty, "7g7d="), Ok(plain));
        assert_eq!(parse(&empty, "7g7d?"), Ok(plain));
        assert_eq!(parse(&empty, "7g7d+"), Ok(promoted));
        assert_eq!(text_generated(&empty, plain), "7g7d");
        assert_eq!(text_generated(&empty, promoted), "7g7d+");

        // 記号の重複の拒否。
        for invalid in ["7g7d++", "7g7d+=", "7g7d=?"] {
            assert_eq!(
                parse(&empty, invalid),
                Err(UsiError::InvalidSuffix),
                "{invalid}"
            );
        }
    }

    /// [`parse`]の契約に従い、中間升の占有から[`Move`]の正準形へ変換する。
    #[test]
    fn three_square_input_normalizes_by_intermediate_occupancy() {
        let from = sq(6, 6);
        let mid = sq(7, 7);
        let to = sq(6, 8);
        let direct = Move {
            from,
            mid: None,
            to,
            promote: false,
        };

        // 中間升に相手駒がある: mid: Someのまま保持する。
        let enemy = position(
            Color::Black,
            &[
                (from, Color::Black, PieceKind::Lion),
                (mid, Color::White, PieceKind::Pawn),
            ],
        );
        assert_eq!(
            parse(&enemy, "6f5e6d"),
            Ok(Move {
                mid: Some(mid),
                ..direct
            })
        );

        // 空の中間升: 直接の二段移動へ正規化する。
        let alone = single_piece_position(Color::Black, PieceKind::Lion, from);
        assert_eq!(parse(&alone, "6f5e6d"), Ok(direct));

        // 自駒の中間升: 「相手駒がなければ正規化」に含まれ、直接移動として合法手照合に委ねる。
        let friendly = position(
            Color::Black,
            &[
                (from, Color::Black, PieceKind::Lion),
                (mid, Color::Black, PieceKind::Pawn),
            ],
        );
        assert_eq!(parse(&friendly, "6f5e6d"), Ok(direct));

        // 空升経由の往復は正準じっとへ、相手駒経由の往復は居喰い（mid: Some）のまま。
        assert_eq!(parse(&alone, "6f5e6f"), Ok(canonical_jitto(from)));
        assert_eq!(
            parse(&enemy, "6f5e6f"),
            Ok(Move {
                from,
                mid: Some(mid),
                to: from,
                promote: false,
            })
        );

        // 正準形を文字列化して再解析しても同じMoveになり、正規化は冪等である。
        let rendered = text_generated(&alone, direct);
        assert_eq!(rendered, "6f6d");
        assert_eq!(parse(&alone, &rendered), Ok(direct));
    }

    /// じっとには、chu-shogi.md第11・12条が認める空の第1段階の升のうち
    /// [`Square::dense_index`]が最小の升を補う。
    #[test]
    fn articles_11_and_12_jitto_text_supplies_a_deterministic_legal_first_step_square() {
        let from = sq(5, 5);
        let lion = single_piece_position(Color::Black, PieceKind::Lion, from);
        assert_eq!(text_generated(&lion, canonical_jitto(from)), "7g8h7g");

        // 隣接升が1つを残して塞がれた獅子は、残る唯一の空升を代表升にする（候補一意）。
        let corner_position = position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::Lion),
                (sq(1, 0), Color::Black, PieceKind::Pawn),
                (sq(1, 1), Color::Black, PieceKind::Pawn),
            ],
        );
        assert_eq!(
            text_generated(&corner_position, canonical_jitto(sq(0, 0))),
            "12l12k12l"
        );

        // 角鷹の第1段階は前方1方向だけ（chu-shogi.md第11条第1項・第7項）。先後で向きが変わる。
        for (color, expected) in [(Color::Black, "7g7f7g"), (Color::White, "7g7h7g")] {
            let falcon = single_promoted_piece_position(color, PieceKind::HornedFalcon, from);
            assert_eq!(text_generated(&falcon, canonical_jitto(from)), expected);
        }

        // 飛鷲は前斜め2方向のうち片方だけが空なら、その方向が代表升になる（第11条第2・8項）。
        for (color, blocked_square, expected_open, expected_blocked) in [
            (Color::Black, sq(4, 6), "7g8f7g", "7g6f7g"),
            (Color::White, sq(4, 4), "7g8h7g", "7g6h7g"),
        ] {
            let open = single_promoted_piece_position(color, PieceKind::SoaringEagle, from);
            assert_eq!(
                text_generated(&open, canonical_jitto(from)),
                expected_open,
                "{color:?}: both first steps are empty"
            );
            let blocked = position_from_codes(
                color,
                &[
                    (
                        from,
                        PieceCode::new_promoted(color, PieceKind::SoaringEagle).unwrap(),
                    ),
                    (
                        blocked_square,
                        PieceCode::new(color, PieceKind::Pawn).unwrap(),
                    ),
                ],
            );
            assert_eq!(
                text_generated(&blocked, canonical_jitto(from)),
                expected_blocked,
                "{color:?}: preferred first step is occupied"
            );
        }
    }

    // 公開文字列化APIは生成器の合法手集合を境界とする。
    #[test]
    fn articles_9_and_18_public_text_rejects_moves_outside_the_legal_set() {
        let position = Position::initial();
        let generator = MoveGenerator::standard();
        let legal = Move {
            from: sq(5, 3),
            mid: None,
            to: sq(5, 4),
            promote: false,
        };
        assert_eq!(text(&position, legal, &generator).as_deref(), Ok("7i7h"));

        for (case, invalid) in [
            (
                "empty origin",
                Move {
                    from: sq(5, 5),
                    mid: None,
                    to: sq(5, 6),
                    promote: false,
                },
            ),
            (
                "pawn moves two squares",
                Move {
                    to: sq(5, 5),
                    ..legal
                },
            ),
            (
                "pawn promotes outside the enemy camp",
                Move {
                    promote: true,
                    ..legal
                },
            ),
        ] {
            assert_eq!(
                text(&position, invalid, &generator),
                Err(IllegalMove(invalid)),
                "{case}"
            );
        }
    }

    /// [`text_generated`]と[`cecp::legs`]の出力から同じ合法手を復元できる。
    // CECPのじっとは移動元を運ばないため、表記層での往復対象から除く。
    #[test]
    fn both_notations_round_trip_legal_moves_in_representative_positions() {
        // (b)(c) 獅子・角鷹・飛鷲の2段階移動・居喰いが合法な局面。
        let special = position_from_codes(
            Color::Black,
            &[
                (
                    sq(5, 5),
                    PieceCode::new(Color::Black, PieceKind::Lion).unwrap(),
                ),
                (
                    sq(1, 1),
                    PieceCode::new_promoted(Color::Black, PieceKind::HornedFalcon).unwrap(),
                ),
                (
                    sq(9, 1),
                    PieceCode::new_promoted(Color::Black, PieceKind::SoaringEagle).unwrap(),
                ),
                (
                    sq(5, 6),
                    PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
                ),
                (
                    sq(6, 6),
                    PieceCode::new(Color::White, PieceKind::SilverGeneral).unwrap(),
                ),
                (
                    sq(1, 2),
                    PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
                ),
                (
                    sq(8, 2),
                    PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
                ),
            ],
        );
        // (d) 成りと不成が選択できる局面（chu-shogi.md第18条）。
        let promotion = position(Color::Black, &[(sq(4, 7), Color::Black, PieceKind::Pawn)]);
        // (a) 初期局面と、じっとを含む単駒局面群。
        let positions = [
            Position::initial(),
            special,
            single_piece_position(Color::Black, PieceKind::Lion, sq(5, 5)),
            single_promoted_piece_position(Color::Black, PieceKind::HornedFalcon, sq(5, 5)),
            single_promoted_piece_position(Color::White, PieceKind::HornedFalcon, sq(5, 5)),
            single_promoted_piece_position(Color::Black, PieceKind::SoaringEagle, sq(5, 5)),
            single_promoted_piece_position(Color::White, PieceKind::SoaringEagle, sq(5, 5)),
            promotion,
        ];

        let generated_moves: Vec<_> = positions.iter().map(generated).collect();
        for (pos, moves) in positions.iter().zip(&generated_moves) {
            assert!(!moves.is_empty());
            for &mv in moves {
                let rendered = text_generated(pos, mv);
                // Move単位の往復一致（parse(position, text_generated(position, m)) == m）。
                assert_eq!(parse(pos, &rendered), Ok(mv), "{rendered}");
                if mv.mid.is_some() || mv.to != mv.from {
                    let wire = crate::notation::cecp::legs(mv).concat();
                    assert_eq!(crate::notation::cecp::parse(pos, &wire), Ok(mv), "{wire}");
                }
            }
        }

        // 検査対象が空でないことを確かめるため、類型(1)(2)を獅子・角鷹・飛鷲の各出自で確認する。
        let special_moves = &generated_moves[1];
        for origin in [sq(5, 5), sq(1, 1), sq(9, 1)] {
            // (1) 経路捕獲つき2段階移動（mid: Some かつ to != from）。
            assert!(
                special_moves
                    .iter()
                    .any(|mv| mv.from == origin && mv.mid.is_some() && mv.to != origin)
            );
            // (2) 居喰い（mid: Some かつ to == from）。
            assert!(
                special_moves
                    .iter()
                    .any(|mv| mv.from == origin && mv.mid.is_some() && mv.to == origin)
            );
        }
        // (3) 正準じっとを獅子と、角鷹・飛鷲の先後で確認する。
        for moves in &generated_moves[2..=6] {
            assert!(
                moves
                    .iter()
                    .any(|mv| mv.mid.is_none() && mv.to == mv.from && !mv.promote)
            );
        }
        // (4) 成りと(5) 同一from/toの不成。
        let promotion_moves = &generated_moves[7];
        let promote_move = promotion_moves
            .iter()
            .copied()
            .find(|mv| mv.promote)
            .unwrap();
        assert!(
            promotion_moves.iter().any(|mv| {
                !mv.promote && mv.from == promote_move.from && mv.to == promote_move.to
            })
        );
    }
}
