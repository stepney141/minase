use minase_core::Rules;
use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::rules::parse_rule_set;

use super::*;
use crate::search::mate::ZeroClock;

#[test]
fn article_20_2_and_21_5_dual_capture_mate_rejects_disproof_without_contradiction() {
    let rules = Rules::from_codes(&parse_rule_set("L0,P0,R1,E2").unwrap()).unwrap();
    let position = parse_extended_sfen(
        "K9R1/12/12/12/12/12/12/11e/12/11k/12/9N2 b - 1",
        rules.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let mut game = Game::from_position(rules, position);
    let checking = usi::parse(game.position(), "3l2j").unwrap();
    assert_eq!(
        game.play(checking),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );

    // Under E1 the defender can play on. The lion can take the new prince and
    // the existing king in a single move, so promotion did not escape the mate.
    let mut replay = Game::from_position(Rules { e1: true, ..rules }, game.position().clone());
    let promotion = usi::parse(replay.position(), "1h1i+").unwrap();
    assert_eq!(replay.play(promotion), Ok(GameStatus::Ongoing));
    assert_eq!(replay.position().royal_pieces(Color::White).popcount(), 2);
    let capture = usi::parse(replay.position(), "2j1i1j").unwrap();
    assert_eq!(
        replay.play(capture),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture,
        }))
    );

    let tree = Tree {
        generator: MoveGenerator::new(rules.moves),
        attacker: Color::Black,
        claim: Claim::Disproof,
        max_ply: 3,
        used_max_ply_cutoff: false,
        root_history_len: 1,
    };
    let (Some(mut verdict), _) = tree.leaf(&game, 1, None) else {
        panic!("mate must decide this branch")
    };
    assert!(matches!(
        verdict,
        Outcome::Rejected {
            failure: Failure {
                reason: MateReason::ApproxImmediateWin,
                ..
            },
            ..
        }
    ));
    let mut work = Work {
        limit: 3,
        stats: MateStats::EMPTY,
        stop: &AtomicBool::new(false),
        clock: &ZeroClock,
        on_poll: None,
        on_progress: None,
    };
    verdict.record(true, &mut work);
    assert_eq!(work.stats.contradictions(), 0);
}
