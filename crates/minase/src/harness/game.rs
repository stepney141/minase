//! 1局の進行と終局結果。

use crate::harness::clock::GameClocks;
use crate::harness::engine::{
    EngineProcess, EngineResponse, InitializationError, Link, ProcessLink, ThinkResult,
};
use crate::harness::failure::EngineFailure;
use crate::harness::limit::SearchLimit;
use crate::harness::player::PlayerConfig;
use crate::harness::records::convert::{
    RecordedGame, duration_ns, evaluation_record, recorded_game, stored_color, stored_failure,
};
use crate::harness::records::{TurnRecord, TurnResponse};
use crate::harness::referee::validate_bestmove;
use crate::harness::{EngineSide, MatchEngineError};
use minase_core::notation::usi;
use minase_core::{Color, Game, GameResult, GameStatus, Move, MoveGenerator};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// 審判裁定またはエンジン反則による終局結果。
#[derive(Clone, Copy)]
pub enum GameOutcome {
    /// 審判層の裁定による終局。
    Adjudicated(GameResult),
    /// エンジンの反則による負け。
    Forfeit {
        /// 反則をしなかった側。
        winner: Color,
        /// 反則の分類。
        reason: EngineFailure,
    },
    /// エンジンの投了による勝敗。
    Resigned {
        /// 投了しなかった側。
        winner: Color,
    },
}

/// 1局の完走または手数上限による打ち切り。
#[derive(Clone, Copy)]
pub enum PlayedGame {
    /// 終局した1局。
    Finished {
        /// 終了時点の手数。
        plies: u32,
        /// 終局結果。
        outcome: GameOutcome,
    },
    /// 手数上限による打ち切り。
    Cutoff {
        /// 打ち切り時点の手数。
        plies: u32,
    },
}

fn forfeit(plies: u32, loser: Color, reason: EngineFailure) -> PlayedGame {
    PlayedGame::Finished {
        plies,
        outcome: GameOutcome::Forfeit {
            winner: loser.opposite(),
            reason,
        },
    }
}

/// 1局を審判層の[`Game`]で進行する。
///
/// 開始手順を含む手数が`max_ply`へ達したら打ち切る。
/// 対局を進める場合は両エンジンを局ごとに起動し直し、置換表などの状態を局間で持ち越さない。
/// 起動や通信の失敗はその側の反則負けとし、停止要求を検出した場合は`None`を返す。
/// ネットの報告形式の誤りと不一致は、反則負けにせず原因と側を保持して返す。
/// 理由は`docs/adr/compare-commits-as-separate-engine-processes-and-pin-networks-by-checksum.md`にある。
#[expect(
    clippy::too_many_arguments,
    reason = "公開APIで開始局面と着手履歴、両エンジンの設定と種、対局の停止条件を個別に指定する"
)]
pub fn play_game(
    game: Game,
    usi_history: Vec<String>,
    move_history: Vec<Move>,
    max_ply: u32,
    player_a_color: Color,
    player_a: &PlayerConfig,
    player_a_seed: NonZeroU64,
    player_b: &PlayerConfig,
    player_b_seed: NonZeroU64,
    timeout: Duration,
    ponder: bool,
    stop: &AtomicBool,
) -> Result<Option<RecordedGame>, MatchEngineError> {
    #[expect(clippy::disallowed_methods, reason = "対局記録の所要時間の起点を取る")]
    let started = Instant::now();
    if game.ply_count() >= max_ply {
        return Ok(Some(recorded_game::<ProcessLink>(
            PlayedGame::Cutoff {
                plies: game.ply_count(),
            },
            player_a_color,
            player_a_seed,
            player_b_seed,
            Vec::new(),
            started,
            None,
            None,
        )));
    }
    let mut player_a_process = match EngineProcess::start(player_a, player_a_seed.get(), timeout) {
        Ok(process) => process,
        Err(InitializationError::Network(source)) => {
            return Err(MatchEngineError {
                side: EngineSide::Candidate,
                source: source.into(),
            });
        }
        Err(InitializationError::UndeclaredCecpOption(name)) => {
            return Err(MatchEngineError {
                side: EngineSide::Candidate,
                source: crate::harness::MatchInitializationError::UndeclaredCecpOption(name),
            });
        }
        Err(InitializationError::Failure(reason)) => {
            return Ok(Some(recorded_game::<ProcessLink>(
                forfeit(game.ply_count(), player_a_color, reason),
                player_a_color,
                player_a_seed,
                player_b_seed,
                Vec::new(),
                started,
                None,
                None,
            )));
        }
    };
    let mut player_b_process = match EngineProcess::start(player_b, player_b_seed.get(), timeout) {
        Ok(process) => process,
        Err(InitializationError::Network(source)) => {
            return Err(MatchEngineError {
                side: EngineSide::Baseline,
                source: source.into(),
            });
        }
        Err(InitializationError::UndeclaredCecpOption(name)) => {
            return Err(MatchEngineError {
                side: EngineSide::Baseline,
                source: crate::harness::MatchInitializationError::UndeclaredCecpOption(name),
            });
        }
        Err(InitializationError::Failure(reason)) => {
            return Ok(Some(recorded_game(
                forfeit(game.ply_count(), player_a_color.opposite(), reason),
                player_a_color,
                player_a_seed,
                player_b_seed,
                Vec::new(),
                started,
                Some(&mut player_a_process),
                None,
            )));
        }
    };
    Ok(play_started_game(
        game,
        usi_history,
        move_history,
        max_ply,
        player_a_color,
        player_a.limit,
        player_a_seed,
        &mut player_a_process,
        player_b.limit,
        player_b_seed,
        &mut player_b_process,
        ponder,
        stop,
        started,
    ))
}

/// 初期化済みの両エンジンで対局を進める。`started`はエンジンの起動前に取った実時刻。
/// `play_game`の入口で取った値を記録まで渡す。ここで取り直すと、起動にかかった時間が`wall_time_ns`に入らない。
#[expect(
    clippy::too_many_arguments,
    reason = "起動済みの両エンジンを個別に可変借用し、探索制限と起動前の時刻を対局記録へ渡す"
)]
pub(super) fn play_started_game<L: Link>(
    mut game: Game,
    mut usi_history: Vec<String>,
    mut move_history: Vec<Move>,
    max_ply: u32,
    player_a_color: Color,
    player_a_limit: SearchLimit,
    player_a_seed: NonZeroU64,
    player_a_process: &mut EngineProcess<L>,
    player_b_limit: SearchLimit,
    player_b_seed: NonZeroU64,
    player_b_process: &mut EngineProcess<L>,
    ponder: bool,
    stop: &AtomicBool,
    started: Instant,
) -> Option<RecordedGame> {
    let mut turns = Vec::new();
    let mut clocks = GameClocks::new(player_a_color, player_a_limit, player_b_limit);

    loop {
        if stop.load(Ordering::Acquire) {
            return None;
        }
        if game.ply_count() >= max_ply {
            return Some(recorded_game(
                PlayedGame::Cutoff {
                    plies: game.ply_count(),
                },
                player_a_color,
                player_a_seed,
                player_b_seed,
                turns,
                started,
                Some(player_a_process),
                Some(player_b_process),
            ));
        }

        let side_to_move = game.position().side_to_move();
        let (process, limit) = if side_to_move == player_a_color {
            (&mut *player_a_process, player_a_limit)
        } else {
            (&mut *player_b_process, player_b_limit)
        };
        let ThinkResult {
            response,
            elapsed,
            evaluation,
            stop_reason,
            completed_time_ms,
            ponder: prediction,
        } = match process.bestmove(&usi_history, &move_history, &clocks, side_to_move, limit) {
            Ok(response) => response,
            Err(reason) => {
                return Some(recorded_game(
                    forfeit(game.ply_count(), side_to_move, reason),
                    player_a_color,
                    player_a_seed,
                    player_b_seed,
                    turns,
                    started,
                    Some(player_a_process),
                    Some(player_b_process),
                ));
            }
        };
        if stop.load(Ordering::Acquire) {
            return None;
        }
        if let Err(reason) = clocks.update(side_to_move, limit, elapsed) {
            turns.push(TurnRecord {
                side: stored_color(side_to_move),
                think_time_ns: duration_ns(elapsed),
                evaluation: evaluation_record(evaluation, side_to_move),
                stop_reason,
                completed_time_ms,
                ponder: prediction.clone(),
                response: TurnResponse::Failure {
                    reason: stored_failure(reason),
                },
            });
            return Some(recorded_game(
                forfeit(game.ply_count(), side_to_move, reason),
                player_a_color,
                player_a_seed,
                player_b_seed,
                turns,
                started,
                Some(player_a_process),
                Some(player_b_process),
            ));
        }
        let EngineResponse::Move(response) = response else {
            turns.push(TurnRecord {
                side: stored_color(side_to_move),
                think_time_ns: duration_ns(elapsed),
                evaluation: evaluation_record(evaluation, side_to_move),
                stop_reason,
                completed_time_ms,
                ponder: prediction.clone(),
                response: TurnResponse::Resigned,
            });
            return Some(recorded_game(
                PlayedGame::Finished {
                    plies: game.ply_count(),
                    outcome: GameOutcome::Resigned {
                        winner: side_to_move.opposite(),
                    },
                },
                player_a_color,
                player_a_seed,
                player_b_seed,
                turns,
                started,
                Some(player_a_process),
                Some(player_b_process),
            ));
        };
        let selected = match validate_bestmove(&game, &response, process.protocol) {
            Ok(selected) => selected,
            Err(reason) => {
                turns.push(TurnRecord {
                    side: stored_color(side_to_move),
                    think_time_ns: duration_ns(elapsed),
                    evaluation: evaluation_record(evaluation, side_to_move),
                    stop_reason,
                    completed_time_ms,
                    ponder: prediction.clone(),
                    response: TurnResponse::Failure {
                        reason: stored_failure(reason),
                    },
                });
                return Some(recorded_game(
                    forfeit(game.ply_count(), side_to_move, reason),
                    player_a_color,
                    player_a_seed,
                    player_b_seed,
                    turns,
                    started,
                    Some(player_a_process),
                    Some(player_b_process),
                ));
            }
        };
        let canonical = usi::text(
            game.position(),
            selected,
            &MoveGenerator::new(game.rules().moves),
        )
        .expect("a move validated against legal_moves must be renderable");
        turns.push(TurnRecord {
            side: stored_color(side_to_move),
            think_time_ns: duration_ns(elapsed),
            evaluation: evaluation_record(evaluation, side_to_move),
            stop_reason,
            completed_time_ms,
            ponder: prediction.clone(),
            response: TurnResponse::Move {
                usi: canonical.clone(),
            },
        });
        usi_history.push(canonical);
        move_history.push(selected);
        let status = game
            .play(selected)
            .expect("a move validated against legal_moves must be accepted");
        if let GameStatus::Finished(result) = status {
            return Some(recorded_game(
                PlayedGame::Finished {
                    plies: game.ply_count(),
                    outcome: GameOutcome::Adjudicated(result),
                },
                player_a_color,
                player_a_seed,
                player_b_seed,
                turns,
                started,
                Some(player_a_process),
                Some(player_b_process),
            ));
        }
        if ponder {
            process.start_ponder(
                &game,
                &usi_history,
                prediction.as_deref(),
                &clocks.think_request(side_to_move, limit),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::engine::EngineResourceUsage;
    use crate::harness::engine::test_support::{ScriptStep, ScriptedLink};
    use crate::harness::limit::parse_search_limit;
    use crate::harness::player::Protocol;
    use crate::harness::records::{FailureKind, StoredColor, TerminationRecord};
    use minase_core::Rules;

    fn assert_resources_in_record(
        max_ply: u32,
        limit: &str,
        go: ScriptStep,
        termination: TerminationRecord,
    ) {
        let mut candidate = EngineProcess::connected(
            ScriptedLink::new(
                [ScriptStep::new("position startpos"), go],
                EngineResourceUsage {
                    cpu_time_ns: Some(13),
                    peak_rss_bytes: Some(1024),
                },
            ),
            Protocol::Usi,
            Duration::from_millis(300),
        );
        let mut baseline = EngineProcess::connected(
            ScriptedLink::new(
                [],
                EngineResourceUsage {
                    cpu_time_ns: Some(29),
                    peak_rss_bytes: Some(2048),
                },
            ),
            Protocol::Usi,
            Duration::from_millis(300),
        );
        let limit = parse_search_limit(limit).unwrap();
        let recorded = play_started_game(
            Game::new(Rules::JCSA),
            Vec::new(),
            Vec::new(),
            max_ply,
            Color::Black,
            limit,
            NonZeroU64::new(1).unwrap(),
            &mut candidate,
            limit,
            NonZeroU64::new(2).unwrap(),
            &mut baseline,
            false,
            &AtomicBool::new(false),
            crate::test_util::instant_anchor(),
        )
        .unwrap();
        assert_eq!(recorded.record.termination, termination);
        assert_eq!(recorded.record.candidate_cpu_time_ns, Some(13));
        assert_eq!(recorded.record.baseline_cpu_time_ns, Some(29));
        assert_eq!(recorded.record.candidate_peak_rss_bytes, Some(1024));
        assert_eq!(recorded.record.baseline_peak_rss_bytes, Some(2048));
    }

    #[test]
    fn cutoff_records_both_engine_resources() {
        assert_resources_in_record(
            1,
            "depth=1",
            ScriptStep::new("go depth 1").reply(Duration::ZERO, "bestmove 7i7h"),
            TerminationRecord::Cutoff,
        );
    }

    #[test]
    fn illegal_move_records_both_engine_resources() {
        assert_resources_in_record(
            100,
            "depth=1",
            ScriptStep::new("go depth 1").reply(Duration::ZERO, "bestmove bad-move"),
            TerminationRecord::Forfeit {
                loser: StoredColor::Black,
                reason: FailureKind::IllegalMove,
            },
        );
    }

    #[test]
    fn missing_response_records_both_engine_resources() {
        assert_resources_in_record(
            100,
            "depth=1",
            ScriptStep::new("go depth 1"),
            TerminationRecord::Forfeit {
                loser: StoredColor::Black,
                reason: FailureKind::Timeout,
            },
        );
    }

    #[test]
    fn time_forfeit_records_both_engine_resources() {
        assert_resources_in_record(
            100,
            "movetime=10,timemargin=0",
            ScriptStep::new("go movetime 10").reply(Duration::from_millis(25), "bestmove 7i7h"),
            TerminationRecord::Forfeit {
                loser: StoredColor::Black,
                reason: FailureKind::TimeForfeit,
            },
        );
    }
}
