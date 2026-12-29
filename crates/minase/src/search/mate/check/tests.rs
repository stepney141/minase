use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::{Game, GameStatus, Rules};

use super::super::reference::{Line, attack_candidates};
use super::*;

fn diagram(sfen: &str, codes: &str) -> Game {
    let rules = codes.parse::<Rules>().unwrap();
    let root = parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    Game::from_position(rules, root)
}

fn compare_all(game: &Game) -> usize {
    let position = game.position();
    let legal = game.legal_moves();
    let mut probe = position.clone();
    for check in [MateCheck::AllRoyals, MateCheck::AnyRoyal] {
        let rules = MateRules {
            check,
            ..game.rules().into()
        };
        let generator = MoveGenerator::new(rules.moves);
        let expected = attack_candidates(&Line::new(position, rules));
        let mut checks = AttackCandidates::new(position, rules);
        let actual: Vec<_> = legal
            .iter()
            .copied()
            .filter(|&mv| {
                checks
                    .classify(position, rules.moves, &generator, mv)
                    .is_some()
            })
            .collect();
        assert_eq!(actual, expected, "{check:?}: {position:?}");
        let mut moves = Vec::new();
        generate_attacks(
            &mut probe,
            check,
            rules.moves,
            &generator,
            &mut Vec::new(),
            &mut moves,
        );
        assert_eq!(moves, expected, "{check:?}: {position:?}");
        assert_eq!(&probe, position);
    }
    legal.len()
}

#[test]
fn articles_8_and_35_any_royal_checks_use_the_board_after_the_move() {
    for (sfen, transits, expected) in [
        (
            "11k/+e11/12/10R1/12/12/12/12/12/12/12/K11 b - 1",
            None,
            &[("2d1d", true)][..],
        ),
        (
            "11k/+e11/12/11R/12/12/12/12/12/12/12/K11 b - 1",
            None,
            &[("1d1a", false)],
        ),
        (
            "+e10k/12/12/11R/12/12/12/12/12/12/12/K11 b - 1",
            None,
            &[("1d1a", true)],
        ),
        (
            "11k/+e11/10G1/11R/12/12/12/12/12/12/12/K11 b - 1",
            None,
            &[("2c3c", true), ("2c1c", false)],
        ),
        (
            "12/12/12/10R1/12/12/12/11e/12/12/12/k5K5 w - 1",
            Some("1h1i+"),
            &[("2d1d", true)],
        ),
        (
            "+e10k/12/12/12/11p/10N1/12/11R/12/12/12/K11 b - 1",
            None,
            &[("2f1e2f", true), ("2f1e2d", true), ("2f2d", false)],
        ),
        (
            "+e11/12/11k/12/10B1/12/12/12/12/12/12/K11 b - 1",
            None,
            &[("2e1d+", true), ("2e1d", false)],
        ),
        (
            "+e6+e3k/12/12/10R1/12/12/12/12/12/12/12/K11 b - 1",
            None,
            &[("2d1d", true)],
        ),
    ] {
        let mut game = diagram(
            sfen,
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
        );
        if let Some(text) = transits {
            let mv = usi::parse(game.position(), text).unwrap();
            assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        }
        let position = game.position();
        let rules = MateRules {
            check: MateCheck::AnyRoyal,
            ..game.rules().into()
        };
        let generator = MoveGenerator::new(rules.moves);
        let mut checks = AttackCandidates::new(position, rules);
        for &(text, check) in expected {
            let mv = usi::parse(position, text).unwrap();
            assert!(game.legal_moves().contains(&mv), "{sfen}: {text}");
            assert_eq!(
                checks
                    .classify(position, rules.moves, &generator, mv)
                    .is_some(),
                check,
                "{sfen}: {text}"
            );
        }
        compare_all(&game);
    }
}

#[test]
fn article_35_single_royal_keeps_the_standard_generation_path() {
    let game = diagram(
        "11k/12/12/10R1/12/12/12/12/12/12/12/K11 b - 1",
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
    );
    assert!(!uses_any_royal(game.position(), MateCheck::AnyRoyal));
    assert!(compare_all(&game) > 0);
}

#[test]
fn article_21_5_any_royal_generation_keeps_dual_royal_capture() {
    let game = diagram(
        "K9R1/12/12/12/12/12/12/12/11+e/10Nk/12/12 b - 1",
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
    );
    let mv = usi::parse(game.position(), "2j1i1j").unwrap();
    let rules = MateRules {
        check: MateCheck::AnyRoyal,
        ..game.rules().into()
    };
    let generator = MoveGenerator::new(rules.moves);
    let mut moves = Vec::new();
    generate_attacks(
        &mut game.position().clone(),
        rules.check,
        rules.moves,
        &generator,
        &mut Vec::new(),
        &mut moves,
    );
    assert!(moves.contains(&mv));
    let mut checks = AttackCandidates::new(game.position(), rules);
    assert_eq!(
        checks.classify(game.position(), rules.moves, &generator, mv),
        Some(true)
    );
    let mut after = game;
    assert!(matches!(
        after.play(mv),
        Ok(GameStatus::Finished(minase_core::GameResult::Win {
            winner: minase_core::Color::Black,
            reason: minase_core::WinReason::RoyalCapture,
        }))
    ));
}

#[test]
fn article_35_fixed_seed_playouts_match_the_full_width_candidate_filter() {
    let sfen = "+e10k/3+d2+h5/2n4o4/12/11p/10N1/12/11R/2+D3+H5/3O3g4/12/K+E10 b - 1";
    let mut random = 0x0123_4567_89ab_cdef_u64;
    let mut tested_positions = 0;
    let mut tested_moves = 0;
    for codes in [
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
        "lion-counter:unconditional-non-lion+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
    ] {
        for _ in 0..3 {
            let mut game = diagram(sfen, codes);
            for _ in 0..12 {
                let position = game.position();
                if position
                    .royal_pieces(position.side_to_move().opposite())
                    .popcount()
                    == 2
                {
                    tested_positions += 1;
                    tested_moves += compare_all(&game);
                }
                let legal = game.legal_moves();
                if legal.is_empty() {
                    break;
                }
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                let mv = legal[(random % legal.len() as u64) as usize];
                if game.play(mv).unwrap() != GameStatus::Ongoing {
                    break;
                }
            }
        }
    }
    assert!(
        tested_positions >= 12,
        "tested {tested_positions} two-royal positions"
    );
    assert!(
        tested_moves > tested_positions,
        "tested {tested_moves} candidate moves"
    );
}
