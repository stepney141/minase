use minase_core::Rules;
use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::rules::parse_rule_set;

use super::*;
use crate::search::mate::ZeroClock;

#[test]
fn article_20_2_and_21_5_dual_capture_mate_contradicts_disproof() {
    let mut game = game(
        "K9R1/12/12/12/12/12/12/11e/12/11k/12/9N2 b - 1",
        "L0,P0,R1,E2",
    );
    let rules = game.rules();
    let checking = mv(&game, "3l2j");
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
        root_history_len: 1,
    };
    let (Some(mut verdict), _) = tree.leaf(&game, 1, None, false) else {
        panic!("mate must decide this branch")
    };
    assert!(matches!(
        verdict,
        Outcome::Rejected {
            failure: Failure {
                reason: MateReason::Contradiction,
                ..
            },
            ..
        }
    ));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 3);
    verdict.record(true, &mut work);
    assert_eq!(work.stats.contradictions(), 1);
}

#[test]
fn articles_21_3_and_31_r1_mate_can_depend_on_repetition_loss_with_two_royals() {
    let sfen = "K11/12/12/12/12/12/12/12/12/11N/9+eP1/9p1k b - 1";
    // White's prince attacks the pawn on 2k throughout. Black's lion retreats
    // without attacking, then returns to 1j. The only reply that avoids dual
    // capture is 2l3k, but on the fourth occurrence it loses under R1.
    for rules in ["L0,P0,R1,E2", "L0,P0,R1,E1,E2"] {
        let mut game = game(sfen, rules);
        for text in ["1j1h", "3k2l", "1h1j", "2l3k"]
            .into_iter()
            .cycle()
            .take(11)
        {
            let status = game.play(mv(&game, text));
            if game.ply_count() < 11 || game.rules().e1 {
                assert_eq!(status, Ok(GameStatus::Ongoing), "{text}");
            } else {
                assert_eq!(
                    status,
                    Ok(GameStatus::Finished(GameResult::Win {
                        winner: Color::Black,
                        reason: WinReason::Mate,
                    }))
                );
            }
        }
        if game.rules().e1 {
            assert_eq!(
                game.play(mv(&game, "2l3k")),
                Ok(GameStatus::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::Repetition,
                }))
            );
            let position = game.position();
            let royals = position.royal_pieces(Color::White);
            assert_eq!(royals.popcount(), 2);
            assert!(royals.into_iter().all(|royal| {
                !position
                    .attackers_to_by(Color::Black, royal, position.occupied())
                    .is_empty()
            }));
            assert!(!game.can_capture_last_royal());
        } else {
            let tree = Tree {
                generator: MoveGenerator::new(game.rules().moves),
                attacker: Color::Black,
                claim: Claim::Disproof,
                max_ply: 3,
                root_history_len: game.repetition_key_history().len(),
            };
            let (Some(Outcome::Rejected { failure, .. }), _) = tree.leaf(&game, 0, None, false)
            else {
                panic!("mate must reject disproof");
            };
            assert_eq!(failure.reason, MateReason::ApproxImmediateWin);
        }
    }
}

const BOUNDARY: &str = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";

fn game(sfen: &str, codes: &str) -> Game {
    let rules = Rules::from_codes(&parse_rule_set(codes).unwrap()).unwrap();
    let position = parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    Game::from_position(rules, position)
}

fn mv(game: &Game, text: &str) -> Move {
    usi::parse(game.position(), text).unwrap()
}

fn position_key(position: &Position) -> u64 {
    position.zobrist() ^ position.rights_zobrist()
}

fn ledger(stop: &AtomicBool, limit: u64) -> Work<'_, '_, '_> {
    Work {
        limit,
        stats: MateStats::EMPTY,
        stop,
        clock: &ZeroClock,
        on_poll: None,
        on_progress: None,
    }
}

struct Known<'a>(&'a [(Move, u32)]);

impl Advice for Known<'_> {
    fn lookup(&mut self, _: &Position, mv: Move) -> Option<(Claim, u32)> {
        self.0
            .iter()
            .find(|entry| entry.0 == mv)
            .map(|entry| (Claim::Proof, entry.1))
    }

    fn research(
        &mut self,
        _: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        panic!("this verification must not re-search")
    }
}

#[test]
fn known_proofs_are_tried_by_height_and_a_rejected_shorter_proof_does_not_hide_a_longer_one() {
    let game = game(BOUNDARY, "L0,P0,R1,E2");
    let bad_check = mv(&game, "3b2a");
    let mate = mv(&game, "2c1c");
    let legal = game.legal_moves();
    assert!(legal.iter().position(|&mv| mv == mate) < legal.iter().position(|&mv| mv == bad_check));
    let stop = AtomicBool::new(false);
    for (bad_height, mate_height, contradictions) in [(5, 1, 0), (1, 5, 1), (1, 1, 0)] {
        let mut work = ledger(&stop, 32);
        let mut advice = Known(&[(bad_check, bad_height), (mate, mate_height)]);
        assert_eq!(
            verify(&game, Claim::Proof, 3, false, &mut work, &mut advice, None),
            Verification::Passed(vec![mate])
        );
        if contradictions == 0 {
            assert_eq!(work.stats.verifier_positions(), 1);
        }
        assert_eq!(work.stats.contradictions(), contradictions);
    }
}

#[test]
fn a_shorter_known_mate_is_replayed_before_an_earlier_generated_mate() {
    let game = game(
        "11k/9K2/10R1/9B2/12/12/12/12/12/12/12/12 b - 1",
        "L0,P0,R1,E2",
    );
    let moves = [mv(&game, "2c1c"), mv(&game, "2c2a")];
    let ordered: Vec<_> = game
        .legal_moves()
        .into_iter()
        .filter(|mv| moves.contains(mv))
        .collect();
    let &[earlier, later] = ordered.as_slice() else {
        panic!("both mating moves must be legal");
    };
    for mv in moves {
        assert_eq!(
            game.clone().play(mv),
            Ok(GameStatus::Finished(GameResult::Win {
                winner: Color::Black,
                reason: WinReason::Mate,
            }))
        );
    }
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 8);
    assert_eq!(
        verify(
            &game,
            Claim::Proof,
            3,
            false,
            &mut work,
            &mut Known(&[(earlier, 5), (later, 1)]),
            None
        ),
        Verification::Passed(vec![later])
    );
    assert_eq!(work.stats.verifier_positions(), 1);
}

#[test]
fn root_uses_its_witness_without_research_and_unadvised_terminal_mate_also_passes() {
    let stop = AtomicBool::new(false);
    let capture_end = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let witness = mv(&capture_end, "2c1c");
    let mut work = ledger(&stop, 32);
    assert!(matches!(
        verify(&capture_end, Claim::Proof, 3, false, &mut work, &mut Known(&[]), Some(witness)),
        Verification::Passed(line) if line.len() == 3 && line[0] == witness
    ));
    let early = game(BOUNDARY, "L0,P0,R1,E2");
    let mut work = ledger(&stop, 32);
    assert_eq!(
        verify(
            &early,
            Claim::Proof,
            3,
            false,
            &mut work,
            &mut Known(&[]),
            None
        ),
        Verification::Passed(vec![mv(&early, "2c1c")])
    );
}

#[test]
fn the_last_unadvised_continuation_uses_the_budget_reason_if_it_spends_the_last_visit() {
    let game = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let mut context = CheckContext::default();
    let generator = MoveGenerator::new(game.rules().moves);
    let candidates = game
        .legal_moves()
        .into_iter()
        .filter(|&mv| context.gives_check(game.position(), &generator, mv))
        .count() as u64;
    let stop = AtomicBool::new(false);
    for (limit, reason) in [
        (candidates, MateReason::NodeBudget),
        (candidates + 1, MateReason::NoWitness),
    ] {
        let mut work = ledger(&stop, limit);
        assert_eq!(
            verify(
                &game,
                Claim::Proof,
                5,
                false,
                &mut work,
                &mut Known(&[]),
                None
            ),
            Verification::Incomplete(Failure::new(reason, game.position()))
        );
        assert_eq!(work.stats.verifier_positions(), candidates);
        assert_eq!(work.stats.contradictions(), 0);
    }
}

struct ReplyAdvice<'a> {
    checked: &'a Game,
    result: Option<(Claim, Option<Move>, bool)>,
    expected_budget: u64,
    clock: &'a crate::search::clock::test_support::ManualClock,
}

impl Advice for ReplyAdvice<'_> {
    fn lookup(&mut self, _: &Position, _: Move) -> Option<(Claim, u32)> {
        None
    }

    fn research(
        &mut self,
        request: Research<'_>,
        work: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        assert!(request.game.same_state(self.checked));
        assert_eq!(request.attacker, Color::Black);
        assert_eq!(request.ply, 1);
        assert_eq!(request.max_ply, 4);
        assert_eq!(request.root_history_len, 1);
        assert!(request.expand_root);
        assert_eq!(work.stats.verifier_positions(), 1);
        assert_eq!(work.limit - work.stats.visits(), self.expected_budget);
        while work.visit(request.ply).is_ok() {
            work.stats.expanded_nodes += 1;
        }
        self.clock.set(std::time::Duration::from_millis(4));
        self.result
    }
}

#[test]
fn disproof_research_runs_at_the_defending_node_and_only_replays_matching_legal_witnesses() {
    use crate::search::clock::test_support::ManualClock;
    use std::time::Duration;

    let root = game(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "L0,P0,R1,E0",
    );
    let check = mv(&root, "3l2k");
    let mut checked = root.clone();
    assert_eq!(checked.play(check), Ok(GameStatus::Ongoing));
    let escape = mv(&checked, "1l2k");
    let stop = AtomicBool::new(false);
    let direct_visits = 2 + checked
        .legal_moves()
        .iter()
        .position(|&mv| mv == escape)
        .unwrap() as u64;
    for result in [
        Some((Claim::Disproof, Some(escape), false)),
        Some((Claim::Disproof, Some(check), false)),
        Some((Claim::Proof, Some(escape), false)),
        Some((Claim::Disproof, None, false)),
        None,
    ] {
        let clock = ManualClock::new(Duration::ZERO);
        let mut work = ledger(&stop, 24);
        work.clock = &clock;
        let mut advice = ReplyAdvice {
            checked: &checked,
            result,
            expected_budget: 11,
            clock: &clock,
        };
        assert_eq!(
            verify(
                &root,
                Claim::Disproof,
                4,
                false,
                &mut work,
                &mut advice,
                None
            ),
            Verification::Passed(Vec::new())
        );
        assert_eq!(work.stats.researches(), 1);
        assert_eq!(work.stats.research_nodes(), 11);
        assert_eq!(work.stats.research_duration(), Duration::from_millis(4));
        assert_eq!(work.stats.verify_duration(), Duration::ZERO);
        assert_eq!(work.limit, 24);
        assert_eq!(
            work.stats.verifier_positions(),
            if result == Some((Claim::Disproof, Some(escape), false)) {
                2
            } else {
                direct_visits
            }
        );
    }
}

#[test]
fn a_defender_escape_that_leaves_no_check_is_a_leaf_without_advice() {
    let root = game(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "L0,P0,R1,E1,E2",
    );
    let mut child = root.clone();
    let check = mv(&child, "3l2k");
    assert_eq!(child.play(check), Ok(GameStatus::Ongoing));
    let escape = mv(&child, "1l2k");
    assert_eq!(child.play(escape), Ok(GameStatus::Ongoing));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2);
    assert_eq!(
        verify(
            &root,
            Claim::Disproof,
            4,
            false,
            &mut work,
            &mut Known(&[]),
            None
        ),
        Verification::Passed(Vec::new())
    );
    assert_eq!(work.stats.verifier_positions(), 2);
}

#[test]
fn research_sub_budget_exhaustion_does_not_become_global_budget_exhaustion() {
    struct ExhaustAt(Game);
    impl Advice for ExhaustAt {
        fn lookup(&mut self, _: &Position, _: Move) -> Option<(Claim, u32)> {
            None
        }

        fn research(
            &mut self,
            request: Research<'_>,
            work: &mut Work<'_, '_, '_>,
        ) -> Option<(Claim, Option<Move>, bool)> {
            if request.game.same_state(&self.0) {
                while work.visit(request.ply).is_ok() {
                    work.stats.expanded_nodes += 1;
                }
            }
            None
        }
    }

    let root = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let mut checked = root.clone();
    assert_eq!(checked.play(mv(&root, "2c1c")), Ok(GameStatus::Ongoing));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 128);
    let result = verify(
        &root,
        Claim::Disproof,
        4,
        false,
        &mut work,
        &mut ExhaustAt(checked.clone()),
        None,
    );
    assert_eq!(
        result,
        Verification::Incomplete(Failure::new(MateReason::NoWitness, checked.position()))
    );
    assert!(work.stats.research_nodes() > 0);
    assert!(work.stats.visits() < 128);
}

#[test]
fn untried_root_witness_is_used_after_a_rejected_known_move() {
    let game = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let bad = mv(&game, "3b2a");
    let mate = mv(&game, "2c1c");
    let stop = AtomicBool::new(false);
    let mut baseline_visits = None;
    for (witness, passes) in [(None, false), (Some(bad), false), (Some(mate), true)] {
        let mut work = ledger(&stop, 32);
        let result = verify(
            &game,
            Claim::Proof,
            3,
            false,
            &mut work,
            &mut Known(&[(bad, 1)]),
            witness,
        );
        if passes {
            assert!(
                matches!(result, Verification::Passed(line) if line.len() == 3 && line[0] == mate)
            );
        } else {
            assert_eq!(
                result,
                Verification::Incomplete(Failure::new(MateReason::NoWitness, game.position()))
            );
            assert_eq!(
                *baseline_visits.get_or_insert(work.stats.visits()),
                work.stats.visits()
            );
        }
        assert_eq!(work.stats.researches(), 0);
        assert_eq!(work.stats.contradictions(), 1);
    }
}

#[test]
fn an_unasserted_terminal_rejection_does_not_outrank_a_known_approximation() {
    let game = game(BOUNDARY, "L0,P0,R1,E2");
    let tree = Tree {
        generator: MoveGenerator::new(game.rules().moves),
        attacker: Color::Black,
        claim: Claim::Proof,
        max_ply: 3,
        root_history_len: 1,
    };
    let stop = AtomicBool::new(false);
    for (approximation, reason, contradictions) in [
        (None, MateReason::Contradiction, 1),
        (
            Some(MateReason::ApproxImmediateWin),
            MateReason::ApproxImmediateWin,
            0,
        ),
    ] {
        let mut frame = tree.frame(Box::new(game.clone()), None, true, false, None);
        let mut work = ledger(&stop, 8);
        if let Some(approximation) = approximation {
            let mut outcome = Outcome::reject(game.position(), Some(approximation));
            outcome.record(true, &mut work);
            assert!(frame.observe(outcome).is_none());
        }
        let mut outcome = Outcome::reject(game.position(), None);
        outcome.record(false, &mut work);
        assert!(frame.observe(outcome).is_none());
        assert_eq!(work.stats.contradictions(), 0);
        let mut verdict = frame.finish(&work);
        assert!(matches!(verdict, Outcome::Rejected { failure, .. } if failure.reason == reason));
        verdict.record(frame.asserted, &mut work);
        assert_eq!(work.stats.contradictions(), contradictions);
    }
}

#[test]
fn budget_exhaustion_keeps_the_key_of_the_deep_unverified_position() {
    let root = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let check = mv(&root, "2c1c");
    let mut deep = root.clone();
    assert_eq!(deep.play(check), Ok(GameStatus::Ongoing));
    let first_reply = deep.legal_moves()[0];
    assert_eq!(deep.play(first_reply), Ok(GameStatus::Ongoing));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2);
    assert_eq!(
        verify(
            &root,
            Claim::Proof,
            3,
            false,
            &mut work,
            &mut Known(&[]),
            Some(check)
        ),
        Verification::Incomplete(Failure::new(MateReason::NodeBudget, deep.position()))
    );
}

#[test]
fn article_31_r2_excluding_the_only_check_rejects_proof_as_an_approximation() {
    let mut game = game(
        "11k/10I1/11R/12/12/12/12/12/12/12/12/K11 w - 1",
        "L0,P0,R2,E1,E2",
    );
    for text in ["1a2a", "1c2c", "2a1a"] {
        let mv = mv(&game, text);
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
    let check = mv(&game, "2c1c");
    let fresh = Game::from_position(game.rules(), game.position().clone());
    let generator = MoveGenerator::new(game.rules().moves);
    assert_eq!(
        fresh
            .legal_moves()
            .into_iter()
            .filter(|&mv| {
                captures_last_royal(fresh.position(), mv)
                    || fresh.position().gives_check(&generator, mv)
            })
            .collect::<Vec<_>>(),
        [check]
    );
    assert!(!game.legal_moves().contains(&check));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 8);
    assert_eq!(
        verify(
            &game,
            Claim::Proof,
            3,
            false,
            &mut work,
            &mut Known(&[]),
            None
        ),
        Verification::Rejected(Failure::new(MateReason::ApproxRepetition, game.position()))
    );
    assert_eq!(work.stats.contradictions(), 0);
}

#[test]
fn article_31_an_unadvised_check_that_ends_in_repetition_rejects_proof() {
    let mut root = game(
        "12/12/12/11k/10p1/11R/12/12/12/12/12/K11 w - 1",
        "L0,P0,R1,E1,E2",
    );
    for text in ["1d2d", "1f2f", "2d1d", "2f1f"]
        .into_iter()
        .cycle()
        .take(11)
    {
        let mv = mv(&root, text);
        assert_eq!(root.play(mv), Ok(GameStatus::Ongoing), "{text}");
    }
    let check = mv(&root, "2f1f");
    let generator = MoveGenerator::new(root.rules().moves);
    assert_eq!(
        root.legal_moves()
            .into_iter()
            .filter(|&mv| {
                captures_last_royal(root.position(), mv)
                    || root.position().gives_check(&generator, mv)
            })
            .collect::<Vec<_>>(),
        [check]
    );
    // Black alternately attacks the king and the pawn; White only shuttles the king.
    let mut terminal = root.clone();
    assert_eq!(
        terminal.play(check),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::Repetition,
        }))
    );
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 8);
    assert_eq!(
        verify(
            &root,
            Claim::Proof,
            3,
            false,
            &mut work,
            &mut Known(&[]),
            None
        ),
        Verification::Rejected(Failure::new(
            MateReason::ApproxImmediateWin,
            terminal.position()
        ))
    );
    assert_eq!(work.stats.contradictions(), 0);
}

#[test]
fn a_budgeted_visit_reports_the_maximum_ply_at_the_poll_boundary() {
    let stop = AtomicBool::new(false);
    let mut observed = Vec::new();
    let mut poll = |ply| observed.push(ply);
    let mut work = ledger(&stop, 4_096);
    work.stats.visits = 4_095;
    work.on_poll = Some(&mut poll);

    assert_eq!(work.visit(crate::search::MAX_PLY), Ok(()));
    assert_eq!(observed, [crate::search::MAX_PLY]);
}

struct ResearchedReply {
    checked: u64,
    known: Option<Move>,
    reply: Option<Move>,
    used_cutoff: bool,
    following_capture: Option<Move>,
}

impl Advice for ResearchedReply {
    fn lookup(&mut self, position: &Position, mv: Move) -> Option<(Claim, u32)> {
        let key = position_key(position);
        let entry = if key == self.checked {
            self.known
        } else {
            self.following_capture
        };
        (entry == Some(mv)).then_some((Claim::Disproof, 0))
    }

    fn research(
        &mut self,
        request: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        if position_key(request.game.position()) != self.checked {
            return None;
        }
        assert_eq!(request.ply, 1);
        Some((Claim::Disproof, self.reply, self.used_cutoff))
    }
}

fn defending_turn_with_a_losing_and_a_continuing_reply() -> (Game, Game, Move, Move, Move) {
    let root = game(
        "11K/12/12/12/12/10I1/12/11k/12/12/10B1/11r b - 1",
        "L0,P0,R1,E1,E2",
    );
    let mut checked = root.clone();
    assert_eq!(checked.play(mv(&root, "2k3j")), Ok(GameStatus::Ongoing));
    let losing = mv(&checked, "1h2i");
    let mut lost = checked.clone();
    assert_eq!(lost.play(losing), Ok(GameStatus::Ongoing));
    assert!(lost.can_capture_last_royal());
    let witness = mv(&checked, "1h2h");
    let mut escaped = checked.clone();
    assert_eq!(escaped.play(witness), Ok(GameStatus::Ongoing));
    let check = mv(&escaped, "2f2g");
    assert_eq!(escaped.play(check), Ok(GameStatus::Ongoing));
    let capture = mv(&escaped, "1l1a");
    assert_eq!(
        escaped.play(capture),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::RoyalCapture,
        }))
    );
    (root, checked, losing, witness, capture)
}

#[test]
fn research_tries_a_new_reply_after_a_known_reply_fails() {
    let (root, checked, losing, witness, capture) =
        defending_turn_with_a_losing_and_a_continuing_reply();
    let stop = AtomicBool::new(false);
    let mut baseline = None;
    for (max_ply, reply) in [
        (4, None),
        (4, Some(losing)),
        (4, Some(witness)),
        (2, None),
        (2, Some(witness)),
    ] {
        let mut work = ledger(&stop, 32);
        let result = verify(
            &root,
            Claim::Disproof,
            max_ply,
            false,
            &mut work,
            &mut ResearchedReply {
                checked: position_key(checked.position()),
                known: Some(losing),
                reply,
                used_cutoff: false,
                following_capture: Some(capture),
            },
            None,
        );
        assert_eq!(work.stats.researches(), 1);
        if max_ply == 2 {
            let mut cutoff = checked.clone();
            assert_eq!(cutoff.play(losing), Ok(GameStatus::Ongoing));
            assert_eq!(
                result,
                Verification::Incomplete(Failure::new(MateReason::MaxPly, cutoff.position()))
            );
            assert_eq!(work.stats.contradictions(), 0);
            continue;
        }
        assert_eq!(work.stats.contradictions(), 1);
        if reply == Some(witness) {
            assert_eq!(result, Verification::Passed(Vec::new()));
            // One root check, two visits to refute the known reply, then three to verify the escape.
            assert_eq!(work.stats.verifier_positions(), 6);
        } else {
            assert_eq!(
                *baseline.get_or_insert(work.stats.verifier_positions()),
                work.stats.verifier_positions()
            );
        }
    }
}

#[test]
fn an_interruption_during_a_known_reply_prevents_research() {
    let (root, checked, losing, witness, _) = defending_turn_with_a_losing_and_a_continuing_reply();
    for reason in [MateReason::NodeBudget, MateReason::Stopped] {
        let stop = AtomicBool::new(false);
        let mut stop_at_visit = |ply| {
            assert_eq!(ply, 3);
            stop.store(true, Ordering::Relaxed);
        };
        let mut work = ledger(&stop, 2);
        if reason == MateReason::Stopped {
            work.stats.visits = 4_093;
            work.limit = 4_098;
            work.on_poll = Some(&mut stop_at_visit);
        }
        let result = verify(
            &root,
            Claim::Disproof,
            4,
            false,
            &mut work,
            &mut ResearchedReply {
                checked: position_key(checked.position()),
                known: Some(losing),
                reply: Some(witness),
                used_cutoff: false,
                following_capture: None,
            },
            None,
        );
        assert!(
            matches!(result, Verification::Incomplete(failure) if failure.reason == reason),
            "{result:?}"
        );
        assert_eq!(work.stats.researches(), 0);
    }
}

#[test]
fn research_cutoff_marks_a_mate_in_the_witness_branch_as_an_approximation() {
    let root = game(
        "K11/12/12/12/12/12/12/12/8R+B2/12/10pp/8B1pk b - 1",
        "L0,P0,R1,E2",
    );
    let mut checked = root.clone();
    assert_eq!(checked.play(mv(&root, "3i1k")), Ok(GameStatus::Ongoing));
    let witness = mv(&checked, "1l1k");
    assert_eq!(checked.legal_moves(), [witness]);
    let mut escaped = checked.clone();
    assert_eq!(escaped.play(witness), Ok(GameStatus::Ongoing));
    let mut mated = escaped.clone();
    assert_eq!(
        mated.play(mv(&escaped, "4i1i")),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );
    let stop = AtomicBool::new(false);
    for (used_cutoff, reason, contradictions) in [
        (true, MateReason::ApproxMaxPly, 0),
        (false, MateReason::Contradiction, 1),
    ] {
        let mut work = ledger(&stop, 32);
        let result = verify(
            &root,
            Claim::Disproof,
            4,
            false,
            &mut work,
            &mut ResearchedReply {
                checked: position_key(checked.position()),
                known: None,
                reply: Some(witness),
                used_cutoff,
                following_capture: None,
            },
            None,
        );
        assert!(
            matches!(result, Verification::Rejected(failure) if failure.reason == reason),
            "{result:?}"
        );
        assert_eq!(work.stats.contradictions(), contradictions);
    }
}

#[test]
fn research_cutoff_does_not_leak_to_a_mating_sibling() {
    let root = game(
        "11K/12/12/12/12/12/1R10/12/12/1+B10/pp10/kp10 b - 1",
        "L0,P0,R1,E2",
    );
    let mut checked = root.clone();
    assert_eq!(checked.play(mv(&root, "11j12k")), Ok(GameStatus::Ongoing));
    let witness = mv(&checked, "12l12k");
    assert_eq!(checked.legal_moves(), [witness]);
    assert_eq!(checked.clone().play(witness), Ok(GameStatus::Ongoing));
    let mut mated = root.clone();
    assert_eq!(
        mated.play(mv(&root, "11j11k")),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 16);
    let result = verify(
        &root,
        Claim::Disproof,
        2,
        false,
        &mut work,
        &mut ResearchedReply {
            checked: position_key(checked.position()),
            known: None,
            reply: Some(witness),
            used_cutoff: true,
            following_capture: None,
        },
        None,
    );
    assert_eq!(work.stats.researches(), 1);
    assert_eq!(work.stats.verifier_positions(), 3);
    assert_eq!(
        result,
        Verification::Rejected(Failure::new(MateReason::Contradiction, mated.position()))
    );
    assert_eq!(work.stats.contradictions(), 1);
}
