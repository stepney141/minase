//! 横断的性質の試験。

use super::*;
use crate::rng::XorShift64;
use crate::rules::{ExhaustionRule, RepetitionRule};
use std::num::NonZeroU64;

/// 駒枯れと詰みが同一着手で同時に成立する場合、勝者はどちら
/// でも余分な駒を持つ側で一致し、駒枯れを先に評価するため終局理由は
/// 駒枯れとなる（[`adjudicate_after_move`](crate::game::adjudication::adjudicate_after_move)の裁定順序の契約）。
#[test]
fn adjudication_order_contract_exhaustion_is_evaluated_before_mate() {
    let mut game = game_with_codes(
        position(
            Color::White,
            &[
                (sq(0, 0), piece(Color::Black, PieceKind::King)),
                (sq(2, 1), piece(Color::White, PieceKind::King)),
                (sq(5, 5), piece(Color::White, PieceKind::Rook)),
            ],
        ),
        &[RuleOption::RepetitionFourfoldDraw],
    );

    // 飛車の(0,5)への移動は黒王将の詰みを作ると同時に、黒が飛車を取れない
    // 駒枯れの勝ち条件も満たす。
    assert_eq!(
        game.play(step(sq(5, 5), sq(0, 5))),
        win(Color::White, WinReason::PieceExhaustion)
    );
    // exhaustion:immediate-bare-kingの裸玉と詰みが同時に成立しても、裸玉を先に裁定する。
    let (position, mv) = mate_predecessor();
    let mut bare_king = game_with_codes(
        position,
        &[
            RuleOption::RepetitionFourfoldDraw,
            RuleOption::ExhaustionImmediateBareKing,
        ],
    );
    assert_eq!(bare_king.play(mv), win(Color::White, WinReason::BareKing));
}

// 終局理由が採用規則で発動し得る裁定かを検査する。
fn assert_result_reason_allowed(rules: Rules, result: GameResult, name: &str) {
    let allowed = match result {
        GameResult::Win { reason, .. } => match reason {
            WinReason::RoyalCapture | WinReason::Stalemate => true,
            WinReason::Repetition => rules.repetition == RepetitionRule::FourfoldDraw,
            WinReason::Mate => !rules.royal_capture_only,
            WinReason::PieceExhaustion => rules.exhaustion == ExhaustionRule::Standard,
            WinReason::BareKing => rules.exhaustion == ExhaustionRule::ImmediateBareKing,
            WinReason::Resignation => false,
        },
        GameResult::Draw { reason } => match reason {
            DrawReason::Repetition => rules.repetition == RepetitionRule::FourfoldDraw,
            DrawReason::PieceExhaustion => rules.exhaustion == ExhaustionRule::Standard,
            DrawReason::BareKing => rules.exhaustion == ExhaustionRule::ImmediateBareKing,
            DrawReason::Agreement => false,
        },
    };
    assert!(allowed, "rule_set={name}: unexpected result {result:?}");
}

#[test]
fn representative_rule_sets_random_self_play_accepts_legal_moves_and_valid_results() {
    // 代表規則セット群の決定的シードのランダム自己対局で、
    // 対局合法手はすべて受理され、終局理由は発動し得る裁定に限られる。
    const PLY_CAP: u32 = 1_500;
    const RULE_SETS: [(&str, &[RuleOption], u64); 10] = [
        (
            "JCSA",
            &[
                RuleOption::LionCounterProtected,
                RuleOption::PromotionStandard,
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionStandard,
            ],
            0x4741_4d45_5f53_4f41,
        ),
        (
            "lion-counter:unconditional-non-lion+kirin-promotion-recapture+lance-last-rank-rescue+repetition:fourfold-draw+royal-capture-only",
            &[
                RuleOption::LionCounterUnconditionalNonLion,
                RuleOption::KirinPromotionRecapture,
                RuleOption::PromotionStandard,
                RuleOption::LanceLastRankRescue,
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::RoyalCaptureOnly,
                RuleOption::ExhaustionStandard,
            ],
            0x5255_4c45_4741_4d01,
        ),
        (
            "per-step-protection+go-between-last-rank-rescue+repetition:fourfold-draw",
            &[
                RuleOption::LionCounterProtected,
                RuleOption::PerStepProtection,
                RuleOption::PromotionStandard,
                RuleOption::GoBetweenLastRankRescue,
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionStandard,
            ],
            0x5255_4c45_4741_4d02,
        ),
        (
            "promotion:one-move-recovery+repetition:fourfold-draw",
            &[
                RuleOption::LionCounterProtected,
                RuleOption::PromotionOneMoveRecovery,
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionStandard,
            ],
            0x5255_4c45_4741_4d03,
        ),
        (
            "promotion:zone-with-entry-delay+repetition:fourfold-draw",
            &[
                RuleOption::LionCounterProtected,
                RuleOption::PromotionZoneWithEntryDelay,
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionStandard,
            ],
            0x5255_4c45_4741_4d04,
        ),
        (
            "lion-counter:unconditional-non-lion+kirin-promotion-recapture+per-step-protection+promotion:one-move-recovery+lance-last-rank-rescue+go-between-last-rank-rescue+repetition:forbid-any+exhaustion:none+royal-capture-only",
            &[
                RuleOption::LionCounterUnconditionalNonLion,
                RuleOption::KirinPromotionRecapture,
                RuleOption::PerStepProtection,
                RuleOption::PromotionOneMoveRecovery,
                RuleOption::LanceLastRankRescue,
                RuleOption::GoBetweenLastRankRescue,
                RuleOption::RepetitionForbidAny,
                RuleOption::RoyalCaptureOnly,
                RuleOption::ExhaustionNone,
            ],
            0x5255_4c45_4741_4d05,
        ),
        (
            "lion-counter:unconditional-non-lion+kirin-promotion-recapture+per-step-protection+promotion:one-move-recovery+lance-last-rank-rescue+go-between-last-rank-rescue+repetition:forbid-fourth+exhaustion:none+royal-capture-only",
            &[
                RuleOption::LionCounterUnconditionalNonLion,
                RuleOption::KirinPromotionRecapture,
                RuleOption::PerStepProtection,
                RuleOption::PromotionOneMoveRecovery,
                RuleOption::LanceLastRankRescue,
                RuleOption::GoBetweenLastRankRescue,
                RuleOption::RepetitionForbidFourth,
                RuleOption::RoyalCaptureOnly,
                RuleOption::ExhaustionNone,
            ],
            0x5255_4c45_4741_4d06,
        ),
        (
            "lion-counter:unconditional-non-lion+kirin-promotion-recapture+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
            &[
                RuleOption::LionCounterUnconditionalNonLion,
                RuleOption::KirinPromotionRecapture,
                RuleOption::PromotionStandard,
                RuleOption::LanceLastRankRescue,
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::RoyalCaptureOnly,
                RuleOption::ExhaustionImmediateBareKing,
            ],
            0x5255_4c45_4741_4d07,
        ),
        (
            "lion-counter:unconditional-non-lion+per-step-protection+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only",
            &[
                RuleOption::LionCounterUnconditionalNonLion,
                RuleOption::PerStepProtection,
                RuleOption::PromotionStandard,
                RuleOption::DeferredPawnLastRankOnly,
                RuleOption::ForcedLastRankPromotion,
                RuleOption::RepetitionForbidAny,
                RuleOption::RoyalCaptureOnly,
                RuleOption::ExhaustionNone,
            ],
            0x5255_4c45_4741_4d08,
        ),
        (
            "lion-counter:protected-non-lion+promotion:zone-with-entry-delay+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only",
            &[
                RuleOption::LionCounterProtectedNonLion,
                RuleOption::PromotionZoneWithEntryDelay,
                RuleOption::DeferredPawnLastRankOnly,
                RuleOption::ForcedLastRankPromotion,
                RuleOption::RepetitionForbidAny,
                RuleOption::RoyalCaptureOnly,
                RuleOption::ExhaustionNone,
            ],
            0x5255_4c45_4741_4d09,
        ),
    ];

    for (rule_set_name, codes, seed) in RULE_SETS {
        let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
        let mut game = Game::new(crate::rules::tests::options_for_test(codes));

        for _ in 0..PLY_CAP {
            // 継続中の対局には対局合法手が必ず残る(第23条により空なら終局済み)。
            let moves = game.legal_moves();
            assert!(!moves.is_empty(), "rule_set={rule_set_name}");
            let selected = moves[(rng.next() as usize) % moves.len()];
            let status = game.play(selected).unwrap_or_else(|error| {
                panic!("rule_set={rule_set_name}: unexpected rejection: {error}")
            });
            if let GameStatus::Finished(result) = status {
                assert_result_reason_allowed(game.rules(), result, rule_set_name);
                break;
            }
        }
    }
}

#[test]
fn articles_27_31_deterministic_random_forbid_any_self_play_never_forbids_captures_or_promotions() {
    // repetition:forbid-anyのランダム自己対局で拒否される着手は決して捕獲・
    // 成りを含まない(補題)。repetition:forbid-anyでは反復を理由とする終局がない。
    const PLY_CAP: u32 = 1_500;
    // 拒否を実際に観測できる代表局を規則ごとに1局使う。
    for (seed, codes) in [
        (
            12,
            &[
                RuleOption::LionCounterProtected,
                RuleOption::PromotionStandard,
                RuleOption::RepetitionForbidAny,
                RuleOption::ExhaustionStandard,
            ][..],
        ),
        (
            19,
            &[
                RuleOption::LionCounterProtected,
                RuleOption::PromotionStandard,
                RuleOption::RepetitionForbidAny,
                RuleOption::RoyalCaptureOnly,
                RuleOption::ExhaustionNone,
            ][..],
        ),
    ] {
        let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
        let mut rejections = 0;
        let mut game = Game::new(crate::rules::tests::options_for_test(codes));
        let generator = MoveGenerator::new(game.rules().moves);

        for _ in 0..PLY_CAP {
            // 局面合法手から選び、repetition:forbid-anyの受理前拒否(第27条4項)を観測する。
            let mut moves = Vec::new();
            generator.generate_moves(game.position(), &mut moves);
            assert!(!moves.is_empty(), "codes={codes:?}");
            let start = (rng.next() as usize) % moves.len();
            let mut played = None;
            for offset in 0..moves.len() {
                let selected = moves[(start + offset) % moves.len()];
                match game.play(selected) {
                    Ok(status) => {
                        played = Some(status);
                        break;
                    }
                    Err(GameError::IllegalMove {
                        mv,
                        cause: IllegalMoveCause::Repetition,
                    }) => {
                        rejections += 1;
                        assert_eq!(mv, selected);
                        assert!(
                            !mv.promote,
                            "repetition:forbid-any rejected a promotion: {mv:?}"
                        );
                        assert!(
                            game.position()
                                .captured_squares(mv)
                                .into_iter()
                                .all(|capture| capture.is_none()),
                            "repetition:forbid-any rejected a capture: {mv:?}"
                        );
                    }
                    Err(error) => panic!("unexpected self-play error: {error}"),
                }
            }
            let status =
                played.expect("Article 23 must end the game before all moves are forbidden");
            if let GameStatus::Finished(result) = status {
                assert_result_reason_allowed(game.rules(), result, "repetition:forbid-any");
                break;
            }
        }
        assert!(
            rejections > 0,
            "seed={seed}, codes={codes:?}: fixture must exercise repetition:forbid-any rejection"
        );
    }
}
