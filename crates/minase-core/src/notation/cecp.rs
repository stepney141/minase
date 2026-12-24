//! Multi-leg CECP (Chess Engine Communication Protocol) move notation.
//!
//! Supports the XBoard and HaChu move format for chu shogi, representing two-stage moves by the
//! lion, horned falcon, and soaring eagle as two comma-separated legs within a single move.
//!
//! # Examples
//!
//! ```
//! use minase_core::Position;
//! use minase_core::notation::cecp;
//!
//! let pos = Position::initial();
//! let mv = cecp::parse(&pos, "f4f5")?;
//! assert_eq!(cecp::legs(mv), vec!["f4f5"]);
//! # Ok::<(), cecp::CecpError>(())
//! ```

// 獅子、角鷹および飛鷲の2段階移動も1手として扱う(chu-shogi.md 第11条・第12条)。
// エラー種別は第3条・第4条・第11条・第12条・第18条に基づく。

use core::fmt;

use crate::board::Square;
use crate::mv::Move;
use crate::position::Position;

/// Errors returned while parsing a CECP multi-leg move string.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CecpError {
    /// A square name does not fall on the 12×12 board.
    InvalidSquare {
        /// 1-based leg index containing the invalid square.
        leg: usize,
        /// 1-based square position within the leg.
        field: usize,
    },
    /// The move does not consist of 1 or 2 legs.
    InvalidLegCount {
        /// Number of comma-separated legs found in the input.
        found: usize,
    },
    /// A leg has invalid syntax or trailing characters after its two squares.
    MalformedLeg {
        /// 1-based index of the malformed leg.
        leg: usize,
    },
    /// The second leg does not start at the destination square of the first leg.
    LegDiscontinuity,
    /// The promotion or non-promotion suffix is invalid or appears before the final leg.
    InvalidSuffix,
    /// A single leg has identical origin and destination squares.
    InvalidJittoForm,
    /// Input contains `@` (such as `@@@@`), which requires legal-move context to resolve.
    MalformedJittoInput,
}

impl fmt::Display for CecpError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSquare { leg, field } => {
                write!(formatter, "invalid CECP square in leg {leg}, field {field}")
            }
            Self::InvalidLegCount { found } => {
                write!(formatter, "CECP move has {found} legs; expected 1 or 2")
            }
            Self::MalformedLeg { leg } => write!(formatter, "malformed CECP move leg {leg}"),
            Self::LegDiscontinuity => formatter.write_str("CECP move legs are not continuous"),
            Self::InvalidSuffix => formatter.write_str("invalid CECP move suffix"),
            Self::InvalidJittoForm => {
                formatter.write_str("CECP jitto cannot be written as one same-square leg")
            }
            Self::MalformedJittoInput => {
                formatter.write_str("CECP @@@@ jitto requires legal-move context")
            }
        }
    }
}

impl std::error::Error for CecpError {}

/// Parses a CECP multi-leg move string into a canonical [`Move`].
///
/// Each square name concatenates a file letter (`a..=l`) and a rank number (`1..=12`) with no
/// leading zero, where file `a` is internal file `0` and rank `1` is Black's bottom rank. A leg
/// concatenates an origin and destination square, and a move consists of either 1 leg or 2
/// continuous legs separated by a comma. A trailing `+` indicates promotion, while `=` or no
/// suffix indicates non-promotion; suffixes are permitted only at the end of the final leg. A
/// single same-square leg and `@@@@` are rejected; resolving `@@@@` into a legal pass-like
/// adjacent round-trip move (*jitto*) is the responsibility of a protocol layer with access to
/// the legal move set.
///
/// For a two-leg move whose intermediate square does not hold an opponent's piece in `position`,
/// `mid` is normalized to `None` regardless of destination (producing a canonical *jitto* when
/// `to == from`). Only canonical normalization is performed; full move legality is not checked.
///
/// # Errors
///
/// Returns [`CecpError`] if the input has invalid square names, fewer than 1 or more than 2 legs,
/// malformed leg syntax, discontinuous legs, an invalid suffix, a single same-square leg, or any
/// `@` character.
pub fn parse(position: &Position, input: &str) -> Result<Move, CecpError> {
    if input.bytes().any(|byte| byte == b'@') {
        return Err(CecpError::MalformedJittoInput);
    }

    let (body, promote) = split_suffix(input)?;
    let leg_texts: Vec<_> = body.split(',').collect();
    if !matches!(leg_texts.len(), 1 | 2) {
        return Err(CecpError::InvalidLegCount {
            found: leg_texts.len(),
        });
    }

    let first = parse_leg(leg_texts[0], 1)?;
    let (mid, to) = if leg_texts.len() == 1 {
        if first.0 == first.1 {
            return Err(CecpError::InvalidJittoForm);
        }
        (None, first.1)
    } else {
        let second = parse_leg(leg_texts[1], 2)?;
        if first.1 != second.0 {
            return Err(CecpError::LegDiscontinuity);
        }
        (Some(first.1), second.1)
    };

    let mid = mid.filter(|&square| {
        position
            .piece_at(square)
            .is_some_and(|piece| piece.color() == Some(position.side_to_move().opposite()))
    });

    Ok(Move {
        from: first.0,
        mid,
        to,
        promote,
    })
}

// 正準じっとの表現は chu-shogi.md 第11条・第12条による。

/// Formats a [`Move`] as a sequence of CECP `move` line payloads.
///
/// A move without an intermediate capture yields 1 string; a two-stage move with an intermediate
/// capture (`mid: Some(_)`) yields 2 strings, with a trailing comma appended to the first leg. A
/// canonical pass-like adjacent round-trip move (*jitto*, `mid: None` and `to == from`) yields
/// the single string `"@@@@"`. A promotion `+` is attached only to the final leg, and
/// non-promotion carries no suffix. See [`parse`] for square coordinate conventions.
pub fn legs(mv: Move) -> Vec<String> {
    if mv.mid.is_none() && mv.to == mv.from {
        return vec!["@@@@".to_owned()];
    }

    let from = square_to_text(mv.from);
    let to = square_to_text(mv.to);
    let suffix = if mv.promote { "+" } else { "" };
    if let Some(mid) = mv.mid {
        let mid = square_to_text(mid);
        vec![format!("{from}{mid},"), format!("{mid}{to}{suffix}")]
    } else {
        vec![format!("{from}{to}{suffix}")]
    }
}

/// 末尾の接尾辞を切り離し、レグ本文と成りの選択を返す。
///
/// `+`は成り、`=`は不成を表す。接尾辞が末尾以外に現れる入力は拒否する。
fn split_suffix(input: &str) -> Result<(&str, bool), CecpError> {
    let Some(last) = input.as_bytes().last().copied() else {
        return Ok((input, false));
    };
    let (body, promote) = match last {
        b'+' => (&input[..input.len() - 1], true),
        b'=' => (&input[..input.len() - 1], false),
        _ => (input, false),
    };
    if body.bytes().any(|byte| matches!(byte, b'+' | b'=' | b'?')) {
        Err(CecpError::InvalidSuffix)
    } else {
        Ok((body, promote))
    }
}

/// 1レグ(始点升と終点升の連結)を解析する。
fn parse_leg(input: &str, leg: usize) -> Result<(Square, Square), CecpError> {
    let (from, remaining) = parse_square_prefix(input, leg, 1)?;
    let (to, remaining) = parse_square_prefix(remaining, leg, 2)?;
    if !remaining.is_empty() {
        return Err(CecpError::MalformedLeg { leg });
    }
    Ok((from, to))
}

/// 入力の先頭からCECP升名(筋英字1文字と段数字1〜2桁)を1個読み取り、残りを返す。
fn parse_square_prefix(input: &str, leg: usize, field: usize) -> Result<(Square, &str), CecpError> {
    let invalid = CecpError::InvalidSquare { leg, field };
    let bytes = input.as_bytes();
    let Some(&file_byte) = bytes.first() else {
        return Err(invalid);
    };
    if !(b'a'..=b'l').contains(&file_byte) {
        return Err(invalid);
    }

    let digit_count = bytes[1..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if !(1..=2).contains(&digit_count) || bytes[1] == b'0' {
        return Err(invalid);
    }
    let rank_number = if digit_count == 1 {
        bytes[1] - b'0'
    } else {
        (bytes[1] - b'0') * 10 + (bytes[2] - b'0')
    };
    let square = Square::new(file_byte - b'a', rank_number - 1).ok_or(invalid)?;
    Ok((square, &input[digit_count + 1..]))
}

/// 升をCECP升名(例: `f6`)へ変換する。
fn square_to_text(square: Square) -> String {
    let mut output = String::with_capacity(3);
    output.push(char::from(b'a' + square.file()));
    output.push_str(&(square.rank() + 1).to_string());
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::usi;
    use crate::piece::{Color, PieceKind};
    use crate::test_util::{position, sq};

    fn canonical_jitto(from: Square) -> Move {
        Move {
            from,
            mid: None,
            to: from,
            promote: false,
        }
    }

    /// [`parse`]の升名の契約を全144升で検査する。
    #[test]
    fn cecp_squares_cover_all_144_squares_and_correspond_to_usi_names() {
        let empty = Position::empty(Color::Black);
        // 終点を内部(1,1)=b2に固定し、四隅と内部升の文字表記を確かめる。
        for (square, expected) in [
            (sq(0, 0), "a1b2"),
            (sq(11, 0), "l1b2"),
            (sq(0, 11), "a12b2"),
            (sq(11, 11), "l12b2"),
            (sq(5, 5), "f6b2"),
            (sq(8, 8), "i9b2"),
        ] {
            let mv = Move {
                from: square,
                mid: None,
                to: sq(1, 1),
                promote: false,
            };
            assert_eq!(legs(mv), [expected]);
            assert_eq!(parse(&empty, expected), Ok(mv));
        }
        // 先手の左下から見た両表記の座標順（D5-CECP-01）。
        let cecp_files = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l'];
        let cecp_ranks = [
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12",
        ];
        let usi_files = [
            "12", "11", "10", "9", "8", "7", "6", "5", "4", "3", "2", "1",
        ];
        let usi_ranks = ['l', 'k', 'j', 'i', 'h', 'g', 'f', 'e', 'd', 'c', 'b', 'a'];
        for rank in 0..12 {
            for file in 0..12 {
                let square = sq(file, rank);
                let (file, rank) = (usize::from(file), usize::from(rank));
                // じっと表記を避けるため、b2からだけは別の終点を使う。
                let (to, to_name) = if square == sq(1, 1) {
                    (sq(2, 2), "c3")
                } else {
                    (sq(1, 1), "b2")
                };
                let mv = Move {
                    from: square,
                    mid: None,
                    to,
                    promote: false,
                };
                let expected_cecp = format!("{}{}{to_name}", cecp_files[file], cecp_ranks[rank]);
                assert_eq!(legs(mv), [expected_cecp.as_str()], "{square:?}");
                assert_eq!(parse(&empty, &expected_cecp), Ok(mv), "{expected_cecp}");
                assert_eq!(
                    super::super::sfen::square_to_text(square),
                    format!("{}{}", usi_files[file], usi_ranks[rank]),
                    "{expected_cecp}"
                );
            }
        }

        // USI 7g7dとCECP f6f9は同じMoveを表す。
        // docs/research/cecp.md第5章「筋aの左右の向き」にある
        // HaChu内蔵FENとlishogi初期SFENの盤面文字列の一致から導く。
        let mv = Move {
            from: sq(5, 5),
            mid: None,
            to: sq(5, 8),
            promote: false,
        };
        assert_eq!(usi::text_generated(&empty, mv), "7g7d");
        assert_eq!(legs(mv), ["f6f9"]);
        assert_eq!(parse(&empty, "f6f9"), Ok(mv));

        // 2桁段（a10〜l12）の解析。
        assert_eq!(
            parse(&empty, "a10a11"),
            Ok(Move {
                from: sq(0, 9),
                mid: None,
                to: sq(0, 10),
                promote: false,
            })
        );
        // 盤外の升名の拒否。
        for invalid in ["a0b1", "a13b1", "m1a1", "e01d1"] {
            assert_eq!(
                parse(&empty, invalid),
                Err(CecpError::InvalidSquare { leg: 1, field: 1 }),
                "{invalid}"
            );
        }
    }

    /// [`parse`]のレグ数と連続性の契約を検査する。
    #[test]
    fn comma_separated_legs_parse_with_continuity() {
        // d6とg7に相手駒を置き、2段階捕獲と居喰いを実経路で受ける。
        let board = position(
            Color::Black,
            &[
                (sq(3, 5), Color::White, PieceKind::Pawn),
                (sq(6, 6), Color::White, PieceKind::Pawn),
            ],
        );

        // 1レグはmid: None相当。
        assert_eq!(
            parse(&board, "e6c6"),
            Ok(Move {
                from: sq(4, 5),
                mid: None,
                to: sq(2, 5),
                promote: false,
            })
        );
        // 2レグは第1レグ終点を経由する2段階移動。
        assert_eq!(
            parse(&board, "e6d6,d6c6"),
            Ok(Move {
                from: sq(4, 5),
                mid: Some(sq(3, 5)),
                to: sq(2, 5),
                promote: false,
            })
        );
        // 居喰いの2レグ表記（docs/research/hachu.md第7節の実例）。
        assert_eq!(
            parse(&board, "f6g7,g7f6"),
            Ok(Move {
                from: sq(5, 5),
                mid: Some(sq(6, 6)),
                to: sq(5, 5),
                promote: false,
            })
        );

        // レグ不連続の拒否。
        assert_eq!(parse(&board, "e6d6,c6b6"), Err(CecpError::LegDiscontinuity));
        // docs/research/cecp.md第5章では中将棋は2レグで足り、
        // 関数契約も1〜2レグの解析だけを定めるため、明文の拒否規定がない
        // 3レグ以上の拒否は実装上の契約として固定する。
        assert_eq!(
            parse(&board, "e6d6,d6c6,c6b6"),
            Err(CecpError::InvalidLegCount { found: 3 })
        );
        // 空レグの拒否。
        for (invalid, leg, field) in [("e6d6,", 2, 1), (",d6e6", 1, 1), ("e6d6,d6c123", 2, 2)] {
            assert_eq!(
                parse(&board, invalid),
                Err(CecpError::InvalidSquare { leg, field }),
                "{invalid}"
            );
        }
    }

    /// [`legs`]の行数、コンマ、じっとの出力契約を検査する。
    #[test]
    fn legs_output_splits_two_stage_moves_and_writes_jitto_as_null_move() {
        // 2段階捕獲: 非最終レグだけが末尾コンマを持つ。
        assert_eq!(
            legs(Move {
                from: sq(4, 5),
                mid: Some(sq(3, 5)),
                to: sq(2, 5),
                promote: false,
            }),
            ["e6d6,", "d6c6"]
        );
        // 居喰い。
        assert_eq!(
            legs(Move {
                from: sq(4, 5),
                mid: Some(sq(3, 5)),
                to: sq(4, 5),
                promote: false,
            }),
            ["e6d6,", "d6e6"]
        );
        // 正準じっとは`@@@@`の1行であり、往復2レグ（e6f6,＋f6e6）にはならない
        // （HaChuは往復2レグ表記を生成も受理もしない。docs/research/hachu.md第8節）。
        assert_eq!(legs(canonical_jitto(sq(4, 5))), ["@@@@"]);
    }

    /// [`parse`]と[`legs`]の成り・不成の接尾辞の契約を検査する。
    #[test]
    fn promotion_suffix_attaches_to_the_final_leg_only() {
        let empty = Position::empty(Color::Black);
        let plain = Move {
            from: sq(2, 3),
            mid: None,
            to: sq(2, 4),
            promote: false,
        };
        let promoted = Move {
            promote: true,
            ..plain
        };

        assert_eq!(parse(&empty, "c4c5+"), Ok(promoted));
        assert_eq!(parse(&empty, "c4c5="), Ok(plain));
        assert_eq!(parse(&empty, "c4c5"), Ok(plain));
        assert_eq!(legs(promoted), ["c4c5+"]);
        assert_eq!(legs(plain), ["c4c5"]);

        // 2レグでは`+`が最終レグの末尾にだけ付く。
        let two_leg = Move {
            from: sq(4, 5),
            mid: Some(sq(3, 5)),
            to: sq(2, 5),
            promote: true,
        };
        let board = position(Color::Black, &[(sq(3, 5), Color::White, PieceKind::Pawn)]);
        assert_eq!(legs(two_leg), ["e6d6,", "d6c6+"]);
        assert_eq!(parse(&board, "e6d6,d6c6+"), Ok(two_leg));

        // 非最終レグへの`+`と、HaChu式の寛容判定（改行・`=`以外をすべて成り扱い）は
        // 採用しない（docs/research/hachu.md第6節。`+`・`=`・無印以外の接尾辞は拒否する）。
        for invalid in ["e6d6+,d6c6", "e6d6=,d6c6", "e6d6,d6c6++", "e6d6?"] {
            assert_eq!(
                parse(&board, invalid),
                Err(CecpError::InvalidSuffix),
                "{invalid}"
            );
        }
        assert_eq!(
            parse(&board, "e6d6q"),
            Err(CecpError::MalformedLeg { leg: 1 })
        );
    }

    /// [`parse`]の契約に従い、表記層では`@@@@`を拒否する。
    #[test]
    fn null_move_input_is_rejected_by_the_notation_layer() {
        let empty = Position::empty(Color::Black);
        assert_eq!(parse(&empty, "@@@@"), Err(CecpError::MalformedJittoInput));
        assert_eq!(
            parse(&empty, "@@@@,f6e6"),
            Err(CecpError::MalformedJittoInput)
        );
        assert_eq!(parse(&empty, "e6d6,@"), Err(CecpError::MalformedJittoInput));
        // じっとに単一レグの綴りはない（HaChuも`@@@@`で符号化する。docs/research/hachu.md第8節）。
        assert_eq!(parse(&empty, "e6e6"), Err(CecpError::InvalidJittoForm));
    }

    /// [`parse`]と[`usi::parse`]は同じ占有条件で[`Move`]の正準形へ変換する。
    #[test]
    fn intermediate_normalization_matches_the_usi_contract() {
        let from = sq(5, 5);
        let mid = sq(6, 6);
        let to = sq(7, 7);
        let direct = Move {
            from,
            mid: None,
            to,
            promote: false,
        };

        // 空升・自駒の経由升はmid: Noneへ正規化する。
        let empty = Position::empty(Color::Black);
        assert_eq!(parse(&empty, "f6g7,g7h8"), Ok(direct));
        let friendly = position(Color::Black, &[(mid, Color::Black, PieceKind::Pawn)]);
        assert_eq!(parse(&friendly, "f6g7,g7h8"), Ok(direct));
        // 相手駒の経由升はmid: Someのまま保持する。
        let enemy = position(Color::Black, &[(mid, Color::White, PieceKind::Pawn)]);
        assert_eq!(
            parse(&enemy, "f6g7,g7h8"),
            Ok(Move {
                mid: Some(mid),
                ..direct
            })
        );

        // 空升経由の往復2レグは正準じっとへ潰れる。HaChuが受理しない綴りをminaseは
        // 受理して正準化する（表記差の吸収。docs/research/hachu.md第8節）。
        assert_eq!(parse(&empty, "f6g7,g7f6"), Ok(canonical_jitto(from)));
        // 相手駒経由の往復2レグは居喰いのままで、正準じっとにならない。
        assert_eq!(
            parse(&enemy, "f6g7,g7f6"),
            Ok(Move {
                from,
                mid: Some(mid),
                to: from,
                promote: false,
            })
        );
    }
}
