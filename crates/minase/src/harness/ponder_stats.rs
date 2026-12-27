//! 保存記録の再生による先読みの集計。

use crate::harness::player::Protocol;
use crate::harness::records::{GameRecord, TurnResponse};
use crate::harness::referee::{ponder_move, validate_bestmove};
use minase_core::{Game, GameStatus};
use std::io;

/// 保存済みの応答列から再計算するエンジン別の先読み件数。
#[derive(Default, Debug, PartialEq, Eq)]
pub struct PonderCounts {
    /// 予想手を返した回数。
    pub predictions: u64,
    /// 不合法な予想手の回数。
    pub illegal_predictions: u64,
    /// 先読みの開始の条件を満たした予想手の数。
    pub starts: u64,
    /// 予想手が的中した回数。
    pub hits: u64,
    /// 指した着手の数。
    pub moves: u64,
}

/// 候補と基準に同じ審判規則を適用し、保存済みの応答列から先読みを集計する。
/// 先読みの開始の条件を満たした予想手を数え、`go ponder`の送信成否は数えない。
pub fn count_ponder_game(
    record: &GameRecord,
    mut game: Game,
    ponder: bool,
    max_ply: u32,
    counts: &mut [PonderCounts; 2],
) -> io::Result<()> {
    let mut pending = [None; 2];
    for turn in &record.turns {
        let side = game.position().side_to_move();
        let index = usize::from(turn.side != record.candidate_color);
        counts[index].predictions += u64::from(turn.ponder.is_some());
        let TurnResponse::Move { usi: text } = &turn.response else {
            continue;
        };
        counts[index].moves += 1;
        let selected = validate_bestmove(&game, text, Protocol::Usi).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "cannot replay saved move for ponder counts",
            )
        })?;
        let status = game.play(selected).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "cannot apply saved move for ponder counts",
            )
        })?;
        if matches!(status, GameStatus::Finished(_)) {
            continue;
        }
        if pending[1 - index].take() == Some(selected) && game.ply_count() < max_ply {
            counts[1 - index].hits += 1;
        }
        if let Some(text) = &turn.ponder {
            match ponder_move(&game, text) {
                Err(_) => counts[index].illegal_predictions += 1,
                Ok((predicted, true)) if ponder => {
                    counts[index].starts += 1;
                    pending[index] = Some(predicted);
                }
                Ok(_) => {}
            }
        }
        debug_assert_eq!(game.position().side_to_move(), side.opposite());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::records::{StoredColor, TerminationRecord, TurnRecord};
    use minase_core::test_util::{position, sq};
    use minase_core::{Color, PieceKind, Rules};

    fn turn(side: StoredColor, usi: Option<&str>, ponder: Option<&str>) -> TurnRecord {
        TurnRecord {
            side,
            think_time_ns: 0,
            evaluation: None,
            stop_reason: None,
            completed_time_ms: None,
            ponder: ponder.map(str::to_owned),
            response: usi.map_or(TurnResponse::Resigned, |usi| TurnResponse::Move {
                usi: usi.to_owned(),
            }),
        }
    }

    fn record(
        candidate_color: StoredColor,
        turns: Vec<TurnRecord>,
        termination: TerminationRecord,
    ) -> GameRecord {
        GameRecord {
            candidate_color,
            candidate_seed: 1,
            baseline_seed: 2,
            wall_time_ns: 0,
            candidate_cpu_time_ns: None,
            baseline_cpu_time_ns: None,
            candidate_peak_rss_bytes: None,
            baseline_peak_rss_bytes: None,
            turns,
            termination,
        }
    }

    // docs/plans/archived/ponder.mdに従い、直後の応答で対局が続く場合にだけ的中とする。
    #[test]
    fn recorded_predictions_count_as_starts_and_hits_only_when_ponder_enabled() {
        use StoredColor::{Black, White};

        let turns = [
            turn(Black, Some("7i7h"), Some("7d7e")),
            turn(White, Some("7d7e"), Some("8i8h")),
            turn(Black, Some("6i6h"), Some("8d8e")),
            turn(White, Some("8d8e"), None),
            // 後手の最初の予想手はここで現れるが、直前の予想ではない。
            turn(Black, Some("8i8h"), None),
            turn(White, Some("6d6e"), Some("5i5h")),
            turn(Black, Some("5i5h"), None),
            turn(White, None, None),
        ];
        let cutoff = record(White, turns[..4].to_vec(), TerminationRecord::Cutoff);
        let resigned = record(
            White,
            Vec::from(turns),
            TerminationRecord::Resigned { loser: White },
        );
        let reversed = GameRecord {
            candidate_color: Black,
            ..resigned.clone()
        };
        let white = PonderCounts {
            predictions: 2,
            illegal_predictions: 0,
            starts: 2,
            hits: 1,
            moves: 3,
        };
        let black = PonderCounts {
            predictions: 2,
            illegal_predictions: 0,
            starts: 2,
            hits: 2,
            moves: 4,
        };
        for (case, record, ponder, max_ply, expected) in [
            (
                "候補後手で投了",
                &resigned,
                true,
                100,
                [PonderCounts { ..white }, PonderCounts { ..black }],
            ),
            (
                "候補先手で投了",
                &reversed,
                true,
                100,
                [PonderCounts { ..black }, PonderCounts { ..white }],
            ),
            (
                "先読みなし",
                &resigned,
                false,
                100,
                [
                    PonderCounts {
                        starts: 0,
                        hits: 0,
                        ..white
                    },
                    PonderCounts {
                        starts: 0,
                        hits: 0,
                        ..black
                    },
                ],
            ),
            (
                "4手目の的中候補で打ち切り",
                &cutoff,
                true,
                4,
                [
                    PonderCounts {
                        predictions: 1,
                        starts: 1,
                        hits: 0,
                        moves: 2,
                        ..white
                    },
                    PonderCounts {
                        hits: 1,
                        moves: 2,
                        ..black
                    },
                ],
            ),
        ] {
            let mut counts = [PonderCounts::default(), PonderCounts::default()];
            count_ponder_game(record, Game::new(Rules::JCSA), ponder, max_ply, &mut counts)
                .unwrap();
            assert_eq!(counts, expected, "{case}");
        }
    }

    #[test]
    fn absent_illegal_and_terminal_predictions_do_not_count_as_starts() {
        use StoredColor::{Black, White};

        let board = position(
            Color::White,
            &[
                (sq(0, 8), Color::White, PieceKind::Pawn),
                (sq(5, 8), Color::White, PieceKind::King),
                (sq(5, 5), Color::Black, PieceKind::Rook),
                (sq(0, 0), Color::Black, PieceKind::King),
            ],
        );
        for (prediction, predictions, illegal_predictions) in [
            (None, 0, 0),
            (Some("not-a-move"), 1, 1),
            (Some("7g7d"), 1, 0),
        ] {
            let record = record(
                White,
                vec![
                    turn(White, Some("12d12e"), prediction),
                    turn(Black, None, None),
                ],
                TerminationRecord::Resigned { loser: Black },
            );
            let mut counts = [PonderCounts::default(), PonderCounts::default()];
            let game = Game::from_position(Rules::JCSA, board.clone());
            count_ponder_game(&record, game, true, 100, &mut counts).unwrap();
            assert_eq!(
                counts,
                [
                    PonderCounts {
                        predictions,
                        illegal_predictions,
                        starts: 0,
                        hits: 0,
                        moves: 1,
                    },
                    PonderCounts::default(),
                ],
                "{prediction:?}"
            );
        }
    }
}
