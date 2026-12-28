//! コーパスの全順方向辺について元の局面が逆生成に含まれることと、返却集合全体の健全性を検査する。

use super::*;
use crate::RuleOption::*;
use crate::test_util::{bench_positions, sampled_random_positions};

fn all_forward_edges(rules: MoveRules) {
    let forward = MoveGenerator::new(rules);
    let mut edges = 0;
    let mut staged = 0;
    // 初期局面はbenchと乱数対局にも現れるため、局面ごとに最初の出現だけを検査する。
    let initial = Position::initial();
    let bench = bench_positions();
    let random = sampled_random_positions(rules);
    let mut seen = HashSet::new();
    for (index, predecessor) in std::iter::once(&initial)
        .chain(bench.iter().take(3))
        .chain(&random)
        .filter(|&position| seen.insert(position))
        .enumerate()
    {
        let mut moves = Vec::new();
        forward.generate_moves(predecessor, &mut moves);
        for mv in moves {
            let mut target = predecessor.clone();
            target.try_make_move(mv, &forward).unwrap();
            let result = checked(rules, &target);
            assert!(result.contains(predecessor), "corpus {index}, move {mv:?}");
            edges += 1;
            staged += usize::from(mv.mid.is_some());
        }
    }
    assert!(edges > 0 && staged > 0);
    println!("predecessor_completeness {rules:?}: edges={edges}, staged={staged}");
}

/// 標準規則で、コーパスの全順方向辺の逆包含と返却集合の健全性を検査する。
#[test]
#[ignore = "標準規則の全合法辺を検査する(約60秒、直前局面の集合が大きい)"]
fn predecessor_completeness_standard() {
    all_forward_edges(MoveRules::standard());
}

/// lion-counter:unconditional-non-lion、kirin-promotion-recapture、per-step-protectionの組合せで、全順方向辺の逆包含と返却集合の健全性を検査する。
#[test]
#[ignore = "ローカルルールの全合法辺を検査する(標準規則版と同程度以上)"]
fn predecessor_completeness_unconditional_non_lion_kirin_promotion_recapture_per_step_protection() {
    all_forward_edges(
        crate::rules::tests::options_for_test(&[
            LionCounterUnconditionalNonLion,
            KirinPromotionRecapture,
            PerStepProtection,
            PromotionStandard,
            RepetitionFourfoldDraw,
            ExhaustionStandard,
        ])
        .moves,
    );
}

/// lion-counter:protected-non-lionとpromotion:one-move-recoveryの組合せで、全順方向辺の逆包含と返却集合の健全性を検査する。
#[test]
#[ignore = "ローカルルールの全合法辺を検査する(標準規則版と同程度以上)"]
fn predecessor_completeness_protected_non_lion_one_move_recovery() {
    all_forward_edges(
        crate::rules::tests::options_for_test(&[
            LionCounterProtectedNonLion,
            PromotionOneMoveRecovery,
            RepetitionFourfoldDraw,
            ExhaustionStandard,
        ])
        .moves,
    );
}

/// promotion:zone-with-entry-delay、deferred-pawn-last-rank-only、forced-last-rank-promotionの組合せで、全順方向辺の逆包含と返却集合の健全性を検査する。
#[test]
#[ignore = "ローカルルールの全合法辺を検査する(標準規則版と同程度以上)"]
fn predecessor_completeness_zone_with_entry_delay_deferred_pawn_last_rank_only_forced_last_rank_promotion()
 {
    all_forward_edges(
        crate::rules::tests::options_for_test(&[
            LionCounterProtected,
            PromotionZoneWithEntryDelay,
            DeferredPawnLastRankOnly,
            ForcedLastRankPromotion,
            RepetitionFourfoldDraw,
            ExhaustionStandard,
        ])
        .moves,
    );
}
