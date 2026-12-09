//! 実戦開始局面の読み込みとランダム序盤の生成。
//!
//! 開始局面一覧の行形式は書き手の[`crate::lishogi_import`]に定める。
//! [`read_openings`]はUTF-8の全行を空白区切りで読み、空行やコメントを読み飛ばさない。
//! 0行のファイルもエラーとし、拡張SFENの復元にはlishogiの移動規則を使う。

use minase::datagen::data_error;
use minase_core::{Color, Game, Position, Rules};
use std::io::{self, BufRead, BufReader};

/// 開始局面を特定する元棋譜の手数。
pub(super) struct GameOrigin {
    pub(super) ply: u32,
}

/// 実戦開始の局面と、元棋譜での位置。
pub(super) struct Opening {
    pub(super) origin: GameOrigin,
    position: Position,
}

/// 開始局面一覧または生成引数の不整合。
#[derive(Debug)]
pub(super) enum OpeningError {
    RandomMoves,
    MissingGames,
    Empty,
    Line {
        line: usize,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    InvalidFields,
    InvalidPosition,
}

impl std::fmt::Display for OpeningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RandomMoves => f.write_str("--openings requires --random-moves 0"),
            Self::MissingGames => f.write_str("--games is required without --openings"),
            Self::Empty => f.write_str("opening list is empty"),
            Self::Line { line, source } => write!(f, "opening line {line}: {source}"),
            Self::InvalidFields => {
                f.write_str("expected <id> <ply> <extended SFEN>, with matching move number")
            }
            Self::InvalidPosition => {
                f.write_str("opening must have both royals, legal moves, and no deferred promotion")
            }
        }
    }
}

impl std::error::Error for OpeningError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Line { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

/// 与えたバイト列から一覧を読み、同じ内容のチェックサムを呼び出し側で保存できるようにする。
pub(super) fn read_openings(bytes: &[u8]) -> io::Result<Vec<Opening>> {
    read_openings_from(BufReader::new(bytes))
}

fn read_openings_from(reader: impl BufRead) -> io::Result<Vec<Opening>> {
    use minase_core::notation::sfen::parse_extended_sfen;
    let mut openings = Vec::new();
    for (index, line) in reader.lines().enumerate() {
        let parse = || -> Result<Opening, Box<dyn std::error::Error + Send + Sync>> {
            let line = line?;
            let mut fields = line.split_whitespace();
            let _id = fields.next().ok_or(OpeningError::InvalidFields)?;
            let ply: u32 = fields.next().ok_or(OpeningError::InvalidFields)?.parse()?;
            let sfen = fields.collect::<Vec<_>>().join(" ");
            let setup = parse_extended_sfen(&sfen, Rules::LISHOGI.moves)?;
            if ply >= u32::from(u16::MAX) || setup.next_move_number() != ply + 1 {
                return Err(OpeningError::InvalidFields.into());
            }
            let (mut position, lion, _) = setup.into_parts();
            position.set_lion_capture(lion)?;
            let game = Game::from_position(Rules::LISHOGI, position.clone());
            if !position.promotion_deferred().is_empty()
                || game.legal_moves().is_empty()
                || position.royal_pieces(Color::Black).is_empty()
                || position.royal_pieces(Color::White).is_empty()
            {
                return Err(OpeningError::InvalidPosition.into());
            }
            u32::try_from(index + 1)?;
            Ok(Opening {
                origin: GameOrigin { ply },
                position,
            })
        };
        openings.push(parse().map_err(|source| {
            data_error(OpeningError::Line {
                line: index + 1,
                source,
            })
        })?);
    }
    if openings.is_empty() {
        return Err(data_error(OpeningError::Empty));
    }
    Ok(openings)
}

impl Opening {
    /// 一覧の局面を基点に、対局履歴を持たない開始状態を作る。
    pub(super) fn starting_game(&self, rules: Rules) -> Game {
        Game::from_position(rules, self.position.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_openings_rejects_fields_move_number_deferred_missing_royal_and_empty() {
        use minase_core::{
            Color::{Black, White},
            PieceCode,
            PieceKind::{King, Pawn},
            PositionBuilder,
            notation::sfen::{SetupPosition, SfenError, to_extended_sfen},
            test_util::{position, sq},
        };
        let start = position(
            Black,
            &[
                (sq(0, 0), Black, King),
                (sq(11, 11), White, King),
                (sq(4, 9), Black, Pawn),
            ],
        );
        let setup = SetupPosition::new(start, None, 61).unwrap();
        for text in [
            "source\n".to_owned(),
            format!("source 59 {}\n", to_extended_sfen(&setup)),
        ] {
            let error = read_openings(text.as_bytes()).err().unwrap();
            let Some(OpeningError::Line { line: 1, source }) =
                error.get_ref().unwrap().downcast_ref::<OpeningError>()
            else {
                panic!("expected line error")
            };
            assert!(matches!(
                source.downcast_ref::<OpeningError>(),
                Some(OpeningError::InvalidFields)
            ));
        }
        let mut builder = PositionBuilder::new(Black);
        for (square, color, kind) in [
            (sq(0, 0), Black, King),
            (sq(11, 11), White, King),
            (sq(4, 9), Black, Pawn),
        ] {
            builder
                .put(square, PieceCode::new(color, kind).unwrap())
                .unwrap();
        }
        builder.mark_promotion_deferred(sq(4, 9)).unwrap();
        let setup = SetupPosition::new(builder.finish().unwrap(), None, 61).unwrap();
        let text = format!("source 60 {}\n", to_extended_sfen(&setup));
        let error = read_openings(text.as_bytes()).err().unwrap();
        let Some(OpeningError::Line { line: 1, source }) =
            error.get_ref().unwrap().downcast_ref::<OpeningError>()
        else {
            panic!("expected line error")
        };
        assert_eq!(
            source.downcast_ref::<SfenError>(),
            Some(&SfenError::PromotionDeferredRequiresRule)
        );
        for pieces in [
            vec![(sq(0, 0), Black, King)],
            vec![(sq(11, 11), White, King)],
        ] {
            let setup = SetupPosition::new(position(Black, &pieces), None, 61).unwrap();
            let text = format!("source 60 {}\n", to_extended_sfen(&setup));
            let error = read_openings(text.as_bytes()).err().unwrap();
            let Some(OpeningError::Line { line: 1, source }) =
                error.get_ref().unwrap().downcast_ref::<OpeningError>()
            else {
                panic!("expected line error")
            };
            assert!(matches!(
                source.downcast_ref::<OpeningError>(),
                Some(OpeningError::InvalidPosition)
            ));
        }
        let error = read_openings(b"").err().unwrap();
        assert!(matches!(
            error.get_ref().unwrap().downcast_ref::<OpeningError>(),
            Some(OpeningError::Empty)
        ));
    }

    use crate::selfplay_gen::{
        play::{PlaySettings, play_game_from_opening},
        test_support::{fixed_network, test_table},
    };

    // 一覧の局面と手数を保存し、最初の探索には価値なし・最善手の印を付ける。
    #[test]
    fn human_opening_is_exact_and_records_start_after_its_original_ply() {
        use minase_core::notation::{
            sfen::{SetupPosition, to_extended_sfen},
            usi,
        };
        let input: serde_json::Value =
            include_str!("../../../../tests/fixtures/lishogi_import_cases.ndjson")
                .lines()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                .find(|game| game["id"] == "opening-prefix-2u7dwJf9")
                .unwrap();
        let mut original = Game::new(Rules::LISHOGI);
        for text in input["moves"].as_str().unwrap().split_whitespace().take(60) {
            original
                .play(usi::parse(original.position(), text).unwrap())
                .unwrap();
        }
        let setup = SetupPosition::new(
            original.position().clone(),
            original.position().lion_capture_square(),
            61,
        )
        .unwrap();
        let text = format!("source 60 {}\n", to_extended_sfen(&setup));
        let openings = read_openings(text.as_bytes()).unwrap();
        let start = openings[0].starting_game(Rules::LISHOGI);
        assert_eq!(start.position(), original.position());
        assert_eq!(start.ply_count(), 0);
        assert_eq!(openings[0].origin.ply, 60);

        use minase_core::{
            Color::{Black, White},
            PieceKind::{GoldGeneral, King, Pawn},
            test_util::{position, sq},
        };
        // 金将2枚対歩兵1枚。すぐに王駒を取れないので、3度の同方向の評価で裁定する。
        let board = position(
            Black,
            &[
                (sq(0, 0), Black, King),
                (sq(11, 11), White, King),
                (sq(2, 2), Black, GoldGeneral),
                (sq(3, 2), Black, GoldGeneral),
                (sq(10, 9), White, Pawn),
            ],
        );
        let setup = SetupPosition::new(board.clone(), None, 61).unwrap();
        let text = format!("short 60 {}\n", to_extended_sfen(&setup));
        let openings = read_openings(text.as_bytes()).unwrap();
        let completed = play_game_from_opening(
            &fixed_network(),
            Rules::LISHOGI,
            1,
            PlaySettings {
                base_seed: 42,
                nodes: 400,
                sparse_search: None,
                random_moves: 0,
                max_ply: 63,
                policy: super::super::play::GenerationPolicy {
                    adjudication_score: 1,
                    adjudication_plies: 3,
                    ..super::super::play::GenerationPolicy::default()
                },
            },
            &mut test_table(),
            Some(&openings[0]),
        )
        .unwrap();
        assert_eq!(completed.stats.discarded_games, 0);
        assert_eq!(completed.stats.planned_injections, 0);
        use minase::training::records::{Exclusion, Origin, Policy, Value};
        let decoded =
            crate::selfplay_gen::test_support::round_trip(completed.record.as_ref().unwrap());
        let record = decoded.record();
        assert_eq!(record.start_position(), &board);
        assert_eq!(record.start_ply(), 60);
        assert_eq!(record.origin(), Origin::HumanOpeningSelfplay);
        assert_eq!(record.entries()[0].value(), Value::None);
        assert_eq!(record.entries()[0].policy(), &Policy::PlayedMove);
        assert_eq!(record.entries()[0].exclusion(), Exclusion::None);
        assert_eq!(record.entries().len(), 3);
        let first_labeled = &record.entries()[1];
        assert!(matches!(first_labeled.value(), Value::AlphaBeta(_)));
        assert_eq!(first_labeled.policy(), &Policy::PlayedMove);
        assert!(first_labeled.played_move().is_some());
        let last = &record.entries()[2];
        assert_eq!(last.value(), Value::None);
        assert_eq!(last.policy(), &Policy::None);
        assert_eq!(last.played_move(), None);
    }
}
