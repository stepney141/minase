//! 逐次統計の取り込みと対局測定の集計表示。

use super::storage::ManifestMode;
use crate::match_runner::scheduler::continue_after_decision;
use minase::harness::{CompletedPair, FailureCounts};
use minase::stats::{GsprtDecision, estimate_elo, gsprt_decision, gsprt_llr_with_hypotheses};
use std::{io::Write, sync::atomic::AtomicBool, time::Duration};

impl ManifestMode {
    fn llr(&self, results: &[u64; 5]) -> f64 {
        match self {
            Self::Gsprt { hypotheses, .. } => gsprt_llr_with_hypotheses(results, *hypotheses),
            Self::Elo => 0.0,
        }
    }

    fn decision(&self, llr: f64) -> GsprtDecision {
        match self {
            Self::Gsprt { alpha, beta, .. } => gsprt_decision(llr, *alpha, *beta),
            Self::Elo => GsprtDecision::Continue,
        }
    }
}

/// GSPRTの判定を表示文字列へ変換する。
const fn decision_text(decision: GsprtDecision) -> &'static str {
    match decision {
        GsprtDecision::AcceptH0 => "H0",
        GsprtDecision::Continue => "pending",
        GsprtDecision::AcceptH1 => "H1",
    }
}

/// 無限大を含むEloを表示する。
fn elo_text(elo: f64) -> String {
    if elo == f64::INFINITY {
        "+inf".to_owned()
    } else if elo == f64::NEG_INFINITY {
        "-inf".to_owned()
    } else {
        format!("{elo:.6}")
    }
}

/// 異常理由別の件数を表示する。
fn print_failure_summary(failures: FailureCounts) {
    println!(
        "engine_failures: illegal_moves={} crashes={} timeouts={} time_forfeits={} rejected_moves={}",
        failures.illegal_moves,
        failures.crashes,
        failures.timeouts,
        failures.time_forfeits,
        failures.rejected_moves
    );
}

/// GSPRTの最終集計を表示する。
pub(super) fn print_gsprt_summary(
    results: &[u64; 5],
    discarded_pairs: u64,
    failures: FailureCounts,
    decision: GsprtDecision,
    mode: &ManifestMode,
    elapsed: Duration,
) {
    println!(
        "summary: mode=gsprt pairs={} valid_pairs={} discarded_pairs={discarded_pairs}",
        results.iter().sum::<u64>() + discarded_pairs,
        results.iter().sum::<u64>()
    );
    println!("pentanomial: {results:?}");
    println!("llr: {:.10}", mode.llr(results));
    println!("decision: {}", decision_text(decision));
    print_failure_summary(failures);
    println!("elapsed: {:.6} s", elapsed.as_secs_f64());
}

/// 固定局数Eloの最終集計を表示する。
pub(super) fn print_elo_summary(
    results: &[u64; 5],
    discarded_pairs: u64,
    failures: FailureCounts,
    elapsed: Duration,
) {
    println!(
        "summary: mode=elo pairs={} valid_pairs={} discarded_pairs={discarded_pairs}",
        results.iter().sum::<u64>() + discarded_pairs,
        results.iter().sum::<u64>()
    );
    println!("pentanomial: {results:?}");
    if results.iter().sum::<u64>() == 0 {
        println!("elo: unavailable ci95=unavailable");
    } else {
        let estimate = estimate_elo(results);
        println!(
            "elo: estimate={} ci95=[{}, {}]",
            elo_text(estimate.elo),
            elo_text(estimate.lower),
            elo_text(estimate.upper)
        );
    }
    print_failure_summary(failures);
    println!("elapsed: {:.6} s", elapsed.as_secs_f64());
}

/// 1ペアを番号順の統計へ取り込み、逐次検定を継続するかを返す。
#[expect(
    clippy::too_many_arguments,
    reason = "ペアの採否を反映する各集計先と逐次検定の判定を、呼び出し側の状態から個別に借りる"
)]
pub(super) fn integrate_pair_statistics(
    pair: CompletedPair,
    results: &mut [u64; 5],
    valid_pairs: &mut u64,
    discarded_pairs: &mut u64,
    failures: &mut FailureCounts,
    decision: &mut GsprtDecision,
    mode: &ManifestMode,
    stop: &AtomicBool,
    statistics: &mut dyn Write,
) -> bool {
    print!("{}", pair.output);
    failures.add(pair.result.failures);
    match pair.result.category {
        Some(category) => {
            results[category] += 1;
            *valid_pairs += 1;
            if matches!(mode, ManifestMode::Gsprt { .. }) {
                let llr = mode.llr(results);
                *decision = mode.decision(llr);
                writeln!(
                    statistics,
                    "statistics: valid_pairs={valid_pairs} pentanomial={results:?} llr={llr:.10} decision={}",
                    decision_text(*decision)
                )
                .unwrap_or_else(|error| panic!("failed printing to stdout: {error}"));
            }
        }
        None => *discarded_pairs += 1,
    }
    continue_after_decision(matches!(mode, ManifestMode::Gsprt { .. }), *decision, stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase::stats::GsprtHypotheses;

    #[test]
    fn recorded_gsprt_hypotheses_and_error_rates_control_statistics() {
        let mode = |h0_elo, h1_elo, alpha, beta| ManifestMode::Gsprt {
            hypotheses: GsprtHypotheses::new(h0_elo, h1_elo).unwrap(),
            alpha,
            beta,
        };
        // 対称な度数と±5 EloではLLR=0。0/5 Eloの値はstats.rsと同じfishtest参照値。
        // ±1.213888438138128はp_i=n_i/(λ+μs_i)、Σp_i=1、Σs_i p_i=s(Elo)を
        // 65桁の十進演算で解いた多項最尤値。度数を反転すると符号も反転する。
        for (h0, h1, counts, expected, tolerance) in [
            (-5.0, 5.0, [10, 20, 40, 20, 10], 0.0, 1e-10),
            (-5.0, 5.0, [10, 20, 40, 30, 20], 1.213_888_438_138_128, 1e-6),
            (
                -5.0,
                5.0,
                [20, 30, 40, 20, 10],
                -1.213_888_438_138_128,
                1e-6,
            ),
            (0.0, 5.0, [30, 120, 240, 180, 30], 1.622_809_170_6, 1e-6),
        ] {
            let llr = mode(h0, h1, 0.05, 0.05).llr(&counts);
            assert!(
                (llr - expected).abs() < tolerance,
                "elo={h0}/{h1}, counts={counts:?}: {llr}"
            );
        }

        let boundary = 19.0_f64.ln();
        for (alpha, beta, llr, expected) in [
            (0.05, 0.05, boundary + 1e-10, GsprtDecision::AcceptH1),
            (0.05, 0.05, boundary - 1e-10, GsprtDecision::Continue),
            (0.05, 0.05, -boundary - 1e-10, GsprtDecision::AcceptH0),
            (0.05, 0.05, -boundary + 1e-10, GsprtDecision::Continue),
            (0.1, 0.2, 2.1, GsprtDecision::AcceptH1),
            (0.1, 0.2, -1.6, GsprtDecision::AcceptH0),
            (0.1, 0.2, 0.0, GsprtDecision::Continue),
        ] {
            assert_eq!(
                mode(-5.0, 5.0, alpha, beta).decision(llr),
                expected,
                "α={alpha}, β={beta}, LLR={llr}"
            );
        }
    }

    #[test]
    fn completed_pairs_stop_at_the_boundary_of_the_recorded_hypotheses() {
        use crate::match_runner::scheduler::tests::completed_pair;
        let mode = ManifestMode::Gsprt {
            hypotheses: GsprtHypotheses::new(-12.5, 7.25).unwrap(),
            alpha: 0.49,
            beta: 0.49,
        };
        let mut results = [0; 5];
        let mut valid = 0;
        let mut discarded = 0;
        let mut failures = FailureCounts::default();
        let mut decision = GsprtDecision::Continue;
        let stop = AtomicBool::new(false);
        // sprt.md「統計的手続き」: 上側境界は ln(0.51 / 0.49) ≈ 0.0400053。
        // 独立参照値は順に 0.0150399、0.0305809、0.0461214 なので第3ペアで採用する。
        for (number, expected) in [
            (1, GsprtDecision::Continue),
            (2, GsprtDecision::Continue),
            (3, GsprtDecision::AcceptH1),
        ] {
            let continuing = integrate_pair_statistics(
                completed_pair(number, 2),
                &mut results,
                &mut valid,
                &mut discarded,
                &mut failures,
                &mut decision,
                &mode,
                &stop,
                &mut std::io::sink(),
            );
            assert_eq!(results, [0, 0, number, 0, 0]);
            assert_eq!((valid, discarded, decision), (number, 0, expected));
            assert_eq!(
                continuing,
                expected == GsprtDecision::Continue,
                "pair {number}"
            );
            assert_eq!(
                stop.load(std::sync::atomic::Ordering::Acquire),
                expected == GsprtDecision::AcceptH1,
                "pair {number}"
            );
        }
    }

    #[test]
    fn statistics_show_updated_counts_only_for_valid_gsprt_pairs() {
        use crate::match_runner::scheduler::tests::completed_pair;
        let gsprt = ManifestMode::Gsprt {
            hypotheses: GsprtHypotheses::new(-5.0, 5.0).unwrap(),
            alpha: 0.05,
            beta: 0.05,
        };
        for (mode, category, expected_prefix) in [
            (
                &gsprt,
                Some(2),
                "statistics: valid_pairs=1 pentanomial=[0, 0, 1, 0, 0] llr=",
            ),
            (&gsprt, None, ""),
            (&ManifestMode::Elo, Some(2), ""),
        ] {
            let mut pair = completed_pair(1, 2);
            pair.result.category = category;
            let mut output = Vec::new();
            integrate_pair_statistics(
                pair,
                &mut [0; 5],
                &mut 0,
                &mut 0,
                &mut FailureCounts::default(),
                &mut GsprtDecision::Continue,
                mode,
                &AtomicBool::new(false),
                &mut output,
            );
            let text = String::from_utf8(output).unwrap();
            if expected_prefix.is_empty() {
                assert_eq!(text, "");
            } else {
                assert_eq!(text.lines().count(), 1, "{text}");
                assert!(text.starts_with(expected_prefix), "{text}");
                assert!(text.ends_with(" decision=pending\n"), "{text}");
            }
        }
    }

    // docs/guides/sprt.md測定の種類と標準コマンド節に従い、判定の表示語彙は
    // `decision: H1`(採用)・`decision: H0`(不採用)・`decision: pending`(保留)。
    #[test]
    fn decision_labels_match_the_sprt_md_vocabulary() {
        assert_eq!(decision_text(GsprtDecision::AcceptH1), "H1");
        assert_eq!(decision_text(GsprtDecision::AcceptH0), "H0");
        assert_eq!(decision_text(GsprtDecision::Continue), "pending");
    }
}
