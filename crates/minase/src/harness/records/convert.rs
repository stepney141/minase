//! 対局結果から保存形式への変換。

use crate::harness::engine::{
    EngineEvaluation, EngineProcess, EngineResourceUsage, EngineScore, Link,
};
use crate::harness::failure::EngineFailure;
use crate::harness::game::{GameOutcome, PlayedGame};
use crate::harness::records::{
    EvaluationRecord, FailureKind, GameRecord, ScoreRecord, StoredColor, TerminationRecord,
    TurnRecord,
};
use minase_core::{Color, GameResult};
use std::num::NonZeroU64;
use std::time::{Duration, Instant};

/// 1局の集計結果と監査記録。
pub struct RecordedGame {
    /// 既存の得点計算と表示に使う終局結果。
    pub played: PlayedGame,
    /// 永続化する構造化記録。
    pub record: GameRecord,
}

/// 手番を保存形式へ変換する。
pub const fn stored_color(color: Color) -> StoredColor {
    match color {
        Color::Black => StoredColor::Black,
        Color::White => StoredColor::White,
    }
}

/// エンジン異常を保存形式へ変換する。
pub(in crate::harness) const fn stored_failure(failure: EngineFailure) -> FailureKind {
    match failure {
        EngineFailure::IllegalMove => FailureKind::IllegalMove,
        EngineFailure::Crash => FailureKind::Crash,
        EngineFailure::Timeout => FailureKind::Timeout,
        EngineFailure::TimeForfeit => FailureKind::TimeForfeit,
        EngineFailure::RejectedMove => FailureKind::RejectedMove,
    }
}

/// 保存形式の異常分類を集計用の分類へ戻す。
pub const fn failure_from_stored(reason: FailureKind) -> EngineFailure {
    match reason {
        FailureKind::IllegalMove => EngineFailure::IllegalMove,
        FailureKind::Crash => EngineFailure::Crash,
        FailureKind::Timeout => EngineFailure::Timeout,
        FailureKind::TimeForfeit => EngineFailure::TimeForfeit,
        FailureKind::RejectedMove => EngineFailure::RejectedMove,
    }
}

/// エンジン評価値へ視点を付けて保存形式へ変換する。
pub(in crate::harness) fn evaluation_record(
    evaluation: Option<EngineEvaluation>,
    perspective: Color,
) -> Option<EvaluationRecord> {
    evaluation.map(|evaluation| EvaluationRecord {
        perspective: stored_color(perspective),
        depth: evaluation.depth,
        score: match evaluation.score {
            EngineScore::Cp(value) => ScoreRecord::Cp { value },
            EngineScore::MateIn(moves) => ScoreRecord::MateIn { moves },
            EngineScore::MatedIn(moves) => ScoreRecord::MatedIn { moves },
        },
        bound: evaluation.bound,
    })
}

/// `Duration`を保存形式のナノ秒へ変換する。
pub(in crate::harness) fn duration_ns(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).expect("an engine response duration must fit in u64 ns")
}

/// 終局結果を保存形式へ変換する。
fn termination_record(game: PlayedGame) -> TerminationRecord {
    match game {
        PlayedGame::Finished {
            outcome: GameOutcome::Adjudicated(GameResult::Win { winner, reason }),
            ..
        } => TerminationRecord::AdjudicatedWin {
            winner: stored_color(winner),
            reason: format!("{reason:?}"),
        },
        PlayedGame::Finished {
            outcome: GameOutcome::Adjudicated(GameResult::Draw { reason }),
            ..
        } => TerminationRecord::AdjudicatedDraw {
            reason: format!("{reason:?}"),
        },
        PlayedGame::Finished {
            outcome: GameOutcome::Forfeit { winner, reason },
            ..
        } => TerminationRecord::Forfeit {
            loser: stored_color(winner.opposite()),
            reason: stored_failure(reason),
        },
        PlayedGame::Finished {
            outcome: GameOutcome::Resigned { winner },
            ..
        } => TerminationRecord::Resigned {
            loser: stored_color(winner.opposite()),
        },
        PlayedGame::Cutoff { .. } => TerminationRecord::Cutoff,
    }
}

/// 1局の終局結果と収集済み着手をまとめる。
/// `wall_time_ns`は起動前の`started`からの実時間であり、`Link`が返す時刻では測らない。
#[expect(
    clippy::too_many_arguments,
    reason = "終局結果と着手列を所有し、資源使用量を読むための両エンジンの借用とは分けて受け取る"
)]
pub(in crate::harness) fn recorded_game<L: Link>(
    played: PlayedGame,
    candidate_color: Color,
    candidate_seed: NonZeroU64,
    baseline_seed: NonZeroU64,
    turns: Vec<TurnRecord>,
    started: Instant,
    mut candidate_process: Option<&mut EngineProcess<L>>,
    mut baseline_process: Option<&mut EngineProcess<L>>,
) -> RecordedGame {
    // 両方の先読みの停止処理を済ませてから、両方の資源使用量を読む。
    // 片方ずつ止めて読むと、先に読んだ値だけがもう片方の停止処理より前の値になる。
    if let Some(process) = candidate_process.as_mut() {
        process.stop_ponder();
    }
    if let Some(process) = baseline_process.as_mut() {
        process.stop_ponder();
    }
    let candidate_usage = candidate_process.map_or_else(EngineResourceUsage::default, |process| {
        process.resource_usage()
    });
    let baseline_usage = baseline_process.map_or_else(EngineResourceUsage::default, |process| {
        process.resource_usage()
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "先読みの停止処理までを対局の所要時間に含める"
    )]
    let elapsed = started.elapsed();
    RecordedGame {
        played,
        record: GameRecord {
            candidate_color: stored_color(candidate_color),
            candidate_seed: candidate_seed.get(),
            baseline_seed: baseline_seed.get(),
            wall_time_ns: duration_ns(elapsed),
            candidate_cpu_time_ns: candidate_usage.cpu_time_ns,
            baseline_cpu_time_ns: baseline_usage.cpu_time_ns,
            candidate_peak_rss_bytes: candidate_usage.peak_rss_bytes,
            baseline_peak_rss_bytes: baseline_usage.peak_rss_bytes,
            turns,
            termination: termination_record(played),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::engine::ThinkRequest;
    use crate::harness::engine::test_support::{ScriptStep, ScriptedLink};
    use crate::harness::player::Protocol;
    use minase_core::{Game, Rules};
    use std::cell::{Cell, RefCell};

    struct ObservedLink<'a>(&'a RefCell<ScriptedLink>);

    impl Link for ObservedLink<'_> {
        fn send(&mut self, line: &str) -> Result<(), EngineFailure> {
            self.0.borrow_mut().send(line)
        }

        fn receive(&self, timeout: Duration) -> Result<String, EngineFailure> {
            self.0.borrow().receive(timeout)
        }

        fn now(&self) -> Instant {
            self.0.borrow().now()
        }

        fn resource_usage(&self) -> EngineResourceUsage {
            self.0.borrow().resource_usage()
        }
    }

    struct StoppingLink<'a> {
        script: &'a mut ScriptedLink,
        consumed_stops: &'a Cell<u8>,
    }

    impl Link for StoppingLink<'_> {
        fn send(&mut self, line: &str) -> Result<(), EngineFailure> {
            self.script.send(line)
        }

        fn receive(&self, timeout: Duration) -> Result<String, EngineFailure> {
            let line = self.script.receive(timeout)?;
            if line == "bestmove stopped" {
                self.consumed_stops.set(self.consumed_stops.get() + 1);
            }
            Ok(line)
        }

        fn now(&self) -> Instant {
            self.script.now()
        }

        fn resource_usage(&self) -> EngineResourceUsage {
            if self.consumed_stops.get() == 2 {
                self.script.resource_usage()
            } else {
                EngineResourceUsage {
                    cpu_time_ns: Some(1),
                    peak_rss_bytes: Some(512),
                }
            }
        }
    }

    fn pondering_script(cpu_time_ns: u64, peak_rss_bytes: u64) -> ScriptedLink {
        ScriptedLink::new(
            [
                ScriptStep::new("position startpos moves 7i7h"),
                ScriptStep::new("go ponder depth 1"),
                ScriptStep::new("stop")
                    .reply(Duration::ZERO, "info depth 1 score cp 0")
                    .reply(Duration::from_millis(20), "bestmove stopped")
                    .reply(Duration::from_millis(20), "# after bestmove"),
            ],
            EngineResourceUsage {
                cpu_time_ns: Some(cpu_time_ns),
                peak_rss_bytes: Some(peak_rss_bytes),
            },
        )
    }

    #[test]
    fn record_reads_resources_only_after_both_ponder_responses() {
        let consumed_stops = Cell::new(0);
        let mut candidate_script = pondering_script(17, 1024);
        let mut baseline_script = pondering_script(31, 2048);
        let connect = |script| {
            EngineProcess::connected(
                StoppingLink {
                    script,
                    consumed_stops: &consumed_stops,
                },
                Protocol::Usi,
                Duration::from_millis(100),
            )
        };
        let mut candidate = connect(&mut candidate_script);
        let mut baseline = connect(&mut baseline_script);
        let game = Game::new(Rules::JCSA);
        let request = ThinkRequest {
            go_text: "depth 1".to_owned(),
            own_cs: 0,
            opponent_cs: 0,
        };
        for process in [&mut candidate, &mut baseline] {
            process.start_ponder(&game, &[], Some("7i7h"), &request);
        }
        let recorded = recorded_game(
            PlayedGame::Cutoff { plies: 0 },
            Color::Black,
            NonZeroU64::new(1).unwrap(),
            NonZeroU64::new(2).unwrap(),
            Vec::new(),
            crate::test_util::instant_anchor(),
            Some(&mut candidate),
            Some(&mut baseline),
        );
        assert_eq!(recorded.record.candidate_cpu_time_ns, Some(17));
        assert_eq!(recorded.record.baseline_cpu_time_ns, Some(31));
        assert_eq!(recorded.record.candidate_peak_rss_bytes, Some(1024));
        assert_eq!(recorded.record.baseline_peak_rss_bytes, Some(2048));

        drop((candidate, baseline));
        for script in [&candidate_script, &baseline_script] {
            assert_eq!(script.receive(Duration::ZERO).unwrap(), "# after bestmove");
        }
    }

    #[test]
    fn unanswered_ponder_stop_does_not_change_the_recorded_result() {
        let timeout = Duration::from_millis(100);
        let script = RefCell::new(ScriptedLink::new(
            [
                ScriptStep::new("position startpos moves 7i7h"),
                ScriptStep::new("go ponder depth 1"),
                ScriptStep::new("stop").reply(Duration::ZERO, "info depth 1 score cp 0"),
            ],
            EngineResourceUsage::default(),
        ));
        let mut candidate = EngineProcess::connected(ObservedLink(&script), Protocol::Usi, timeout);
        candidate.start_ponder(
            &Game::new(Rules::JCSA),
            &[],
            Some("7i7h"),
            &ThinkRequest {
                go_text: "depth 1".to_owned(),
                own_cs: 0,
                opponent_cs: 0,
            },
        );
        let recorded = recorded_game(
            PlayedGame::Cutoff { plies: 0 },
            Color::Black,
            NonZeroU64::new(1).unwrap(),
            NonZeroU64::new(2).unwrap(),
            Vec::new(),
            crate::test_util::instant_anchor(),
            Some(&mut candidate),
            None,
        );
        assert_eq!(recorded.record.termination, TerminationRecord::Cutoff);
        assert_eq!(
            script.borrow().sent().last().map(String::as_str),
            Some("stop")
        );
        assert_eq!(script.borrow().elapsed(), timeout);
    }
}
