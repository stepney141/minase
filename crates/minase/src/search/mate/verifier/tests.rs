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
        claim: VerifyClaim::UnboundedDisproof,
        max_ply: 3,
        root_history_len: 1,
    };
    let (Some(mut verdict), _) = tree.leaf(&game, 1, false, None, false) else {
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
                claim: VerifyClaim::UnboundedDisproof,
                max_ply: 3,
                root_history_len: game.repetition_key_history().len(),
            };
            let (Some(Outcome::Rejected { failure, .. }), _) =
                tree.leaf(&game, 0, is_repeat(&game), None, false)
            else {
                panic!("mate must reject disproof");
            };
            assert_eq!(failure.reason, MateReason::ApproxImmediateWin);
        }
    }
}

const TWO_CAPTURE_MOVES: &str = "9K1+R/11k/12/11+R/12/12/12/12/12/12/12/12 b - 1";

#[test]
fn article_21_immediate_proof_uses_the_first_legal_royal_capture() {
    for codes in ["L0,P0,R1,E2", "L0,P0,R2,E2", "L0,P0,R3,E2"] {
        let root = game(TWO_CAPTURE_MOVES, codes);
        let captures: Vec<_> = root
            .legal_moves()
            .into_iter()
            .filter(|&candidate| {
                root.clone().play(candidate)
                    == Ok(GameStatus::Finished(GameResult::Win {
                        winner: Color::Black,
                        reason: WinReason::RoyalCapture,
                    }))
            })
            .collect();
        assert_eq!(captures.len(), 2, "{codes}: {captures:?}");

        let result = verify(
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Proof, 1, false, Some(captures[1])),
            &mut ledger(&AtomicBool::new(false), 1),
            &mut Known(&[]),
        );
        let verified = passed(&result);
        assert_eq!(verified.root_move, Some(captures[0]));
        assert_eq!(verified.upper_bound_line, [captures[0]]);
    }
}

#[test]
fn articles_20_and_21_immediate_proof_requires_capturing_both_royals() {
    let root = game(
        "K9R1/12/12/12/12/12/12/12/11+e/10Nk/12/12 b - 1",
        "L0,P0,R1,E1,E2",
    );
    let legal = root.legal_moves();
    let (first_royal_capture, expected_win) = {
        let mut first = None;
        let mut win = None;
        for candidate in legal {
            let mut replay = root.clone();
            let status = replay.play(candidate).unwrap();
            if replay.position().royal_pieces(Color::White).popcount() < 2 {
                first.get_or_insert(status);
            }
            if status
                == GameStatus::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::RoyalCapture,
                })
            {
                win = Some(candidate);
                break;
            }
        }
        (first, win.expect("the lion can capture both royals"))
    };
    assert_eq!(first_royal_capture, Some(GameStatus::Ongoing));

    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&root, Claim::Proof, 1, false, None),
        &mut ledger(&AtomicBool::new(false), 1),
        &mut Known(&[]),
    );
    assert_eq!(passed(&result).upper_bound_line, [expected_win]);
}

#[test]
fn articles_8_and_21_equal_height_escape_outranks_immediate_capture() {
    let root = game(ESCAPE_REPLIES, "L0,P0,R1,E0");
    assert_reply_order(&root, &["1b1c", "1b2a"]);
    let exposed = played(root.clone(), &["1b1c"]);
    let capture_result = Ok(GameStatus::Finished(GameResult::Win {
        winner: Color::Black,
        reason: WinReason::RoyalCapture,
    }));
    assert_eq!(exposed.clone().play(mv(&exposed, "2d1c")), capture_result);
    let escape = played(root.clone(), &["1b2a"]);
    assert!(!escape.can_capture_last_royal());
    assert_black_win(&mut escape.clone(), "2d5a", WinReason::Mate);
    let mate = mv(&escape, "2d5a");

    let stop = AtomicBool::new(false);
    for (capacity, expected) in [
        (0, Lookup::Miss),
        (
            8,
            Lookup::Match {
                remaining_plies: 1,
                next_move: Some(mate),
            },
        ),
    ] {
        let mut table = ReuseTable::with_max_entries(capacity).unwrap();
        let verified = bounded_reply_proof(
            &mut table,
            &root,
            None,
            2,
            &mut ledger(&stop, 32),
            &mut Script(ESCAPE_MATES, Claim::Proof),
        );
        assert_eq!(
            verified.upper_bound_line,
            [mv(&root, "1b2a"), mate],
            "capacity {capacity}"
        );
        assert_eq!(
            record_at(&table, &exposed),
            Lookup::Miss,
            "capacity {capacity}"
        );
        assert_eq!(record_at(&table, &escape), expected, "capacity {capacity}");
    }
}

#[test]
fn immediate_capture_spends_the_last_visit_of_the_budget() {
    let root = game(TWO_CAPTURE_MOVES, "L0,P0,R1,E2");
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2);
    work.visit(0).unwrap();
    let request = || unbounded_request(&root, Claim::Proof, 1, false, None);
    let mut table = ReuseTable::default();
    let result = verify(&mut table, request(), &mut work, &mut Known(&[]));
    assert_eq!(passed(&result).height, 1);
    assert_eq!(work.stats.verifier_positions, 1);

    assert_eq!(
        verify(&mut table, request(), &mut work, &mut Known(&[])),
        Verification::Incomplete(Failure::new(MateReason::NodeBudget, root.position()))
    );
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

fn unbounded_request(
    game: &Game,
    claim: Claim,
    max_ply: u32,
    used_max_ply_cutoff: bool,
    root_witness: Option<Move>,
) -> VerifyRequest<'_> {
    VerifyRequest {
        game,
        attacker: game.position().side_to_move(),
        claim: match claim {
            Claim::Proof => VerifyClaim::UnboundedProof,
            Claim::Disproof => VerifyClaim::UnboundedDisproof,
        },
        max_ply,
        used_max_ply_cutoff,
        root_history_len: game.repetition_key_history().len(),
        prefer_escaping_reply: false,
        root_witness,
        disproof_line: None,
    }
}

fn passed(result: &Verification) -> &Verified {
    let Verification::Passed(verified) = result else {
        panic!("expected verification to pass: {result:?}");
    };
    verified
}
struct Known<'a>(&'a [(Move, u32)]);

impl Advice for Known<'_> {
    fn lookup(&mut self, _: &mut Position, mv: Move, _: u32) -> Option<(Claim, u32)> {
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
            verify(
                &mut ReuseTable::default(),
                unbounded_request(&game, Claim::Proof, 3, false, None),
                &mut work,
                &mut advice,
            ),
            Verification::Passed(Verified {
                disproof_line: vec![],
                height: 1,
                upper_bound_line: vec![mate],
                root_move: Some(mate)
            })
        );
        if contradictions == 0 {
            assert_eq!(work.stats.verifier_positions(), 1);
        }
        assert_eq!(work.stats.contradictions(), contradictions);
    }
}

#[test]
fn bounded_proof_uses_advised_checks_at_their_remaining_plies() {
    let root = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E1,E2");
    let opening = mv(&root, "3d1d");
    let after_reply = played(root.clone(), &["3d1d", "1a2b"]);
    let finish = mv(&after_reply, "5d3b");
    let checks = checking_moves(&after_reply);
    assert!(checks.contains(&finish));
    assert_ne!(checks[0], finish, "the proof must use a later candidate");

    let mut advice = LineAdvice {
        lookup: |position: &Position, candidate, remaining| match remaining {
            4 if position == root.position() && candidate == opening => Some((Claim::Proof, 4)),
            2 if candidate == finish => Some((Claim::Proof, 2)),
            _ => None,
        },
        research: |_: Research<'_>| None,
    };
    let result = verify(
        &mut ReuseTable::default(),
        bounded_request(&root, Color::Black, VerifyClaim::BoundedProof, 5),
        &mut ledger(&AtomicBool::new(false), 128),
        &mut advice,
    );
    let verified = passed(&result);
    assert_eq!(verified.root_move, Some(opening));
    assert_upper_bound(&root, verified, Color::Black, 5);
    assert_eq!(verified.upper_bound_line[2], finish);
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
            &mut ReuseTable::default(),
            unbounded_request(&game, Claim::Proof, 3, false, None),
            &mut work,
            &mut Known(&[(earlier, 5), (later, 1)]),
        ),
        Verification::Passed(Verified {
            disproof_line: vec![],
            height: 1,
            upper_bound_line: vec![later],
            root_move: Some(later)
        })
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
        verify(&mut ReuseTable::default(), unbounded_request(&capture_end, Claim::Proof, 3, false, Some(witness)), &mut work, &mut Known(&[])),
        Verification::Passed(Verified { upper_bound_line, height: 3, .. })
            if upper_bound_line.len() == 3 && upper_bound_line[0] == witness
    ));
    let early = game(BOUNDARY, "L0,P0,R1,E2");
    let mut work = ledger(&stop, 32);
    assert_eq!(
        verify(
            &mut ReuseTable::default(),
            unbounded_request(&early, Claim::Proof, 3, false, None),
            &mut work,
            &mut Known(&[]),
        ),
        Verification::Passed(Verified {
            disproof_line: vec![],
            height: 1,
            upper_bound_line: vec![mv(&early, "2c1c")],
            root_move: Some(mv(&early, "2c1c"))
        })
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
                &mut ReuseTable::default(),
                unbounded_request(&game, Claim::Proof, 5, false, None),
                &mut work,
                &mut Known(&[]),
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
    fn lookup(&mut self, _: &mut Position, _: Move, _: u32) -> Option<(Claim, u32)> {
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
                &mut ReuseTable::default(),
                unbounded_request(&root, Claim::Disproof, 4, false, None),
                &mut work,
                &mut advice,
            ),
            Verification::Passed(Verified {
                disproof_line: vec![],
                height: 0,
                upper_bound_line: vec![],
                root_move: None
            })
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
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Disproof, 4, false, None),
            &mut work,
            &mut Known(&[]),
        ),
        Verification::Passed(Verified {
            disproof_line: vec![],
            height: 0,
            upper_bound_line: vec![],
            root_move: None
        })
    );
    assert_eq!(work.stats.verifier_positions(), 2);
}

#[test]
fn research_sub_budget_exhaustion_does_not_become_global_budget_exhaustion() {
    struct ExhaustAt(Game);
    impl Advice for ExhaustAt {
        fn lookup(&mut self, _: &mut Position, _: Move, _: u32) -> Option<(Claim, u32)> {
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
        &mut ReuseTable::default(),
        unbounded_request(&root, Claim::Disproof, 4, false, None),
        &mut work,
        &mut ExhaustAt(checked.clone()),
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
            &mut ReuseTable::default(),
            unbounded_request(&game, Claim::Proof, 3, false, witness),
            &mut work,
            &mut Known(&[(bad, 1)]),
        );
        if passes {
            assert!(
                matches!(result, Verification::Passed(Verified { upper_bound_line, .. })
                    if upper_bound_line.len() == 3 && upper_bound_line[0] == mate)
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
fn article_31_a_known_repetition_loss_outranks_unasserted_cutoff_rejections() {
    let initial = game(
        "11k/12/12/11R/12/12/12/12/12/12/12/K11 w - 1",
        "L0,P0,R1,E1,E2",
    );
    let cycle = ["1a2a", "1d2d", "2a1a", "2d1d"].repeat(3);
    let root = played(initial, &cycle[..11]);
    let returning = mv(&root, "2d1d");
    let other = mv(&root, "2d2a");
    let mut terminal = root.clone();
    assert_eq!(
        terminal.play(returning),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::Repetition,
        }))
    );
    assert_eq!(root.clone().play(other), Ok(GameStatus::Ongoing));
    let checks = checking_moves(&root);
    assert!(checks.contains(&returning));
    assert!(checks.contains(&other));
    let fresh = Game::from_position(root.rules(), root.position().clone());
    assert_eq!(fresh.clone().play(returning), Ok(GameStatus::Ongoing));

    let stop = AtomicBool::new(false);
    for (case, input, known, reason, contradictions) in [
        (
            "known repetition loss",
            &root,
            &[(returning, 0)][..],
            MateReason::ApproxImmediateWin,
            0,
        ),
        (
            "no terminal approximation",
            &fresh,
            &[],
            MateReason::Contradiction,
            1,
        ),
    ] {
        let mut work = ledger(&stop, 32);
        let result = verify(
            &mut ReuseTable::default(),
            bounded_request(input, Color::Black, VerifyClaim::BoundedProof, 1),
            &mut work,
            &mut Known(known),
        );
        let Verification::Rejected(failure) = result else {
            panic!("{case}: {result:?}");
        };
        assert_eq!(failure.reason, reason, "{case}");
        assert_eq!(work.stats.contradictions(), contradictions, "{case}");
    }
}

#[test]
fn budget_exhaustion_keeps_the_key_of_the_deep_unverified_position() {
    let with_lance = BOUNDARY.replace("12 b - 1", "l11 b - 1");
    let deferred = format!("{with_lance} 12l");
    for (sfen, budget, has_deferred_right) in [
        (BOUNDARY, 2, false),
        (with_lance.as_str(), 1, false),
        (deferred.as_str(), 1, true),
    ] {
        let root = game(sfen, "L0,P2,R1,E1,E2");
        let check = mv(&root, "2c1c");
        let checked = played(root.clone(), &["2c1c"]);
        let mut deep = checked.clone();
        let status = if budget == 2 {
            deep.play(checked.legal_moves()[0]).unwrap()
        } else {
            deep.status()
        };
        assert_eq!(status, GameStatus::Ongoing);
        let expected_key = position_key(deep.position());
        assert_eq!(
            expected_key != position_key(checked.position()),
            budget == 2
        );
        assert_ne!(expected_key, position_key(root.position()));
        assert_eq!(
            expected_key != deep.position().zobrist(),
            has_deferred_right
        );

        let result = verify(
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Proof, 3, false, Some(check)),
            &mut ledger(&AtomicBool::new(false), budget),
            &mut Known(&[]),
        );
        let Verification::Incomplete(failure) = result else {
            panic!("expected incomplete verification: {result:?}");
        };
        assert_eq!(failure.reason, MateReason::NodeBudget, "{sfen}");
        assert_eq!(failure.key, expected_key, "{sfen}");
    }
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
            &mut ReuseTable::default(),
            unbounded_request(&game, Claim::Proof, 3, false, None),
            &mut work,
            &mut Known(&[]),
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
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Proof, 3, false, None),
            &mut work,
            &mut Known(&[]),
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

    assert_eq!(work.visit(crate::search::mate::MAX_PLY), Ok(()));
    assert_eq!(observed, [crate::search::mate::MAX_PLY]);
}

struct ResearchedReply {
    checked: u64,
    known: Option<Move>,
    reply: Option<Move>,
    used_cutoff: bool,
    following_capture: Option<Move>,
}

impl Advice for ResearchedReply {
    fn lookup(&mut self, position: &mut Position, mv: Move, _: u32) -> Option<(Claim, u32)> {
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
    let direct_disproofs: Vec<_> = checked
        .legal_moves()
        .into_iter()
        .filter(|&reply| {
            let mut child = checked.clone();
            match child.play(reply).unwrap() {
                GameStatus::Ongoing => checking_moves(&child).is_empty(),
                GameStatus::Finished(GameResult::Win { winner, .. }) => winner != Color::Black,
                GameStatus::Finished(_) => true,
            }
        })
        .collect();
    assert_eq!(direct_disproofs.len(), 2);
    assert!(direct_disproofs.contains(&mv(&checked, "1h1i")));
    assert!(direct_disproofs.contains(&mv(&checked, "1h1g")));
    let stop = AtomicBool::new(false);
    let run = |max_ply, reply| {
        let mut work = ledger(&stop, 32);
        let result = verify(
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Disproof, max_ply, false, None),
            &mut work,
            &mut ResearchedReply {
                checked: position_key(checked.position()),
                known: Some(losing),
                reply,
                used_cutoff: false,
                following_capture: Some(capture),
            },
        );
        assert_eq!(work.stats.researches(), 1);
        (result, work.stats)
    };
    let mut cutoff = checked.clone();
    assert_eq!(cutoff.play(losing), Ok(GameStatus::Ongoing));
    for reply in [None, Some(witness)] {
        let (result, stats) = run(2, reply);
        assert_eq!(
            result,
            Verification::Incomplete(Failure {
                reason: MateReason::MaxPly,
                key: position_key(cutoff.position()),
            }),
            "{reply:?}"
        );
        assert_eq!(stats.contradictions(), 0, "{reply:?}");
    }
    let (no_witness, direct) = run(4, None);
    let (already_tried, repeated) = run(4, Some(losing));
    let (new_reply, researched) = run(4, Some(witness));
    assert_eq!(passed(&no_witness).root_move, None);
    assert_eq!(already_tried, no_witness);
    assert_eq!(repeated.verifier_positions(), direct.verifier_positions());
    assert!(passed(&new_reply).disproof_line.is_empty());
    assert_eq!(direct.contradictions(), 1);
    assert_eq!(repeated.contradictions(), 1);
    assert_eq!(researched.contradictions(), 1);

    // In a recorded disproof the reply itself reveals which route passed.
    let check = mv(&root, "2k3j");
    let recorded = |reply| {
        recorded_disproof(
            &root,
            5,
            DisproofLine {
                root_attacker_move: Some(check),
                upper_bound_line: None,
            },
            &mut ResearchedReply {
                checked: position_key(checked.position()),
                known: Some(losing),
                reply,
                used_cutoff: false,
                following_capture: Some(capture),
            },
        )
    };
    let without_witness = recorded(None);
    let direct_line = &passed(&without_witness).disproof_line;
    assert_eq!(direct_line.len(), 2, "{direct_line:?}");
    assert_eq!(direct_line[0], check);
    assert!(
        direct_disproofs.contains(&direct_line[1]),
        "{direct_line:?}"
    );
    assert_eq!(recorded(Some(losing)), without_witness);
    assert_eq!(
        passed(&recorded(Some(witness))).disproof_line,
        [check, witness]
    );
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
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Disproof, 4, false, None),
            &mut work,
            &mut ResearchedReply {
                checked: position_key(checked.position()),
                known: Some(losing),
                reply: Some(witness),
                used_cutoff: false,
                following_capture: None,
            },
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
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Disproof, 4, false, None),
            &mut work,
            &mut ResearchedReply {
                checked: position_key(checked.position()),
                known: None,
                reply: Some(witness),
                used_cutoff,
                following_capture: None,
            },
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
        &mut ReuseTable::default(),
        unbounded_request(&root, Claim::Disproof, 2, false, None),
        &mut work,
        &mut ResearchedReply {
            checked: position_key(checked.position()),
            known: None,
            reply: Some(witness),
            used_cutoff: true,
            following_capture: None,
        },
    );
    assert_eq!(work.stats.researches(), 1);
    assert_eq!(work.stats.verifier_positions(), 3);
    assert_eq!(
        result,
        Verification::Rejected(Failure::new(MateReason::Contradiction, mated.position()))
    );
    assert_eq!(work.stats.contradictions(), 1);
}

// After the rook checks down file 1, the king can move to either 2a or 2b.
// Both replies allow the same lion check on 3b and return to some of the
// same king squares. The bishop protects the lion if the king takes it.
const CONVERGENCE: &str = "11k/12/12/7N1R2/6B5/12/12/12/12/12/12/K11";

struct Script<'a>(&'a [(&'a str, u32)], Claim);

impl Script<'_> {
    fn advice_for(&self, position: &Position, candidate: Move) -> Option<(Claim, u32)> {
        self.0.iter().find_map(|&(text, height)| {
            (usi::parse(position, text).ok() == Some(candidate)).then_some((self.1, height))
        })
    }
}

impl Advice for Script<'_> {
    fn lookup(&mut self, position: &mut Position, candidate: Move, _: u32) -> Option<(Claim, u32)> {
        self.advice_for(position, candidate)
    }

    fn research(
        &mut self,
        _: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        None
    }
}

struct Scripted<F>(F);

impl<F: FnMut(&Position, Move) -> Option<(Claim, u32)>> Advice for Scripted<F> {
    fn lookup(&mut self, position: &mut Position, candidate: Move, _: u32) -> Option<(Claim, u32)> {
        self.0(position, candidate)
    }

    fn research(
        &mut self,
        _: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        None
    }
}

fn verify_with_records(
    table: &mut ReuseTable,
    game: &Game,
    claim: Claim,
    cap: u32,
    moves: &[(&str, u32)],
) -> (Verification, u64) {
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2_000);
    let result = verify(
        table,
        unbounded_request(game, claim, cap, false, None),
        &mut work,
        &mut Script(moves, claim),
    );
    (result, work.stats.reuses())
}

const CONVERGENCE_ADVICE: &[(&str, u32)] = &[("3d1d", 1), ("5d3b", 3)];

#[test]
fn converging_captures_are_replayed_without_changing_the_line() {
    let game = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E1,E2");
    let (replayed, _) = verify_with_records(
        &mut ReuseTable::with_max_entries(0).unwrap(),
        &game,
        Claim::Proof,
        5,
        CONVERGENCE_ADVICE,
    );
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let (reused, count) =
        verify_with_records(&mut table, &game, Claim::Proof, 5, CONVERGENCE_ADVICE);
    assert_eq!(
        passed(&reused).upper_bound_line,
        passed(&replayed).upper_bound_line
    );
    assert_eq!(count, 0, "{reused:?}");
    assert_eq!(record_at(&table, &game), Lookup::Miss);
    assert_eq!(
        verify_with_records(&mut table, &game, Claim::Proof, 5, CONVERGENCE_ADVICE),
        (reused, count)
    );
}

const CONVERGENCE_WITH_RECORD: &[(&str, u32)] = &[("3d1d", 1), ("1d2d", 2), ("5d3b", 3)];

fn assert_converging_proof(game: &Game, expect_reuse: bool) {
    let left = played(game.clone(), &["3d1d", "1a2b", "1d2d", "2b1a"]);
    let right = played(game.clone(), &["3d1d", "1a2a", "1d2d", "2a1a"]);
    assert_eq!(left.position(), right.position());

    let run = |table: &mut ReuseTable| {
        verify_with_records(table, game, Claim::Proof, 7, CONVERGENCE_WITH_RECORD)
    };
    let (replayed, _) = run(&mut ReuseTable::default());
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let (result, reuses) = run(&mut table);
    assert_upper_bound(game, passed(&result), Color::Black, 7);
    assert_eq!(result, replayed);
    assert_eq!(reuses > 0, expect_reuse, "{:?}", game.rules());
    assert_eq!(
        record_at(&table, &left).remaining_plies(),
        expect_reuse.then_some(3),
        "{:?}",
        game.rules()
    );
}

#[test]
fn article_31_r2_and_r3_replay_converging_proof_branches() {
    for (rule, expect_reuse) in [("R1", true), ("R2", false), ("R3", false)] {
        assert_converging_proof(
            &game(
                &format!("{CONVERGENCE} b - 1"),
                &format!("L0,P0,{rule},E1,E2"),
            ),
            expect_reuse,
        );
    }
}

#[test]
fn article_21_3_r1_repeated_reply_distinguishes_eleven_from_twelve_reversible_plies() {
    let common = "1p10/10N1/2P9/1R10/12/12";
    for include_initial in [false, true] {
        // White can pass on the checked board in the original referee
        // fixture. Here the final check comes from 10g instead, so White
        // cannot take Black's king directly before the check.
        let (rank_g, side) = if include_initial {
            ("r11", "w")
        } else {
            ("2r9", "b")
        };
        let board = format!("{common}/{rank_g}/12/8n3/12/2g9/K10k");
        let mut root = game(&format!("{board} {side} - 1"), "L0,P0,R1,E2");
        let loop_moves = ["12g10g", "11d11j", "10g12g", "11j11d"];
        let history = loop_moves
            .into_iter()
            .cycle()
            .take(9)
            .skip(usize::from(!include_initial))
            .chain(["2b2c2b"]);
        for text in history {
            assert_eq!(
                root.play(mv(&root, text)),
                Ok(GameStatus::Ongoing),
                "{text}"
            );
        }
        assert_eq!(root.ply_count(), if include_initial { 10 } else { 9 });
        assert!(!root.can_capture_last_royal());

        let check = mv(&root, "10g12g");
        let mut checked = root.clone();
        let check_status = checked.play(check).unwrap();
        let mut table = ReuseTable::with_max_entries(128).unwrap();
        let (result, reuses) =
            verify_with_records(&mut table, &root, Claim::Proof, 1, &[("10g12g", 1)]);
        if include_initial {
            assert_eq!(check_status, GameStatus::Ongoing);
            assert_eq!(
                checked.play(mv(&checked, "2b2c2b")),
                Ok(GameStatus::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::Repetition,
                }))
            );
            assert!(
                matches!(
                    result,
                    Verification::Incomplete(Failure {
                        reason: MateReason::MaxPly,
                        ..
                    })
                ),
                "{result:?}"
            );
        } else {
            assert_eq!(
                check_status,
                GameStatus::Finished(GameResult::Win {
                    winner: Color::White,
                    reason: WinReason::Mate,
                })
            );
            assert_eq!(passed(&result).upper_bound_line, [check]);
        }
        assert_eq!(reuses, 0);
    }
}

#[test]
fn article_31_fixed_history_allows_two_occurrences_but_not_three() {
    let head = CONVERGENCE.strip_suffix("/12/K11").unwrap();
    for occurrences in [2, 3] {
        let mut game = game(&format!("{head}/K11/12 b - 1"), "L0,P0,R1,E1,E2");
        for text in ["12k12l", "1a2a", "12l12k", "2a1a"]
            .into_iter()
            .cycle()
            .take(4 * (occurrences - 1))
            .chain(["12k12l", "1a2a", "12l11l", "2a1a"])
        {
            assert_eq!(
                game.play(mv(&game, text)),
                Ok(GameStatus::Ongoing),
                "{text}"
            );
        }
        let initial = game.repetition_key_history()[0];
        assert_eq!(
            game.repetition_key_history()
                .iter()
                .filter(|&&key| key == initial)
                .count(),
            occurrences
        );
        assert!(!is_repeat(&game));
        assert_converging_proof(&game, occurrences == 2);
    }
}

fn played(mut game: Game, moves: &[&str]) -> Game {
    for &text in moves {
        assert_eq!(
            game.play(mv(&game, text)),
            Ok(GameStatus::Ongoing),
            "{text}"
        );
    }
    game
}

fn proof_tree(game: &Game) -> Tree {
    Tree {
        generator: MoveGenerator::new(game.rules().moves),
        attacker: Color::Black,
        claim: VerifyClaim::UnboundedProof,
        max_ply: 5,
        root_history_len: game.repetition_key_history().len(),
    }
}

fn proof_frame(game: &Game) -> Frame {
    proof_tree(game).frame(game, None, true, false, None)
}

fn record_at(table: &ReuseTable, game: &Game) -> Lookup {
    table.lookup(search_key(game.position()), game.position())
}

#[test]
fn a_parent_that_passed_using_a_record_is_itself_reusable() {
    let codes = "L0,P0,R1,E1,E2";
    let root = game("3k8/12/12/N1R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let alternative = game("3k8/12/N11/2R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let parent = played(root.clone(), &["12d11b"]);
    let other_path = played(alternative.clone(), &["12c11b"]);
    assert_eq!(parent.position(), other_path.position());

    let child = played(parent.clone(), &["9a8a"]);
    let child_check = mv(&child, "7h8h");
    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let script = Script(&[("12d10b", 2), ("11b9c", 3)], Claim::Proof);
    let result = verify(
        &mut table,
        bounded_request(&parent, Color::Black, VerifyClaim::BoundedProof, 6),
        &mut ledger(&stop, 2_000),
        &mut Scripted(|position: &Position, candidate| {
            if position == child.position() && candidate == child_check {
                Some((Claim::Proof, 1))
            } else {
                script.advice_for(position, candidate)
            }
        }),
    );
    assert_upper_bound(&parent, passed(&result), Color::Black, 6);
    assert_eq!(
        record_at(&table, &child),
        Lookup::Match {
            remaining_plies: 5,
            next_move: Some(child_check),
        }
    );
    assert_eq!(record_at(&table, &parent), Lookup::Miss);

    // Start the same verification traversal with and without the records
    // produced above, without clearing the table at the query boundary.
    let query = || VerifyRequest {
        root_witness: Some(mv(&root, "12d11b")),
        ..bounded_request(&root, Color::Black, VerifyClaim::BoundedProof, 7)
    };
    let advise = |position: &Position, candidate| {
        if position == root.position() {
            None
        } else {
            script.advice_for(position, candidate)
        }
    };
    let mut reused_work = ledger(&stop, 2_000);
    let reused = verify_tree(
        (&mut table).into(),
        true,
        query(),
        &mut reused_work,
        &mut Scripted(advise),
    );
    assert_upper_bound(&root, passed(&reused), Color::Black, 7);
    assert!(reused_work.stats.reuses() > 0);
    assert_eq!(record_at(&table, &parent).remaining_plies(), Some(6));

    let replayed = verify_tree(
        (&mut ReuseTable::with_max_entries(128).unwrap()).into(),
        true,
        query(),
        &mut ledger(&stop, reused_work.stats.verifier_positions()),
        &mut Scripted(advise),
    );
    assert!(
        matches!(
            replayed,
            Verification::Incomplete(Failure {
                reason: MateReason::NodeBudget,
                ..
            })
        ),
        "{replayed:?}"
    );

    let mut parent_work = ledger(&stop, 1);
    let result = verify_tree(
        (&mut table).into(),
        true,
        VerifyRequest {
            root_witness: Some(mv(&alternative, "12c11b")),
            ..bounded_request(&alternative, Color::Black, VerifyClaim::BoundedProof, 7)
        },
        &mut parent_work,
        &mut Known(&[]),
    );
    let verified = passed(&result);
    assert_upper_bound(&alternative, verified, Color::Black, 7);
    assert_eq!(verified.upper_bound_line[1], mv(&parent, "9a8a"));
    assert_eq!(verified.upper_bound_line[2], child_check);
    assert_eq!(parent_work.stats.reuses(), 1);
}

#[test]
fn article_31_repeat_frames_and_their_descendants_do_not_register() {
    let start = game(
        "11k/12/12/7N3R/6B5/12/12/12/12/12/12/K11 w - 1",
        "L0,P0,R1,E1,E2",
    );
    let game = played(start, &["1a2b", "1d3d", "2b1a"]);
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let (result, count) =
        verify_with_records(&mut table, &game, Claim::Proof, 5, CONVERGENCE_ADVICE);
    assert!(matches!(result, Verification::Passed(_)), "{result:?}");
    assert_eq!(count, 0);
    let repeat = played(game, &["3d1d"]);
    assert!(is_repeat(&repeat));
    let descendant = played(repeat.clone(), &["1a2a", "5d3b"]);
    assert!(!is_repeat(&descendant));
    assert_eq!(record_at(&table, &repeat), Lookup::Miss);
    assert_eq!(record_at(&table, &descendant), Lookup::Miss);
}

#[test]
fn article_31_a_repeated_root_also_disables_reuse_below_it() {
    let start = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E1,E2");
    let game = played(start, &["12l12k", "1a2a", "12k12l", "2a1a"]);
    assert!(is_repeat(&game));
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let (result, count) =
        verify_with_records(&mut table, &game, Claim::Proof, 5, CONVERGENCE_ADVICE);
    assert!(matches!(result, Verification::Passed(_)), "{result:?}");
    assert_eq!(count, 0);
    let descendant = played(game, &["3d1d", "1a2a", "5d3b"]);
    assert_eq!(record_at(&table, &descendant), Lookup::Miss);
}

#[test]
fn article_31_an_existing_record_is_not_reused_under_a_repeat_frame() {
    let root = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let defender = played(root.clone(), &["2c1c"]);
    let reply = mv(&defender, "1a1b");
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    table.insert(
        search_key(defender.position()),
        defender.position(),
        2,
        Some(reply),
    );
    let lookup = record_at(&table, &defender);

    let mut frame = proof_frame(&root);
    assert_eq!(frame.reusable_child(lookup, 2, false), Some(2));
    frame.inherit_path(&proof_frame(&root), Lookup::Miss, true, None);
    assert_eq!(frame.reusable_child(lookup, 2, false), None);
}

#[test]
fn a_colliding_key_blocks_reuse_below_the_frame_that_was_pushed() {
    let game = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E1,E2");
    let checked = played(game.clone(), &["3d1d"]);
    let child = played(checked.clone(), &["1a2a"]);
    let root = proof_frame(&game);
    let mut table = ReuseTable::with_max_entries(2).unwrap();
    table.insert(search_key(checked.position()), game.position(), 4, None);
    table.insert(search_key(child.position()), child.position(), 3, None);
    let checked_record = record_at(&table, &checked);
    assert_eq!(checked_record, Lookup::KeyCollision);
    assert_eq!(root.reusable_child(checked_record, 4, false), None);
    let mut frame = proof_frame(&checked);
    frame.inherit_path(&root, checked_record, false, None);
    assert_eq!(
        frame.reusable_child(record_at(&table, &child), 3, false),
        None
    );
}

#[test]
fn a_rejected_first_witness_does_not_truncate_the_replacement_mate_line() {
    let game = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 32);
    let mut table = ReuseTable::with_max_entries(16).unwrap();
    let bad = mv(&game, "3b2a");
    let good = mv(&game, "2c1c");
    let Verification::Passed(Verified {
        upper_bound_line: line,
        ..
    }) = verify(
        &mut table,
        unbounded_request(&game, Claim::Proof, 3, false, Some(good)),
        &mut work,
        &mut Known(&[(bad, 1)]),
    )
    else {
        panic!("replacement witness must prove mate");
    };
    assert!(work.stats.contradictions() > 0);
    assert_eq!(line.first(), Some(&good));
    let mut replay = game;
    for mv in line {
        replay.play(mv).unwrap();
    }
    assert!(matches!(
        replay.status(),
        GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            ..
        })
    ));
}

#[test]
fn full_table_does_not_register_a_parent_of_an_unrecorded_child() {
    let [(root, check), _] = escape_entries();
    let parent = played(root.clone(), &[check]);
    let first = played(parent.clone(), &["1b2a"]);
    let later = played(parent.clone(), &["1b1a"]);
    assert_black_win(&mut first.clone(), "2d5a", WinReason::Mate);
    assert_black_win(&mut later.clone(), "2d5a", WinReason::Mate);
    let stop = AtomicBool::new(false);
    for (capacity, expected_later, expected_parent) in [(1, None, None), (3, Some(1), Some(2))] {
        let mut table = ReuseTable::with_max_entries(capacity).unwrap();
        bounded_reply_proof(
            &mut table,
            &root,
            Some(check),
            3,
            &mut ledger(&stop, 32),
            &mut Script(ESCAPE_MATES, Claim::Proof),
        );
        assert_eq!(record_at(&table, &first).remaining_plies(), Some(1));
        assert_eq!(record_at(&table, &later).remaining_plies(), expected_later);
        assert_eq!(
            record_at(&table, &parent).remaining_plies(),
            expected_parent
        );
    }
}

#[test]
fn article_31_a_frame_cannot_register_using_a_repeated_terminal_leaf() {
    // A game may start on a mated board. Retreat the lion and rook without
    // being adjudicated there, then reach that same board again in verification.
    let start = game(
        "10k1/9N2/12/11R/6B5/12/12/12/12/12/12/K11 w - 1",
        "L0,P0,R1,E2",
    );
    let root = played(
        start,
        &["2a1b", "3b5d", "1b2c", "1d3d", "2c2b", "5d5e5d", "2b1a"],
    );
    let parent = played(root.clone(), &["3d1d", "1a2a"]);
    let first_branch = played(root.clone(), &["3d1d", "1a2b"]);
    let rook_return = played(first_branch.clone(), &["1d2d", "2b1b"]);
    let earlier = played(rook_return.clone(), &["2d1d", "1b2a"]);
    assert_eq!(earlier.position(), parent.position());
    assert!(!is_repeat(&earlier));
    assert!(!is_repeat(&parent));
    let mut terminal = parent.clone();
    assert_eq!(
        terminal.play(mv(&parent, "5d3b")),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );
    assert!(is_repeat(&terminal));

    let fresh = Game::from_position(root.rules(), root.position().clone());
    let stop = AtomicBool::new(false);
    for (game, repeated) in [(&root, true), (&fresh, false)] {
        let mut began_detour = false;
        let mut parent_visits = 0;
        let mut advice = Scripted(|position: &Position, candidate| {
            if position == parent.position() && usi::parse(position, "5d3b").ok() == Some(candidate)
            {
                parent_visits += 1;
            }
            if !began_detour
                && position == first_branch.position()
                && usi::parse(position, "1d2d").ok() == Some(candidate)
            {
                began_detour = true;
                return Some((Claim::Proof, 1));
            }
            if position == rook_return.position() {
                return Script(&[("2d1d", 1)], Claim::Proof).advice_for(position, candidate);
            }
            Script(CONVERGENCE_ADVICE, Claim::Proof).advice_for(position, candidate)
        });
        let mut table = ReuseTable::with_max_entries(128).unwrap();
        let mut work = ledger(&stop, 2_000);
        let result = verify(
            &mut table,
            unbounded_request(game, Claim::Proof, 7, false, None),
            &mut work,
            &mut advice,
        );
        assert!(matches!(result, Verification::Passed(_)), "{result:?}");
        if repeated {
            assert_eq!(record_at(&table, &parent), Lookup::Miss);
            assert_eq!(parent_visits, 2);
            assert_eq!(work.stats.reuses(), 0);
        } else {
            assert_eq!(record_at(&table, &parent).remaining_plies(), Some(1));
            assert_eq!(parent_visits, 1);
            assert_eq!(work.stats.reuses(), 1);
        }
    }
}

#[test]
fn article_31_r1_unbounded_proof_restores_the_longest_line_through_a_reused_subtree() {
    let codes = "L0,P0,R1,E0,E1";
    let first = game(BOUNDARY, codes);
    let later = game("11k/9KI1/9R2/12/12/12/12/12/12/12/12/12 b - 1", codes);
    let defender = played(first.clone(), &["2c1c"]);
    assert_eq!(
        defender.position(),
        played(later.clone(), &["3c1c"]).position()
    );

    // The first reply ends the game immediately; staying on the first file forces another ply.
    assert_reply_order(&defender, &["1a2b", "1a1b", "1a2a"]);
    assert_black_win(&mut defender.clone(), "1a2b", WinReason::PieceExhaustion);
    let reply = mv(&defender, "1a1b");
    let mut child = played(defender.clone(), &["1a1b"]);
    let capture = mv(&child, "1c1b");
    assert_black_win(&mut child, "1c1b", WinReason::RoyalCapture);
    let capture_frame = played(defender.clone(), &["1a1b"]);

    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(8).unwrap();
    let mut work = ledger(&stop, 8);
    let check = mv(&first, "2c1c");
    let initial = verify(
        &mut table,
        unbounded_request(&first, Claim::Proof, 3, false, Some(check)),
        &mut work,
        &mut Known(&[]),
    );
    assert_eq!(passed(&initial).upper_bound_line, [check, reply, capture]);
    assert_eq!(record_at(&table, &capture_frame), Lookup::Miss);
    assert_eq!(
        record_at(&table, &defender),
        Lookup::Match {
            remaining_plies: 2,
            next_move: Some(reply),
        }
    );

    // One visit covers the entry check, but not a reply. The line must follow saved moves.
    let mut work = ledger(&stop, 1);
    let check = mv(&later, "3c1c");
    let reused = verify_tree(
        (&mut table).into(),
        true,
        unbounded_request(&later, Claim::Proof, 3, false, Some(check)),
        &mut work,
        &mut Known(&[]),
    );
    let reused = passed(&reused);
    assert_upper_bound(&later, reused, Color::Black, 3);
    assert_eq!(reused.upper_bound_line, [check, reply, capture]);
    assert_eq!(work.stats.reuses(), 1);
}

#[test]
fn an_ongoing_no_check_record_needs_the_extra_ply_when_reused() {
    // The white lions can capture the lone checker. In one branch the
    // white king retreats and returns first, so Black reaches the same
    // check four plies later.
    let root = game(
        "12/12/8n3/5N2k3/8n3/12/12/12/12/12/12/K11 b - 1",
        "L0,P0,R1,E1,E2",
    );
    let first = played(root.clone(), &["7d6e"]);
    let turn = played(root.clone(), &["7d6f"]);
    let next_turn = played(turn.clone(), &["4d3e", "6f5g"]);
    let later = played(next_turn.clone(), &["3e4d", "5g6e"]);
    assert_eq!(first.position(), later.position());
    let no_check = played(first.clone(), &["4e6e"]);
    assert_eq!(no_check.ply_count(), 2);
    assert_eq!(later.ply_count(), 5);

    struct Escape<'a> {
        first_retreat: &'a Position,
        returned_king: &'a Position,
    }

    impl Advice for Escape<'_> {
        fn lookup(
            &mut self,
            position: &mut Position,
            candidate: Move,
            _: u32,
        ) -> Option<(Claim, u32)> {
            use minase_core::PieceKind;

            if (position == self.first_retreat
                && usi::parse(position, "4d3e").ok() == Some(candidate))
                || (position == self.returned_king
                    && usi::parse(position, "3e4d").ok() == Some(candidate))
            {
                Some((Claim::Disproof, 1))
            } else if position.piece_at(candidate.to).is_some_and(|piece| {
                piece.color() == Some(Color::Black) && piece.kind() == Some(PieceKind::Lion)
            }) {
                Some((Claim::Disproof, 2))
            } else {
                None
            }
        }

        fn research(
            &mut self,
            _: Research<'_>,
            _: &mut Work<'_, '_, '_>,
        ) -> Option<(Claim, Option<Move>, bool)> {
            None
        }
    }

    let stop = AtomicBool::new(false);
    for cap in [6, 7] {
        let mut work = ledger(&stop, 2_000);
        let mut table = ReuseTable::with_max_entries(1).unwrap();
        let result = verify(
            &mut table,
            unbounded_request(&root, Claim::Disproof, cap, false, None),
            &mut work,
            &mut Escape {
                first_retreat: turn.position(),
                returned_king: next_turn.position(),
            },
        );
        assert!(passed(&result).disproof_line.is_empty());
        assert_eq!(record_at(&table, &first).remaining_plies(), Some(2));
        assert_eq!(record_at(&table, &no_check), Lookup::Miss);
        assert_eq!(work.stats.reuses(), u64::from(cap == 7));

        let mut work = ledger(&stop, 2_000);
        let result = verify(
            &mut table,
            bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, cap),
            &mut work,
            &mut Escape {
                first_retreat: turn.position(),
                returned_king: next_turn.position(),
            },
        );
        assert!(matches!(result, Verification::Passed(_)), "{result:?}");
        assert_eq!(work.stats.reuses(), 0);
        assert_eq!(record_at(&table, &first).remaining_plies(), Some(2));
    }
}

const CHECK_CYCLE: &str = "11k/12/12/10R1/12/12/12/12/12/12/12/K11 b - 1";
const CHECK_CYCLE_WITH_ENTRY: &str = "11k/12/12/9R2/12/12/12/12/12/12/12/K11 b - 1";
const CHECK_CYCLE_MOVES: &[&str] = &["2d1d", "1a2a", "1d2d", "2a1a"];
const CYCLE_REPLIES: &[(&str, u32)] = &[("1a2a", 1), ("2a1a", 1)];
const PROOF_CYCLE: &[&str; 5] = &["3d1d", "1a2a", "1d2d", "2a1a", "2d1d"];

#[test]
fn article_31_r1_proof_skips_a_shorter_known_return_to_play_a_known_mate() {
    let root = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E2");
    let checked = played(root.clone(), &PROOF_CYCLE[..1]);
    let before_return = played(root.clone(), &PROOF_CYCLE[..4]);
    let returned = played(before_return.clone(), &PROOF_CYCLE[4..]);
    assert_eq!(returned.position(), checked.position());
    let mut mated = before_return;
    assert_eq!(
        mated.play(mv(&mated, "5d3b")),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );

    // This covers the first replay and the alternatives, not another lap of the cycle.
    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&root, Claim::Proof, 20, false, None),
        &mut ledger(&AtomicBool::new(false), 18),
        &mut ProofCycleAdvice::new(&root, PROOF_CYCLE, CycleMate::Known("5d3b")),
    );
    assert!(
        matches!(result, Verification::Passed(Verified { root_move: Some(check), .. }) if check == mv(&root, PROOF_CYCLE[0])),
        "{result:?}"
    );
}

enum CycleMate<'a> {
    Known(&'a str),
    Researched {
        other_branches: &'a str,
        witness: Option<&'a str>,
    },
    Missing,
}

struct ProofCycleAdvice<'a> {
    checks: [(Position, Move); 3],
    mate: CycleMate<'a>,
    researched: bool,
}

impl<'a> ProofCycleAdvice<'a> {
    fn new(root: &Game, line: &[&str; 5], mate: CycleMate<'a>) -> Self {
        let checks = [0, 2, 4].map(|ply| {
            let turn = played(root.clone(), &line[..ply]);
            (turn.position().clone(), mv(&turn, line[ply]))
        });
        Self {
            checks,
            mate,
            researched: false,
        }
    }
}

impl Advice for ProofCycleAdvice<'_> {
    fn lookup(&mut self, position: &mut Position, candidate: Move, _: u32) -> Option<(Claim, u32)> {
        if self
            .checks
            .iter()
            .any(|(turn, check)| position == turn && candidate == *check)
        {
            return Some((Claim::Proof, 1));
        }
        let text = match self.mate {
            CycleMate::Known(text) => text,
            CycleMate::Researched { other_branches, .. }
                if self.checks.iter().all(|(turn, _)| position != turn) =>
            {
                other_branches
            }
            _ => return None,
        };
        Script(&[(text, 3)], Claim::Proof).advice_for(position, candidate)
    }

    fn research(
        &mut self,
        request: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        if request.ply != 4 || request.game.position() != &self.checks[2].0 {
            return None;
        }
        self.researched = true;
        match self.mate {
            CycleMate::Researched {
                witness: Some(text),
                ..
            } => Some((Claim::Proof, Some(mv(request.game, text)), false)),
            _ => None,
        }
    }
}

#[test]
fn article_31_r1_proof_can_research_a_mate_after_skipping_its_only_known_move() {
    // E1 makes the lion check nonterminal: direct confirmation alone cannot pass it.
    let root = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E1,E2");
    let mut checked = played(root.clone(), &PROOF_CYCLE[..4]);
    let mate = "5d3b";
    assert_eq!(checked.play(mv(&checked, mate)), Ok(GameStatus::Ongoing));

    // The reported line follows the first defence, not the cyclic branch.
    // Withhold the research witness and allow more visits to rule out the budget.
    for (witness, limit) in [(Some(mate), 64), (None, 256)] {
        let mut advice = ProofCycleAdvice::new(
            &root,
            PROOF_CYCLE,
            CycleMate::Researched {
                other_branches: mate,
                witness,
            },
        );
        let result = verify(
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Proof, 20, false, None),
            &mut ledger(&AtomicBool::new(false), limit),
            &mut advice,
        );
        assert!(advice.researched);
        if witness.is_some() {
            assert!(
                matches!(result, Verification::Passed(Verified { root_move: Some(check), height: 7, .. }) if check == mv(&root, PROOF_CYCLE[0])),
                "{result:?}"
            );
        } else {
            assert!(
                matches!(
                    result,
                    Verification::Incomplete(Failure {
                        reason: MateReason::NoWitness,
                        ..
                    })
                ),
                "{result:?}"
            );
        }
    }
}

#[test]
fn article_31_r1_skipped_returns_without_a_witness_are_not_contradictions() {
    for (sfen, line, has_alternatives) in [
        (CHECK_CYCLE_WITH_ENTRY, PROOF_CYCLE, true),
        (
            "10Lk/12/12/10+G1/12/12/12/12/12/12/12/12 b - 1",
            &["2d1d", "1a2b", "1d2d", "2b1a", "2d1d"],
            false,
        ),
    ] {
        let root = game(sfen, "L0,P0,R1,E1,E2");
        let before_return = played(root.clone(), &line[..4]);
        let returned = played(before_return.clone(), &line[4..]);
        assert_eq!(
            returned.position(),
            played(root.clone(), &line[..1]).position()
        );
        let returning_check = mv(&before_return, line[4]);
        let candidates = checking_moves(&before_return);
        if has_alternatives {
            assert!(candidates.iter().any(|&mv| mv != returning_check));
        } else {
            assert_eq!(candidates, [returning_check]);
        }

        let mut advice = ProofCycleAdvice::new(&root, line, CycleMate::Missing);
        let stop = AtomicBool::new(false);
        let mut work = ledger(&stop, 128);
        let result = verify(
            &mut ReuseTable::default(),
            unbounded_request(&root, Claim::Proof, 6, false, None),
            &mut work,
            &mut advice,
        );
        assert!(
            matches!(
                result,
                Verification::Incomplete(Failure {
                    reason: MateReason::NoWitness,
                    ..
                })
            ),
            "{sfen}: {result:?}"
        );
        assert_eq!(work.stats.contradictions(), 0);
        assert_eq!(advice.researched, has_alternatives);
    }
}

#[test]
fn article_31_proof_with_prior_history_r3_or_a_ply_bound_still_tries_the_shorter_return() {
    let fresh = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E2");
    let prior = played(
        game(
            &format!(
                "12/11k/{} w - 1",
                CONVERGENCE.strip_prefix("11k/12/").unwrap()
            ),
            "L0,P0,R1,E2",
        ),
        &["1b1a"],
    );
    assert_eq!(fresh.position(), prior.position());
    let r3 = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R3,E2");
    for (case, root, claim) in [
        ("pre-root history", &prior, VerifyClaim::UnboundedProof),
        ("R3", &r3, VerifyClaim::UnboundedProof),
        ("bounded proof", &fresh, VerifyClaim::BoundedProof),
    ] {
        let result = verify(
            &mut ReuseTable::default(),
            VerifyRequest {
                claim,
                ..unbounded_request(root, Claim::Proof, 20, false, None)
            },
            &mut ledger(&AtomicBool::new(false), 18),
            &mut ProofCycleAdvice::new(root, PROOF_CYCLE, CycleMate::Known("5d3b")),
        );
        assert!(
            matches!(
                result,
                Verification::Incomplete(Failure {
                    reason: MateReason::NodeBudget,
                    ..
                })
            ),
            "{case}: {result:?}"
        );
    }
}

#[test]
fn article_31_r1_proof_replays_a_defenders_return_to_an_ancestor() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let check = mv(&root, CHECK_CYCLE_MOVES[0]);
    let mut saw_check = 0;
    let mut advice = Scripted(|position: &Position, candidate| {
        if position == root.position() && candidate == check {
            saw_check += 1;
        }
        Script(&[("2d1d", 1), ("1d2d", 1)], Claim::Proof).advice_for(position, candidate)
    });
    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&root, Claim::Proof, 5, false, None),
        &mut ledger(&AtomicBool::new(false), 128),
        &mut advice,
    );
    assert!(
        matches!(
            result,
            Verification::Incomplete(Failure {
                reason: MateReason::MaxPly,
                ..
            })
        ),
        "{result:?}"
    );
    assert!(saw_check >= 2);
}

fn bounded_request(
    game: &Game,
    attacker: Color,
    claim: VerifyClaim,
    max_ply: u32,
) -> VerifyRequest<'_> {
    VerifyRequest {
        game,
        attacker,
        claim,
        max_ply,
        used_max_ply_cutoff: true,
        root_history_len: game.repetition_key_history().len(),
        prefer_escaping_reply: false,
        root_witness: None,
        disproof_line: None,
    }
}

// Two distant rooks supply several checks without trapping White's king.
// E1 lets the verifier see a reply to a check rather than adjudicating mate.
const DISPROOF_LINE_ROOKS: &str = "11k/12/12/12/9R2/12/12/12/12/4R7/12/K11";

struct LineAdvice<L, R> {
    lookup: L,
    research: R,
}

impl<L, R> Advice for LineAdvice<L, R>
where
    L: FnMut(&Position, Move, u32) -> Option<(Claim, u32)>,
    R: FnMut(Research<'_>) -> Option<Move>,
{
    fn lookup(
        &mut self,
        position: &mut Position,
        candidate: Move,
        remaining: u32,
    ) -> Option<(Claim, u32)> {
        (self.lookup)(position, candidate, remaining)
    }

    fn research(
        &mut self,
        request: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        (self.research)(request).map(|mv| (Claim::Disproof, Some(mv), false))
    }
}

fn recorded_disproof(
    root: &Game,
    limit: u32,
    line: DisproofLine<'_>,
    advice: &mut dyn Advice,
) -> Verification {
    verify(
        &mut ReuseTable::default(),
        VerifyRequest {
            disproof_line: Some(line),
            ..bounded_request(root, Color::Black, VerifyClaim::BoundedDisproof, limit)
        },
        &mut ledger(&AtomicBool::new(false), 2_000),
        advice,
    )
}

fn checking_moves(game: &Game) -> Vec<Move> {
    game.legal_moves()
        .into_iter()
        .filter(|&candidate| {
            let mut child = game.clone();
            child.play(candidate).unwrap();
            is_attack_after_play(&child, Color::Black)
        })
        .collect()
}

fn safe_reply(game: &Game) -> Move {
    game.legal_moves()
        .into_iter()
        .find(|&reply| {
            let mut child = game.clone();
            child.play(reply) == Ok(GameStatus::Ongoing) && !child.can_capture_last_royal()
        })
        .expect("the fixture must allow an escape from check")
}

#[test]
fn articles_21_and_22_disproof_line_replaces_a_longer_rejected_or_incomplete_reply() {
    let root = game(
        "12/9Rk1/11K/12/12/12/12/12/12/12/12/r11 w - 1",
        "L0,P0,R1,E0,E1",
    );
    let first = mv(&root, "2b1a");
    let escape = mv(&root, "2b3b");
    assert!(matches!(
        root.clone().play(escape),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::PieceExhaustion,
        }))
    ));
    let attacking = played(root.clone(), &["2b1a"]);
    let marker = mv(&attacking, "3b3a");
    let checked = played(attacking.clone(), &["3b3a"]);

    for replay_replies in [true, false] {
        let checked_lookups = std::cell::Cell::new(0);
        let mut advice = LineAdvice {
            lookup: |position: &Position, candidate, remaining| {
                if position == root.position() {
                    match candidate {
                        mv if mv == first => return Some((Claim::Disproof, 1)),
                        mv if mv == escape => return Some((Claim::Disproof, 2)),
                        _ => {}
                    }
                }
                if position == attacking.position() && candidate == marker {
                    return Some((Claim::Proof, 1));
                }
                if position == checked.position() {
                    checked_lookups.set(checked_lookups.get() + 1);
                    assert_eq!(remaining, 1);
                    return replay_replies.then_some((Claim::Disproof, 0));
                }
                None
            },
            research: |_: Research<'_>| None,
        };

        // Verify the first reply in isolation as well: it cannot justify the disproof.
        let failed_branch = recorded_disproof(
            &attacking,
            3,
            DisproofLine {
                root_attacker_move: Some(marker),
                upper_bound_line: None,
            },
            &mut advice,
        );
        if replay_replies {
            assert!(
                matches!(failed_branch, Verification::Rejected(_)),
                "{failed_branch:?}"
            );
        } else {
            assert!(
                matches!(
                    failed_branch,
                    Verification::Incomplete(Failure {
                        reason: MateReason::NoWitness,
                        ..
                    })
                ),
                "{failed_branch:?}"
            );
        }
        checked_lookups.set(0);

        let result = recorded_disproof(
            &root,
            4,
            DisproofLine {
                root_attacker_move: None,
                upper_bound_line: None,
            },
            &mut advice,
        );
        assert_eq!(passed(&result).disproof_line, [escape]);
        assert!(
            matches!(result, Verification::Passed(Verified { root_move: Some(mv), .. }) if mv == escape)
        );
        assert!(
            checked_lookups.get() > 0,
            "the failing reply must reach the marked check"
        );
    }
}

#[test]
fn disproof_line_records_a_direct_reply_that_leaves_no_check() {
    let root = game(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "L0,P0,R1,E1,E2",
    );
    let check = mv(&root, "3l2k");
    let checked = played(root.clone(), &["3l2k"]);
    let escape = checked
        .legal_moves()
        .into_iter()
        .find(|&reply| {
            let mut child = checked.clone();
            child.play(reply) == Ok(GameStatus::Ongoing) && checking_moves(&child).is_empty()
        })
        .expect("the fixture must have a reply that leaves no check");
    let result = recorded_disproof(
        &root,
        4,
        DisproofLine {
            root_attacker_move: Some(check),
            upper_bound_line: None,
        },
        &mut Script(&[], Claim::Disproof),
    );
    assert_eq!(passed(&result).disproof_line, [check, escape]);
}

#[test]
fn disproof_line_records_a_researched_reply_that_direct_replay_would_defer() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let check = mv(&root, "2d1d");
    let checked = played(root.clone(), &["2d1d"]);
    let reply = mv(&checked, "1a2a");
    let continuing = played(checked.clone(), &["1a2a"]);
    assert!(!checking_moves(&continuing).is_empty());
    for researched in [false, true] {
        let result = recorded_disproof(
            &root,
            3,
            DisproofLine {
                root_attacker_move: Some(check),
                upper_bound_line: None,
            },
            &mut LineAdvice {
                lookup: |_: &Position, _, _| None,
                research: |request: Research<'_>| {
                    researched.then(|| {
                        if request.game.same_state(&checked) {
                            reply
                        } else {
                            safe_reply(request.game)
                        }
                    })
                },
            },
        );
        if researched {
            assert_eq!(passed(&result).disproof_line, [check, reply]);
        } else {
            assert!(
                matches!(
                    result,
                    Verification::Incomplete(Failure {
                        reason: MateReason::NoWitness,
                        ..
                    })
                ),
                "{result:?}"
            );
        }
    }
}

#[test]
fn disproof_line_keeps_only_the_selected_root_check_among_replayed_siblings() {
    let root = game(&format!("{DISPROOF_LINE_ROOKS} b - 1"), "L0,P0,R1,E1,E2");
    let checks = checking_moves(&root);
    assert!(checks.len() >= 3);
    let selected = checks[1];
    let checked = |check| {
        let mut child = root.clone();
        assert_eq!(child.play(check), Ok(GameStatus::Ongoing));
        child
    };
    let positions: Vec<_> = checks.iter().copied().map(checked).collect();
    let replies: Vec<_> = positions.iter().map(safe_reply).collect();
    let run = |missing| {
        recorded_disproof(
            &root,
            5,
            DisproofLine {
                root_attacker_move: Some(selected),
                upper_bound_line: None,
            },
            &mut Scripted(|position: &Position, candidate| {
                if position.side_to_move() == Color::Black {
                    return None;
                }
                if let Some(index) = positions
                    .iter()
                    .position(|game| game.position() == position)
                {
                    return (Some(index) != missing && candidate == replies[index])
                        .then_some((Claim::Disproof, 0));
                }
                let game = Game::from_position(root.rules(), position.clone());
                (candidate == safe_reply(&game)).then_some((Claim::Disproof, 0))
            }),
        )
    };
    assert_eq!(passed(&run(None)).disproof_line, [selected, replies[1]]);
    // Without advice, these siblings still need to be verified: every reply
    // leaves the game ongoing and a check available to play next.
    for sibling in [0, 2] {
        let checked = &positions[sibling];
        let replies = checked.legal_moves();
        assert!(!replies.is_empty());
        assert!(replies.into_iter().all(|reply| {
            let mut child = checked.clone();
            child.play(reply) == Ok(GameStatus::Ongoing) && !checking_moves(&child).is_empty()
        }));
        assert_eq!(
            run(Some(sibling)),
            Verification::Incomplete(Failure {
                reason: MateReason::NoWitness,
                key: position_key(checked.position()),
            }),
            "missing advice on sibling {sibling}"
        );
    }
}

#[test]
fn disproof_line_uses_the_shallowest_proof_in_generation_order_only_above_two_plies() {
    let root = game(&format!("{DISPROOF_LINE_ROOKS} w - 1"), "L0,P0,R1,E1,E2");
    let reply = mv(&root, "1a2a");
    let attacking = played(root.clone(), &["1a2a"]);
    let checks = checking_moves(&attacking);
    let &[taller, selected, tied, disproof, ..] = checks.as_slice() else {
        panic!("the fixture must provide at least four checks");
    };
    let positions: Vec<_> = checks
        .iter()
        .map(|&check| {
            let mut child = attacking.clone();
            assert_eq!(child.play(check), Ok(GameStatus::Ongoing));
            child
        })
        .collect();
    let replies: Vec<_> = positions.iter().map(safe_reply).collect();
    for (limit, expected_line, expect_replays) in [
        (4, &[reply, selected, replies[1]][..], checks.as_slice()),
        (3, &[reply][..], &[]),
    ] {
        let mut marker_lookups = Vec::new();
        let mut replayed_checks = Vec::new();
        let result = recorded_disproof(
            &root,
            limit,
            DisproofLine {
                root_attacker_move: None,
                upper_bound_line: None,
            },
            &mut LineAdvice {
                lookup: |position: &Position, candidate, remaining| {
                    if position == root.position() {
                        return (candidate == reply).then_some((Claim::Disproof, 0));
                    }
                    if position.side_to_move() == Color::Black {
                        marker_lookups.push((
                            position == attacking.position(),
                            candidate,
                            remaining,
                        ));
                        return match candidate {
                            mv if mv == disproof => Some((Claim::Disproof, 0)),
                            mv if mv == selected || mv == tied => Some((Claim::Proof, 1)),
                            mv if mv == taller => Some((Claim::Proof, 2)),
                            _ => None,
                        }
                        .filter(|_| remaining == limit - 1);
                    }
                    let index = positions
                        .iter()
                        .position(|game| game.position() == position)
                        .unwrap();
                    (candidate == replies[index]).then(|| {
                        if limit == 4 {
                            replayed_checks.push(checks[index]);
                        }
                        (Claim::Disproof, 0)
                    })
                },
                research: |_: Research<'_>| None,
            },
        );
        assert_eq!(
            passed(&result).disproof_line,
            expected_line,
            "limit {limit}"
        );
        let move_key = |mv: &Move| {
            (
                mv.from.raw(),
                mv.mid.map(|square| square.raw()),
                mv.to.raw(),
                mv.promote,
            )
        };
        let mut expected_lookups: Vec<_> = expect_replays
            .iter()
            .map(|&check| (true, check, 3))
            .collect();
        let lookup_key =
            |&(matches, mv, remaining): &(bool, Move, u32)| (matches, move_key(&mv), remaining);
        marker_lookups.sort_unstable_by_key(lookup_key);
        expected_lookups.sort_unstable_by_key(lookup_key);
        assert_eq!(marker_lookups, expected_lookups, "limit {limit}");
        let mut expected_replays = expect_replays.to_vec();
        replayed_checks.sort_unstable_by_key(move_key);
        expected_replays.sort_unstable_by_key(move_key);
        assert_eq!(replayed_checks, expected_replays, "limit {limit}");
    }
}

#[test]
fn disproof_line_uses_the_upper_bound_only_with_a_matching_prefix_and_no_proof() {
    let root = game(&format!("{DISPROOF_LINE_ROOKS} b - 1"), "L0,P0,R1,E1,E2");
    let check = mv(&root, "8j1j");
    let other_check = mv(&root, "8j8a");
    let checked = played(root.clone(), &["8j1j"]);
    let reply = mv(&checked, "1a2a");
    let other_reply = mv(&checked, "1a2b");
    let attacking = played(checked.clone(), &["1a2a"]);
    let upper_marker = mv(&attacking, "3e2e");
    let proof_marker = mv(&attacking, "3e3a");
    for prefix in [["8j1j", "1a2a"], ["8j8a", "1a2a"], ["8j1j", "1a2b"]] {
        assert!(checking_moves(&played(root.clone(), &prefix)).contains(&upper_marker));
    }
    for (limit, prefix, proof, expected_marker) in [
        (5, [check, reply], false, Some(upper_marker)),
        (5, [other_check, reply], false, None),
        (5, [check, other_reply], false, None),
        (5, [check, reply], true, Some(proof_marker)),
        (4, [check, reply], false, None),
    ] {
        let result = recorded_disproof(
            &root,
            limit,
            DisproofLine {
                root_attacker_move: Some(check),
                upper_bound_line: Some(&[prefix[0], prefix[1], upper_marker]),
            },
            &mut LineAdvice {
                lookup: |position: &Position, candidate, remaining| {
                    if position.side_to_move() == Color::Black {
                        assert_eq!(position, attacking.position());
                        assert_eq!(remaining, 3);
                        assert_eq!(limit, 5);
                        return (proof && candidate == proof_marker).then_some((Claim::Proof, 1));
                    }
                    let reply = if position == checked.position() {
                        reply
                    } else {
                        let game = Game::from_position(root.rules(), position.clone());
                        safe_reply(&game)
                    };
                    (candidate == reply).then_some((Claim::Disproof, 0))
                },
                research: |_: Research<'_>| panic!("every defending position has an advised reply"),
            },
        );
        if let Some(marker) = expected_marker {
            let mut child = attacking.clone();
            assert_eq!(child.play(marker), Ok(GameStatus::Ongoing));
            assert_eq!(
                passed(&result).disproof_line,
                [check, reply, marker, safe_reply(&child)]
            );
        } else {
            assert_eq!(passed(&result).disproof_line, [check, reply]);
        }
    }
}

#[test]
fn recording_a_disproof_line_does_not_change_the_verdict_or_root_reply() {
    let root = game(&format!("{DISPROOF_LINE_ROOKS} w - 1"), "L0,P0,R1,E1,E2");
    let reply = mv(&root, "1a2a");
    let attacking = played(root.clone(), &["1a2a"]);
    let marker = mv(&attacking, "3e2e");
    let checked = played(attacking, &["3e2e"]);
    let line = DisproofLine {
        root_attacker_move: None,
        upper_bound_line: None,
    };
    for request in [None, Some(line)] {
        let result = verify(
            &mut ReuseTable::default(),
            VerifyRequest {
                disproof_line: request,
                ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 4)
            },
            &mut ledger(&AtomicBool::new(false), 2_000),
            &mut LineAdvice {
                lookup: |position: &Position, candidate, _| {
                    if position == root.position() {
                        (candidate == reply).then_some((Claim::Disproof, 0))
                    } else if position.side_to_move() == Color::Black {
                        assert!(
                            request.is_some(),
                            "unrecorded disproof must not look up attacker moves"
                        );
                        (candidate == marker).then_some((Claim::Proof, 1))
                    } else {
                        let game = Game::from_position(root.rules(), position.clone());
                        (candidate == safe_reply(&game)).then_some((Claim::Disproof, 0))
                    }
                },
                research: |_: Research<'_>| panic!("every defending position has an advised reply"),
            },
        );
        let Verification::Passed(verified) = result else {
            panic!("{result:?}");
        };
        assert_eq!(verified.root_move, Some(reply));
        if request.is_some() {
            assert_eq!(
                verified.disproof_line,
                [reply, marker, safe_reply(&checked)]
            );
        } else {
            assert!(verified.disproof_line.is_empty());
        }
    }
}

#[test]
fn bounded_proof_ignores_a_disproof_line_request() {
    let root = game(BOUNDARY, "L0,P0,R1,E2");
    let mate = mv(&root, "2c1c");
    let result = verify(
        &mut ReuseTable::default(),
        VerifyRequest {
            disproof_line: Some(DisproofLine {
                root_attacker_move: Some(mate),
                upper_bound_line: None,
            }),
            ..bounded_request(&root, Color::Black, VerifyClaim::BoundedProof, 1)
        },
        &mut ledger(&AtomicBool::new(false), 8),
        &mut Known(&[(mate, 0)]),
    );
    let Verification::Passed(verified) = result else {
        panic!("{result:?}");
    };
    assert_eq!(verified.root_move, Some(mate));
    assert_eq!(verified.upper_bound_line, [mate]);
    assert!(verified.disproof_line.is_empty());
}

#[test]
fn articles_8_and_21_first_escape_at_the_cutoff_takes_priority_over_advice() {
    for (sfen, codes) in [
        (
            "11k/12/11Q/9R2/12/12/12/12/12/12/12/12 w - 1",
            "L0,P0,R1,E2",
        ),
        (
            "11k/11+e/10N1/12/12/12/12/12/12/12/12/K11 w - 1",
            "L0,P0,R1,E1,E2",
        ),
    ] {
        let root = game(sfen, codes);
        let replies = root.legal_moves();
        let allows_capture = |reply| {
            let mut child = root.clone();
            assert_eq!(child.play(reply), Ok(GameStatus::Ongoing));
            child.can_capture_last_royal()
        };
        let witness = replies
            .iter()
            .copied()
            .find(|&reply| allows_capture(reply))
            .unwrap();
        let expected = replies
            .iter()
            .copied()
            .find(|&reply| !allows_capture(reply))
            .unwrap();
        let witness_text = usi::text_generated(root.position(), witness);
        let stop = AtomicBool::new(false);
        let mut work = ledger(&stop, 32);
        let result = verify(
            &mut ReuseTable::default(),
            VerifyRequest {
                prefer_escaping_reply: true,
                root_witness: Some(witness),
                ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 1)
            },
            &mut work,
            &mut Script(&[(&witness_text, 1)], Claim::Disproof),
        );
        assert!(
            matches!(result, Verification::Passed(Verified { root_move: Some(reply), .. }) if reply == expected),
            "{result:?}"
        );
    }
}

fn is_attack_after_play(child: &Game, attacker: Color) -> bool {
    // Article 8: the post-move board must allow a single capture of all
    // defending royals, unless this move has already captured the last one.
    let child_position = child.position();
    let royals = child_position.royal_pieces(attacker.opposite());
    if royals.is_empty() {
        return matches!(child.result(), Some(GameResult::Win {
            winner, reason: WinReason::RoyalCapture,
        }) if winner == attacker);
    }
    let mut attack_position = child_position.clone();
    // The capture is hypothetical: give the attacker the move again.
    attack_position.make_null_move();
    let mut moves = Vec::new();
    MoveGenerator::new(child.rules().moves).generate_moves(&attack_position, &mut moves);
    moves.into_iter().any(|mv| {
        let captured = attack_position.captured_squares(mv);
        royals
            .into_iter()
            .all(|royal| captured.contains(&Some(royal)))
    })
}

fn assert_upper_bound(game: &Game, verified: &Verified, attacker: Color, height: u32) {
    assert_eq!(verified.height, height);
    assert_eq!(verified.upper_bound_line.len(), height as usize);
    let mut game = game.clone();
    for (ply, &mv) in verified.upper_bound_line.iter().enumerate() {
        let attacking = game.position().side_to_move() == attacker;
        let status = game.play(mv).unwrap();
        if attacking {
            assert!(is_attack_after_play(&game, attacker));
        }
        if ply + 1 == height as usize {
            assert!(
                matches!(status, GameStatus::Finished(GameResult::Win { winner, .. }) if winner == attacker)
            );
        } else {
            assert_eq!(status, GameStatus::Ongoing);
        }
    }
}

#[test]
fn article_32_e1_upper_bound_chooses_a_longest_reply_and_works_without_records() {
    let stop = AtomicBool::new(false);
    for (rule, capacity) in [("R1", 128), ("R1", 0), ("R2", 128)] {
        let root = game(
            &format!("{CONVERGENCE} b - 1"),
            &format!("L0,P0,{rule},E1,E2"),
        );
        let mut work = ledger(&stop, 2_000);
        let mut table = ReuseTable::with_max_entries(capacity).unwrap();
        let result = verify(
            &mut table,
            bounded_request(&root, Color::Black, VerifyClaim::BoundedProof, 5),
            &mut work,
            &mut Script(CONVERGENCE_ADVICE, Claim::Proof),
        );
        let Verification::Passed(verified) = result else {
            panic!("{result:?}");
        };
        assert_upper_bound(&root, &verified, Color::Black, 5);
        let checked = played(root, &["3d1d"]);
        assert_eq!(verified.upper_bound_line[1], mv(&checked, "1a2b"), "{rule}");
        assert_eq!(work.stats.reuses(), 0);
    }
}

#[test]
fn articles_21_and_22_upper_bound_skips_a_shorter_first_reply_and_keeps_the_first_tie() {
    // 1a2b takes the go-between and leaves only the rook. E0 awards
    // Black the win on that reply; every other reply needs a royal capture.
    let root = played(game(BOUNDARY, "L0,P0,R1,E0,E1"), &["2c1c"]);
    let replies = root.legal_moves();
    let short = mv(&root, "1a2b");
    assert_eq!(replies[0], short);
    assert!(replies.len() >= 3);
    for &reply in &replies {
        let mut after = root.clone();
        let status = after.play(reply).unwrap();
        if reply == short {
            assert_eq!(
                status,
                GameStatus::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::PieceExhaustion,
                })
            );
        } else {
            assert_eq!(status, GameStatus::Ongoing);
            assert!(after.can_capture_last_royal());
        }
    }
    let stop = AtomicBool::new(false);
    let result = verify(
        &mut ReuseTable::default(),
        bounded_request(&root, Color::Black, VerifyClaim::BoundedProof, 2),
        &mut ledger(&stop, 16),
        &mut Known(&[]),
    );
    let Verification::Passed(verified) = result else {
        panic!("{result:?}");
    };
    assert_upper_bound(&root, &verified, Color::Black, 2);
    assert_eq!(verified.upper_bound_line[0], replies[1]);
    assert_eq!(verified.root_move, None);
}

#[test]
fn article_32_e1_reused_defender_record_keeps_the_first_equal_reply() {
    let codes = "L0,P0,R1,E1,E2";
    let root = game(BOUNDARY, codes);
    let alternative = game("11k/9KI1/9R2/12/12/12/12/12/12/12/12/12 b - 1", codes);
    let parent = played(root.clone(), &["2c1c"]);
    let via_alternative = played(alternative.clone(), &["3c1c"]);
    assert_eq!(parent.position(), via_alternative.position());
    let replies = parent.legal_moves();
    assert!(replies.len() >= 2);
    for &reply in &replies {
        let mut child = parent.clone();
        assert_eq!(child.play(reply).unwrap(), GameStatus::Ongoing);
        assert!(child.can_capture_last_royal());
    }

    let stop = AtomicBool::new(false);
    let mut reuse = ReuseTable::with_max_entries(8).unwrap();
    for (game, check, expected_reuses) in [(&root, "2c1c", 0), (&alternative, "3c1c", 1)] {
        let mut work = ledger(&stop, 32);
        let result = verify_tree(
            (&mut reuse).into(),
            true,
            VerifyRequest {
                root_witness: Some(mv(game, check)),
                ..bounded_request(game, Color::Black, VerifyClaim::BoundedProof, 3)
            },
            &mut work,
            &mut Known(&[]),
        );
        let Verification::Passed(verified) = result else {
            panic!("{result:?}");
        };
        assert_upper_bound(game, &verified, Color::Black, 3);
        assert_eq!(verified.upper_bound_line[1], replies[0]);
        assert_eq!(work.stats.reuses(), expected_reuses);
    }
}

#[test]
fn article_32_e1_replayed_child_and_reused_parent_follow_different_witnesses() {
    let codes = "L0,P0,R1,E1,E2";
    let root = game("3k8/12/12/N1R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let alternative = game("3k8/12/N11/2R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let parent = played(root.clone(), &["12d11b"]);
    let other_path = played(alternative.clone(), &["12c11b"]);
    assert_eq!(parent.position(), other_path.position());
    let saved_reply = mv(&parent, "9a8a");
    let replay_reply = mv(&parent, "9a8b");
    let replies = parent.legal_moves();
    assert!(
        replies.iter().position(|&mv| mv == replay_reply).unwrap()
            < replies.iter().position(|&mv| mv == saved_reply).unwrap()
    );
    let converged = played(parent.clone(), &["9a8a"]);
    let earlier = played(parent.clone(), &["9a8b"]);
    let stop = AtomicBool::new(false);
    let mut reuse = ReuseTable::with_max_entries(128).unwrap();

    // Establish a real five-ply record for C while P is still the root.
    let script = [("12d10b", 2), ("11b9c", 3)];
    let mut advice = Scripted(|position: &Position, candidate| {
        if position == converged.position() && usi::parse(position, "7h8h").ok() == Some(candidate)
        {
            Some((Claim::Proof, 1))
        } else {
            Script(&script, Claim::Proof).advice_for(position, candidate)
        }
    });
    let initial = verify(
        &mut reuse,
        bounded_request(&parent, Color::Black, VerifyClaim::BoundedProof, 6),
        &mut ledger(&stop, 2_000),
        &mut advice,
    );
    assert!(matches!(initial, Verification::Passed(_)), "{initial:?}");
    assert_eq!(
        record_at(&reuse, &converged),
        Lookup::Match {
            remaining_plies: 5,
            next_move: Some(mv(&converged, "7h8h")),
        }
    );
    assert_eq!(record_at(&reuse, &earlier).remaining_plies(), Some(3));
    assert_eq!(record_at(&reuse, &parent), Lookup::Miss);

    // With three plies left at C its five-ply record does not fit. The
    // earlier 9a8b reply wins the replay-height tie, but only 9a8a leads
    // to the five-ply record that P must use for its own saved witness.
    let mut replayed_convergence = false;
    let first = verify_tree(
        (&mut reuse).into(),
        true,
        VerifyRequest {
            root_witness: Some(mv(&root, "12d11b")),
            ..bounded_request(&root, Color::Black, VerifyClaim::BoundedProof, 5)
        },
        &mut ledger(&stop, 2_000),
        &mut Scripted(|position: &Position, candidate| {
            if position == root.position() {
                None
            } else {
                if position == converged.position()
                    && usi::parse(position, "11b9c").ok() == Some(candidate)
                {
                    replayed_convergence = true;
                }
                Script(&script, Claim::Proof).advice_for(position, candidate)
            }
        }),
    );
    let Verification::Passed(replayed) = first else {
        panic!("{first:?}");
    };
    assert_upper_bound(&root, &replayed, Color::Black, 5);
    assert!(replayed_convergence);
    assert_eq!(replayed.upper_bound_line[1], replay_reply);
    assert_eq!(record_at(&reuse, &parent).remaining_plies(), Some(6));

    let mut work = ledger(&stop, 1);
    let second = verify_tree(
        (&mut reuse).into(),
        true,
        VerifyRequest {
            root_witness: Some(mv(&alternative, "12c11b")),
            ..bounded_request(&alternative, Color::Black, VerifyClaim::BoundedProof, 7)
        },
        &mut work,
        &mut Known(&[]),
    );
    let Verification::Passed(reused) = second else {
        panic!("{second:?}");
    };
    assert_upper_bound(&alternative, &reused, Color::Black, 7);
    assert_eq!(reused.upper_bound_line[1], saved_reply);
    assert_eq!(reused.upper_bound_line[2], mv(&converged, "7h8h"));
    assert_eq!(work.stats.reuses(), 1);
}

// White's king on 1b can take the gold on 2c, allowing an E0 win,
// stay in reach of Black's pieces, or escape to either square on rank a.
const ESCAPE_REPLIES: &str = "12/11k/10G1/10QK/12/12/12/12/12/12/12/12 w - 1";
const ESCAPE_MATES: &[(&str, u32)] = &[("2d5a", 0)];

fn assert_reply_order(game: &Game, replies: &[&str]) {
    let mut legal = game.legal_moves().into_iter();
    assert!(
        replies
            .iter()
            .all(|reply| legal.any(|m| m == mv(game, reply))),
        "expected replies in generation order: {replies:?}"
    );
}

fn assert_black_win(game: &mut Game, text: &str, reason: WinReason) {
    assert_eq!(
        game.play(mv(game, text)),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason,
        })),
        "{text}"
    );
}

fn assert_escape_mates(game: &Game, reply: &str, mate: &str) -> Game {
    let mut child = played(game.clone(), &[reply]);
    assert!(!child.can_capture_last_royal(), "{reply}");
    assert_black_win(&mut child, mate, WinReason::Mate);
    child
}

fn bounded_reply_proof(
    table: &mut ReuseTable,
    root: &Game,
    check: Option<&str>,
    cap: u32,
    work: &mut Work<'_, '_, '_>,
    advice: &mut dyn Advice,
) -> Verified {
    let result = verify_tree(
        table.into(),
        true,
        VerifyRequest {
            root_witness: check.map(|text| mv(root, text)),
            ..bounded_request(root, Color::Black, VerifyClaim::BoundedProof, cap)
        },
        work,
        advice,
    );
    let Verification::Passed(verified) = result else {
        panic!("{result:?}");
    };
    assert_eq!(work.stats.contradictions(), 0);
    assert_upper_bound(root, &verified, Color::Black, cap);
    verified
}

#[test]
fn articles_8_21_and_22_upper_bound_prefers_the_first_escape_over_capture() {
    let defender = game(ESCAPE_REPLIES, "L0,P0,R1,E0");
    assert_reply_order(&defender, &["1b2c", "1b1c", "1b2a", "1b1a"]);
    assert_black_win(&mut defender.clone(), "1b2c", WinReason::PieceExhaustion);
    assert_black_win(
        &mut played(defender.clone(), &["1b1c"]),
        "2d1c",
        WinReason::RoyalCapture,
    );
    for reply in ["1b2a", "1b1a"] {
        assert_escape_mates(&defender, reply, "2d5a");
    }

    let verified = bounded_reply_proof(
        &mut ReuseTable::default(),
        &defender,
        None,
        2,
        &mut ledger(&AtomicBool::new(false), 32),
        &mut Script(ESCAPE_MATES, Claim::Proof),
    );
    assert_eq!(
        verified.upper_bound_line,
        [
            mv(&defender, "1b2a"),
            mv(&played(defender, &["1b2a"]), "2d5a")
        ]
    );
}

#[test]
fn articles_8_and_21_upper_bound_keeps_an_escape_generated_before_capture() {
    let defender = game(
        "9K1R/11k/12/11R/12/12/12/12/12/12/12/12 w - 1",
        "L0,P0,R1,E0",
    );
    assert_reply_order(&defender, &["1b2c", "1b1c"]);
    assert_escape_mates(&defender, "1b2c", "1a1c");
    assert_black_win(
        &mut played(defender.clone(), &["1b1c"]),
        "1d1c",
        WinReason::RoyalCapture,
    );

    let verified = bounded_reply_proof(
        &mut ReuseTable::default(),
        &defender,
        None,
        2,
        &mut ledger(&AtomicBool::new(false), 32),
        &mut Script(&[("1a1c", 0)], Claim::Proof),
    );
    assert_eq!(
        verified.upper_bound_line,
        [
            mv(&defender, "1b2c"),
            mv(&played(defender, &["1b2c"]), "1a1c")
        ]
    );
}

fn escape_entries() -> [(Game, &'static str); 2] {
    [
        ("12/11k/9G2/10QK/12/12/12/12/12/12/12/12 b - 1", "3c2c"),
        ("12/11k/12/9GQK/12/12/12/12/12/12/12/12 b - 1", "3d2c"),
    ]
    .map(|(sfen, check)| (game(sfen, "L0,P0,R1,E0"), check))
}

#[test]
fn article_31_r1_reused_defender_suffix_restores_the_escape() {
    let [(first, first_check), (later, later_check)] = escape_entries();
    let defender = played(first.clone(), &[first_check]);
    assert_reply_order(&defender, &["1b2c", "1b1c", "1b2a", "1b1a"]);
    assert_eq!(
        defender.position(),
        played(later.clone(), &[later_check]).position()
    );
    let reply = mv(&defender, "1b2a");
    let mate = mv(&played(defender, &["1b2a"]), "2d5a");

    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(8).unwrap();
    let mut work = ledger(&stop, 32);
    let initial = bounded_reply_proof(
        &mut table,
        &first,
        Some(first_check),
        3,
        &mut work,
        &mut Script(ESCAPE_MATES, Claim::Proof),
    );
    assert_eq!(
        initial.upper_bound_line,
        [mv(&first, first_check), reply, mate]
    );
    assert_eq!(work.stats.reuses(), 0);

    // There is only time for the entry check; the rest must come from saved witnesses.
    let mut work = ledger(&stop, 1);
    let reused = bounded_reply_proof(
        &mut table,
        &later,
        Some(later_check),
        3,
        &mut work,
        &mut Known(&[]),
    );
    assert_eq!(
        reused.upper_bound_line,
        [mv(&later, later_check), reply, mate]
    );
    assert_eq!(work.stats.reuses(), 1);
}

#[test]
fn article_31_r1_two_reused_escapes_outrank_a_replayed_capture() {
    let defender = game(ESCAPE_REPLIES, "L0,P0,R1,E0");
    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(8).unwrap();
    bounded_reply_proof(
        &mut table,
        &defender,
        None,
        2,
        &mut ledger(&stop, 32),
        &mut Script(ESCAPE_MATES, Claim::Proof),
    );

    let mut work = ledger(&stop, 32);
    let reused = bounded_reply_proof(&mut table, &defender, None, 2, &mut work, &mut Known(&[]));
    assert_eq!(work.stats.reuses(), 2);
    assert_eq!(
        reused.upper_bound_line,
        [
            mv(&defender, "1b2a"),
            mv(&played(defender, &["1b2a"]), "2d5a")
        ]
    );
}

#[test]
fn article_31_r1_escape_tie_compares_replayed_and_saved_heights_independently() {
    let [(first, first_check), (later, later_check)] = escape_entries();
    let defender = played(first.clone(), &[first_check]);
    assert_reply_order(&defender, &["1b2c", "1b1c", "1b2a", "1b1a"]);
    let first_escape = played(defender.clone(), &["1b2a"]);
    let second_escape = played(defender.clone(), &["1b1a"]);
    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(16).unwrap();

    // Before recording the defender, save a longer win for the second escape.
    let mut advice = Scripted(|position: &Position, candidate| {
        let script: &[(&str, u32)] = if position == second_escape.position() {
            &[("2d4d", 2)]
        } else {
            &[("2d5a", 0), ("4d2b", 0)]
        };
        Script(script, Claim::Proof).advice_for(position, candidate)
    });
    bounded_reply_proof(
        &mut table,
        &defender,
        None,
        4,
        &mut ledger(&stop, 32),
        &mut advice,
    );
    assert_eq!(record_at(&table, &first_escape).remaining_plies(), Some(1));
    assert_eq!(
        record_at(&table, &second_escape),
        Lookup::Match {
            remaining_plies: 3,
            next_move: Some(mv(&second_escape, "2d4d")),
        }
    );
    assert_eq!(record_at(&table, &defender), Lookup::Miss);

    // The three-ply record does not fit. Both escapes now pass in one ply,
    // so replay keeps the first, but the saved witness must follow the second.
    let replayed = bounded_reply_proof(
        &mut table,
        &first,
        Some(first_check),
        3,
        &mut ledger(&stop, 32),
        &mut Script(ESCAPE_MATES, Claim::Proof),
    );
    assert_eq!(
        replayed.upper_bound_line,
        [
            mv(&first, first_check),
            mv(&defender, "1b2a"),
            mv(&first_escape, "2d5a")
        ]
    );

    let mut work = ledger(&stop, 1);
    let reused = bounded_reply_proof(
        &mut table,
        &later,
        Some(later_check),
        5,
        &mut work,
        &mut Known(&[]),
    );
    assert_eq!(work.stats.reuses(), 1);
    assert_eq!(
        reused.upper_bound_line.get(..3),
        Some(
            [
                mv(&later, later_check),
                mv(&defender, "1b1a"),
                mv(&second_escape, "2d4d")
            ]
            .as_slice()
        )
    );
}

#[test]
fn articles_20_and_21_upper_bound_prefers_mate_after_capturing_only_one_royal() {
    let defender = game(
        "8Q1k1/10+e1/11N/11K/12/12/12/12/12/12/12/12 w - 1",
        "L0,P0,R1,E2",
    );
    assert_reply_order(&defender, &["2a3b", "2b3c"]);
    let royals = |game: &Game| game.position().royal_pieces(Color::White).popcount();
    let mut ignored = played(defender.clone(), &["2a3b"]);
    assert_eq!(royals(&ignored), 2);
    assert_black_win(&mut ignored, "1c2b3b", WinReason::RoyalCapture);
    assert_eq!(royals(&ignored), 0);

    let escaped = played(defender.clone(), &["2b3c"]);
    assert_eq!(royals(&escaped), 2);
    let mated = assert_escape_mates(&defender, "2b3c", "1c3c");
    assert_eq!(royals(&mated), 1);

    let witnesses = [
        ("2b3c", "1c3c"),
        ("2b2c", "1c2c"),
        ("2b1c", "1d1c"),
        ("2b3b", "1c3b"),
        ("2b3a", "1c3a"),
        ("2b1a", "1c1a"),
    ]
    .map(|(reply, mate)| {
        let child = played(defender.clone(), &[reply]);
        let mate = mv(&child, mate);
        (child, mate)
    });
    let mut advice = Scripted(|position: &Position, candidate| {
        witnesses
            .iter()
            .any(|(child, mate)| position == child.position() && candidate == *mate)
            .then_some((Claim::Proof, 0))
    });
    let verified = bounded_reply_proof(
        &mut ReuseTable::default(),
        &defender,
        None,
        2,
        &mut ledger(&AtomicBool::new(false), 32),
        &mut advice,
    );
    assert_eq!(
        verified.upper_bound_line,
        [mv(&defender, "2b3c"), mv(&escaped, "1c3c")]
    );
}

#[test]
fn checked_line_repairs_a_colliding_final_capture_in_generation_order() {
    let root = game(
        "11k/10KR/12/12/12/12/12/12/12/12/12/R11 b - 1",
        "L0,P0,R1,E1,E2",
    );
    let captures: Vec<_> = root
        .legal_moves()
        .into_iter()
        .filter(|&mv| {
            matches!(
                root.clone().play(mv),
                Ok(GameStatus::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::RoyalCapture,
                }))
            )
        })
        .collect();
    assert!(captures.len() >= 2, "{captures:?}");
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    let other = game(BOUNDARY, "L0,P0,R1,E1,E2");
    table.insert(search_key(root.position()), other.position(), 1, None);
    assert_eq!(record_at(&table, &root), Lookup::KeyCollision);

    let mut replay = root;
    let line = UpperBound {
        height: 1,
        reversed_prefix: vec![],
    }
    .checked_line(&mut replay, Color::Black, &table);
    assert_eq!(line, Some(vec![captures[0]]));
    assert_eq!(
        replay.result(),
        Some(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture,
        })
    );
}

#[test]
fn checked_line_does_not_attempt_capture_with_more_than_one_ply_missing() {
    let mut replay = game(
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
        "L0,P0,R1,E1,E2",
    );
    assert_black_win(&mut replay.clone(), "1b1a", WinReason::RoyalCapture);
    let result = UpperBound {
        height: 2,
        reversed_prefix: vec![],
    }
    .checked_line(&mut replay, Color::Black, &ReuseTable::default());
    assert_eq!(result, None);
    assert_eq!(replay.status(), GameStatus::Ongoing);
}

#[test]
fn capture_under_a_repeated_frame_supplies_no_pass() {
    let root = game(BOUNDARY, "L0,P0,R1,E1,E2");
    let defender = played(root.clone(), &["2c1c"]);
    let capture = played(defender.clone(), &["1a1b"]);
    assert_black_win(&mut capture.clone(), "1c1b", WinReason::RoyalCapture);

    let mut parent = proof_frame(&defender);
    parent.inherit_path(&proof_frame(&root), Lookup::Miss, true, None);
    let mut leaf = proof_frame(&capture);
    leaf.inherit_path(&parent, Lookup::Miss, false, None);
    leaf.observe_passed_child(Some(Pass::closed(0)));
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    assert!(
        leaf.pass_record(capture.position(), &mut table, 2, false, true)
            .is_none()
    );
    assert_eq!(record_at(&table, &capture), Lookup::Miss);
}

#[test]
fn checked_line_rejects_a_wrong_record_height_or_move() {
    let root = game(
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
        "L0,P0,R1,E1,E2",
    );
    for (height, witness) in [(2, "1b1a"), (1, "1b2b")] {
        let mut table = ReuseTable::with_max_entries(1).unwrap();
        table.insert(
            search_key(root.position()),
            root.position(),
            height,
            Some(mv(&root, witness)),
        );
        assert!(
            UpperBound {
                height: 1,
                reversed_prefix: vec![]
            }
            .checked_line(&mut root.clone(), Color::Black, &table)
            .is_none()
        );
    }
}

#[test]
fn article_22_a_reply_ending_in_exhaustion_needs_no_further_royal_capture() {
    let root = game(
        "12/12/12/12/12/5k6/12/12/12/5R6/9p2/K11 w - 1",
        "L0,P0,R1,E0,E1",
    );
    let mut child = root.clone();
    assert_eq!(
        child.play(mv(&root, "3k3l")),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::PieceExhaustion,
        })),
    );
    assert!(child.can_capture_last_royal());
    let tree = Tree {
        claim: VerifyClaim::BoundedProof,
        max_ply: 1,
        ..proof_tree(&root)
    };
    assert!(matches!(
        tree.leaf(&child, 1, false, None, false).0,
        Some(Outcome::Passed)
    ));
}

#[test]
fn articles_21_and_22_bounded_proof_rejects_ongoing_draw_and_defender_win_at_limit() {
    let stop = AtomicBool::new(false);
    for (sfen, codes, text, expected_status, reason) in [
        (
            BOUNDARY,
            "L0,P0,R1,E1,E2",
            "2c1c",
            GameStatus::Ongoing,
            MateReason::Contradiction,
        ),
        (
            "11k/11R/12/12/12/12/12/12/12/12/12/K11 w - 1",
            "L0,P0,R1,E0,E1",
            "1a1b",
            GameStatus::Finished(GameResult::Draw {
                reason: minase_core::DrawReason::PieceExhaustion,
            }),
            MateReason::ApproxImmediateDraw,
        ),
        (
            "11k/12/12/12/12/12/12/12/12/12/r11/K11 w - 1",
            "L0,P0,R1,E0,E1",
            "12k12l",
            GameStatus::Finished(GameResult::Win {
                winner: Color::White,
                reason: WinReason::RoyalCapture,
            }),
            MateReason::Contradiction,
        ),
    ] {
        let root = game(sfen, codes);
        let witness = mv(&root, text);
        let mut after = root.clone();
        assert_eq!(after.play(witness), Ok(expected_status));
        // Check this exact reply as well: at a universal defender node the
        // traversal may already have a contradiction from a different reply.
        let tree = Tree {
            claim: VerifyClaim::BoundedProof,
            max_ply: 1,
            ..proof_tree(&root)
        };
        let (Some(Outcome::Rejected { failure, .. }), _) = tree.leaf(&after, 1, false, None, true)
        else {
            panic!("{text}: a bound-one proof must reject this branch");
        };
        assert_eq!(failure, Failure::new(reason, after.position()));

        let mut work = ledger(&stop, 32);
        let result = verify(
            &mut ReuseTable::default(),
            VerifyRequest {
                root_witness: Some(witness),
                ..bounded_request(&root, Color::Black, VerifyClaim::BoundedProof, 1)
            },
            &mut work,
            &mut Known(&[]),
        );
        assert!(
            matches!(result, Verification::Rejected(failure) if failure.reason == reason),
            "{text}: {result:?}"
        );
        assert_eq!(
            work.stats.contradictions(),
            u64::from(reason == MateReason::Contradiction)
        );
    }
}

#[test]
fn article_32_e1_bounded_disproof_requires_playing_to_the_limit() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let checked = played(root.clone(), &CHECK_CYCLE_MOVES[..1]);
    let cycle_reply = mv(&checked, CHECK_CYCLE_MOVES[1]);
    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    for (claim, limit, budget, reason) in [
        (VerifyClaim::BoundedDisproof, 1, 32, None),
        (VerifyClaim::BoundedDisproof, 6, 2_000, None),
        (
            VerifyClaim::BoundedDisproof,
            6,
            1,
            Some(MateReason::NodeBudget),
        ),
        (
            VerifyClaim::UnboundedDisproof,
            1,
            32,
            Some(MateReason::MaxPly),
        ),
    ] {
        let mut work = ledger(&stop, budget);
        let mut opportunities_to_repeat = 0;
        let mut advice = Scripted(|position: &Position, candidate| {
            if position == checked.position() && candidate == cycle_reply {
                opportunities_to_repeat += 1;
            }
            Script(CYCLE_REPLIES, Claim::Disproof).advice_for(position, candidate)
        });
        let result = verify(
            &mut table,
            bounded_request(&root, Color::Black, claim, limit),
            &mut work,
            &mut advice,
        );
        if let Some(reason) = reason {
            assert!(
                matches!(result, Verification::Incomplete(failure) if failure.reason == reason),
                "{result:?}"
            );
        } else {
            assert!(matches!(
                result,
                Verification::Passed(Verified {
                    height: 0,
                    root_move: None,
                    ..
                })
            ));
        }
        if limit == 6 && reason.is_none() {
            assert!(opportunities_to_repeat >= 2);
        }
        assert_eq!(work.stats.reuses(), 0);
    }
}

#[test]
fn article_31_r3_bounded_disproof_omits_a_fourth_check_from_fixed_history() {
    let initial = game(
        "11k/12/12/11R/12/12/12/12/12/12/12/K11 w - 1",
        "L0,P0,R3,E1,E2",
    );
    let mut cycle = CHECK_CYCLE_MOVES[1..].to_vec();
    cycle.push(CHECK_CYCLE_MOVES[0]);
    let earlier = played(initial, &cycle.repeat(2));
    let root = played(earlier.clone(), &cycle[..3]);
    let forbidden = mv(&root, "2d1d");
    let legal = root.legal_moves();
    assert!(!legal.contains(&forbidden));
    let expected_attacks = legal
        .into_iter()
        .filter(|&mv| {
            let mut after = root.clone();
            after.play(mv).unwrap();
            is_attack_after_play(&after, Color::Black)
        })
        .count();
    assert!(expected_attacks > 0);
    let tree = Tree {
        claim: VerifyClaim::BoundedDisproof,
        max_ply: 1,
        root_history_len: earlier.repetition_key_history().len(),
        ..proof_tree(&root)
    };
    let frame = tree.frame(&root, None, true, true, None);
    assert_eq!(frame.approximation, Some(MateReason::ApproxRepetition));

    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 32);
    let result = verify(
        &mut ReuseTable::with_max_entries(8).unwrap(),
        VerifyRequest {
            root_history_len: earlier.repetition_key_history().len(),
            ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 1)
        },
        &mut work,
        &mut Script(&[], Claim::Disproof),
    );
    assert!(matches!(result, Verification::Passed(_)), "{result:?}");
    assert_eq!(work.stats.verifier_positions(), expected_attacks as u64);
}

#[test]
fn articles_21_to_23_bounded_disproof_rejects_each_attacker_win_at_the_limit() {
    let stop = AtomicBool::new(false);
    for (sfen, codes, text, win_reason, mate_reason) in [
        (
            BOUNDARY,
            "L0,P0,R1,E2",
            "2c1c",
            WinReason::Mate,
            MateReason::Contradiction,
        ),
        (
            "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
            "L0,P0,R1,E1,E2",
            "1b1a",
            WinReason::RoyalCapture,
            MateReason::Contradiction,
        ),
        (
            "10PK/10PP/8n3/12/12/12/12/12/12/12/12/k11 w - 1",
            "L0,P0,R1,E1,E2",
            "4c3c",
            WinReason::Stalemate,
            MateReason::Contradiction,
        ),
        (
            "K11/12/12/12/12/12/12/7B4/12/9p2/12/11k b - 1",
            "L0,P0,R1,E0",
            "5h3j",
            WinReason::PieceExhaustion,
            MateReason::ApproxImmediateWin,
        ),
    ] {
        let root = game(sfen, codes);
        let attacker = root.position().side_to_move();
        let mut terminal = root.clone();
        assert!(matches!(
            terminal.play(mv(&root, text)),
            Ok(GameStatus::Finished(_))
        ));
        assert_eq!(
            terminal.result(),
            Some(GameResult::Win {
                winner: attacker,
                reason: win_reason
            })
        );
        let mut work = ledger(&stop, 128);
        let result = verify(
            &mut ReuseTable::with_max_entries(8).unwrap(),
            bounded_request(&root, attacker, VerifyClaim::BoundedDisproof, 1),
            &mut work,
            &mut Script(&[], Claim::Disproof),
        );
        assert!(
            matches!(result, Verification::Rejected(failure) if failure.reason == mate_reason),
            "{win_reason:?}: {result:?}"
        );
        assert_eq!(
            work.stats.contradictions(),
            u64::from(mate_reason == MateReason::Contradiction)
        );
        assert_eq!(work.stats.reuses(), 0);
    }
}

#[test]
fn articles_21_and_22_bounded_disproof_returns_defending_win_and_draw_replies() {
    let stop = AtomicBool::new(false);
    for (sfen, text, winner) in [
        ("11k/11R/12/12/12/12/12/12/12/12/12/K11 w - 1", "1a1b", None),
        (
            "11k/12/12/12/12/12/12/12/12/12/r11/K11 w - 1",
            "12k12l",
            Some(Color::White),
        ),
    ] {
        let root = game(sfen, "L0,P0,R1,E0,E1");
        let mut terminal = root.clone();
        assert!(matches!(
            terminal.play(mv(&root, text)),
            Ok(GameStatus::Finished(_))
        ));
        match terminal.result() {
            Some(GameResult::Draw { .. }) => assert_eq!(winner, None),
            Some(GameResult::Win { winner: actual, .. }) => assert_eq!(winner, Some(actual)),
            None => panic!("expected an adjudicated reply"),
        }
        let reply = mv(&root, text);
        let mut work = ledger(&stop, 8);
        let result = verify(
            &mut ReuseTable::with_max_entries(8).unwrap(),
            VerifyRequest {
                root_witness: Some(reply),
                ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 2)
            },
            &mut work,
            &mut Script(&[], Claim::Disproof),
        );
        assert!(
            matches!(result, Verification::Passed(Verified { root_move: Some(actual), .. }) if actual == reply),
            "{result:?}"
        );
        assert_eq!(work.stats.verifier_positions(), 1);
    }
}

#[test]
fn article_31_r1_return_at_the_ply_limit_does_not_close_the_disproof() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let returned = played(root.clone(), CHECK_CYCLE_MOVES);
    assert_eq!(returned.position(), root.position());
    assert_eq!(returned.status(), GameStatus::Ongoing);

    // The last reply can be guided or found in the direct stage. Returning to
    // an ancestor does not need a table and is not a reuse in either case.
    for (cap, advice) in [
        (4, CYCLE_REPLIES),
        (5, CYCLE_REPLIES),
        (5, &CYCLE_REPLIES[..1]),
    ] {
        let (result, reuses) = verify_with_records(
            &mut ReuseTable::default(),
            &root,
            Claim::Disproof,
            cap,
            advice,
        );
        let expected = if cap == 4 {
            Verification::Incomplete(Failure::new(MateReason::MaxPly, root.position()))
        } else {
            Verification::Passed(Verified {
                disproof_line: vec![],
                height: 0,
                upper_bound_line: vec![],
                root_move: None,
            })
        };
        assert_eq!(result, expected, "cap {cap}, advice {advice:?}");
        assert_eq!(reuses, 0);
    }
}

#[test]
fn article_31_a_known_check_return_uses_the_referees_finished_result() {
    let root = game(
        "11k/12/12/11R/12/12/12/12/12/12/12/K11 w - 1",
        "L0,P0,R1,E1,E2",
    );
    let cycle = ["1a2a", "1d2d", "2a1a", "2d1d"].repeat(3);
    let tree = Tree {
        max_ply: 20,
        ..proof_tree(&root)
    };
    let frames = replay_frames(&tree, &root, &cycle[..11]);
    let mut child = played(root.clone(), &cycle[..11]);
    assert_eq!(
        child.play(mv(&child, cycle[11])),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::Repetition,
        }))
    );
    assert_eq!(child.position(), root.position());
    assert!(!skip_known_return(
        true,
        Stage::Known,
        true,
        &frames,
        &child,
        tree.max_ply
    ));
    assert!(matches!(
        tree.leaf(&child, 12, true, None, false).0,
        Some(Outcome::Rejected {
            failure: Failure {
                reason: MateReason::ApproxImmediateWin,
                ..
            },
            ..
        })
    ));
}

#[test]
fn article_31_r2_and_disproof_claims_do_not_enable_skipping_known_returns() {
    let r2 = game(CHECK_CYCLE, "L0,P0,R2,E1,E2");
    let r1 = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    assert!(!proof_back_edge_enabled(&r2, VerifyClaim::UnboundedProof));
    let checked = played(r1.clone(), &CHECK_CYCLE_MOVES[..1]);
    let first_escape = mv(&checked, CHECK_CYCLE_MOVES[1]);
    for (claim, cap) in [
        (VerifyClaim::UnboundedDisproof, 5),
        (VerifyClaim::BoundedDisproof, 6),
    ] {
        assert!(!proof_back_edge_enabled(&r1, claim));
        let mut visits_to_checked = 0;
        let mut advice = Scripted(|position: &Position, candidate| {
            if position == checked.position() && candidate == first_escape {
                visits_to_checked += 1;
            }
            Script(CYCLE_REPLIES, Claim::Disproof).advice_for(position, candidate)
        });
        let result = verify(
            &mut ReuseTable::default(),
            VerifyRequest {
                claim,
                ..unbounded_request(&r1, Claim::Disproof, cap, false, None)
            },
            &mut ledger(&AtomicBool::new(false), 128),
            &mut advice,
        );
        assert!(matches!(result, Verification::Passed(_)), "{result:?}");
        if claim == VerifyClaim::BoundedDisproof {
            // Without a lower-bound table, bounded disproof replays the return.
            assert!(visits_to_checked >= 2);
        }
    }
}

#[test]
fn article_31_a_return_does_not_replace_the_referees_finished_result() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let moves = CHECK_CYCLE_MOVES.repeat(3);
    let frames = disproof_frames(&root, &moves[..11]);
    let mut child = played(root.clone(), &moves[..11]);
    assert_eq!(
        child.play(mv(&child, moves[11])),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::Repetition,
        }))
    );
    assert_eq!(child.position(), root.position());
    assert!(return_pass(&frames, &child, 13).is_none());
}

#[test]
fn article_31_only_r1_disproof_with_no_prior_moves_closes_a_cycle() {
    let fresh = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let prior = played(
        game(
            "12/11k/12/10R1/12/12/12/12/12/12/12/K11 w - 1",
            "L0,P0,R1,E1,E2",
        ),
        &["1b1a"],
    );
    assert_eq!(fresh.position(), prior.position());
    assert!(!back_edge_enabled(&fresh, Claim::Proof));
    assert!(!back_edge_enabled(&prior, Claim::Disproof));

    let r2 = game(CHECK_CYCLE, "L0,P0,R2,E1,E2");
    let r3 = game(CHECK_CYCLE, "L0,P0,R3,E1,E2");
    assert!(!back_edge_enabled(&r2, Claim::Disproof));
    assert!(!back_edge_enabled(&r3, Claim::Disproof));
    let before_return = played(r2, &CHECK_CYCLE_MOVES[..3]);
    assert!(
        !before_return
            .legal_moves()
            .contains(&mv(&before_return, "2a1a"))
    );

    for game in [&prior, &r3] {
        let (result, _) = verify_with_records(
            &mut ReuseTable::default(),
            game,
            Claim::Disproof,
            5,
            CYCLE_REPLIES,
        );
        assert!(
            matches!(
                result,
                Verification::Incomplete(Failure {
                    reason: MateReason::MaxPly,
                    ..
                })
            ),
            "{result:?}"
        );
    }
}

fn verify_bounded_disproof(
    request: VerifyRequest<'_>,
    lower_bound: Option<&mut LowerBoundTable>,
    advice: &mut dyn Advice,
) -> (Verification, MateStats) {
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2_000);
    let result = verify(
        VerifyTables {
            reuse: &mut ReuseTable::default(),
            lower_bound,
        },
        request,
        &mut work,
        advice,
    );
    (result, work.stats)
}

fn bound_at(table: &LowerBoundTable, game: &Game) -> Option<Guarantee> {
    table.lookup(search_key(game.position()), game.position())
}

#[test]
fn article_31_r1_bounded_disproof_closes_a_return_before_replaying_the_cycle() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let request = || bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 6);
    let mut advice = Script(CYCLE_REPLIES, Claim::Disproof);
    let mut table = LowerBoundTable::for_test(4, 144);
    let (closed, closed_stats) = verify_bounded_disproof(request(), Some(&mut table), &mut advice);
    let (replayed, replay_stats) = verify_bounded_disproof(request(), None, &mut advice);
    assert!(matches!(closed, Verification::Passed(_)), "{closed:?}");
    assert_eq!(closed, replayed);
    assert_eq!(closed_stats.reuses(), 0);
    assert!(closed_stats.verifier_positions() < replay_stats.verifier_positions());
}

#[test]
fn article_31_r1_bounded_disproof_registers_the_cycle_start_not_its_interior() {
    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let start = played(root.clone(), &["3d1d"]);
    let interior = played(start.clone(), &["1a2a"]);
    let mut table = LowerBoundTable::for_test(16, 144);
    verify_bounded_disproof(
        bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 7),
        Some(&mut table),
        &mut Script(CYCLE_REPLIES, Claim::Disproof),
    );
    assert_eq!(bound_at(&table, &start), Some(Guarantee::Unbounded));
    assert_eq!(bound_at(&table, &interior), None);
    assert_eq!(bound_at(&table, &root), None);
}

#[test]
fn article_31_cutoff_inside_a_cycle_yields_a_finite_bound() {
    let entry = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let start = played(entry.clone(), &["3d1d"]);
    // Returning to depth one takes four plies. Cutting off one ply earlier
    // leaves three plies between the cycle start and the cutoff.
    let mut table = LowerBoundTable::for_test(16, 144);
    verify_bounded_disproof(
        bounded_request(&entry, Color::Black, VerifyClaim::BoundedDisproof, 4),
        Some(&mut table),
        &mut Script(CYCLE_REPLIES, Claim::Disproof),
    );
    assert_eq!(bound_at(&table, &start), Some(Guarantee::Finite(3)));
}

const CYCLE_ENTRY_PATH: &[&str] = &["3d1d", "1a2a", "1d2d", "2a1a"];

fn cycle_reply_or_safe_escape(
    rules: Rules,
    position: &Position,
    candidate: Move,
) -> Option<(Claim, u32)> {
    Script(CYCLE_REPLIES, Claim::Disproof)
        .advice_for(position, candidate)
        .or_else(|| {
            let mut child = Game::from_position(rules, position.clone());
            (child.play(candidate) == Ok(GameStatus::Ongoing) && !child.can_capture_last_royal())
                .then_some((Claim::Disproof, 2))
        })
}

#[test]
fn article_31_distinct_prefix_allows_closed_cycle_records_and_reuse() {
    let root = played(
        game(
            "12/11k/12/9R2/12/12/12/12/12/12/12/K11 w - 1",
            "L0,P0,R1,E1,E2",
        ),
        &["1b1a"],
    );
    let start = played(root.clone(), &["3d1d"]);
    let interior = played(start.clone(), &["1a2a"]);
    let request = || VerifyRequest {
        root_history_len: 1,
        ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 7)
    };
    let mut table = LowerBoundTable::for_test(32, 144);
    let mut advice = Scripted(|position: &Position, candidate| {
        cycle_reply_or_safe_escape(root.rules(), position, candidate)
    });
    let (first, _) = verify_bounded_disproof(request(), Some(&mut table), &mut advice);
    assert_eq!(passed(&first).root_move, None);
    assert_eq!(bound_at(&table, &start), Some(Guarantee::Unbounded));
    assert_eq!(bound_at(&table, &interior), None);
    let (second, stats) = verify_bounded_disproof(request(), Some(&mut table), &mut advice);
    assert_eq!(first, second);
    assert!(stats.reuses() > 0);

    let (with_prior_history, stats) = verify_bounded_disproof(
        bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 7),
        Some(&mut table),
        &mut advice,
    );
    assert_eq!(with_prior_history, first);
    assert_eq!(stats.reuses(), 0);

    for rule in ["L0,P0,R2,E1,E2", "L0,P0,R3,E1,E2"] {
        let root = played(
            game("12/11k/12/9R2/12/12/12/12/12/12/12/K11 w - 1", rule),
            &["1b1a"],
        );
        let mut advice = Scripted(|position: &Position, candidate| {
            cycle_reply_or_safe_escape(root.rules(), position, candidate)
        });
        let request = || VerifyRequest {
            root_history_len: 1,
            ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 7)
        };
        let (replayed, replay_stats) = verify_bounded_disproof(request(), None, &mut advice);
        let (result, stats) = verify_bounded_disproof(request(), Some(&mut table), &mut advice);
        assert_eq!(passed(&result).root_move, None, "{rule}");
        assert_eq!(result, replayed, "{rule}");
        assert_eq!(
            stats.verifier_positions(),
            replay_stats.verifier_positions(),
            "{rule}"
        );
        assert_eq!(stats.reuses(), 0, "{rule}");
    }
}

#[test]
fn article_31_a_checking_prefix_keeps_an_internal_cycle_eligible() {
    let game = game(
        "12/10k1/12/12/10R1/12/12/12/12/12/12/K11 b - 1",
        "L0,P0,R1,E1,E2",
    );
    let checked = played(game, &["2e2d"]);
    assert!(
        checked
            .position()
            .is_in_check(&MoveGenerator::new(checked.rules().moves))
    );
    let root = played(checked, &["2b1a"]);
    let request = || VerifyRequest {
        root_history_len: 1,
        ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 6)
    };
    let mut table = LowerBoundTable::for_test(16, 144);
    let mut advice = Script(CYCLE_REPLIES, Claim::Disproof);
    let (closed, closed_stats) = verify_bounded_disproof(request(), Some(&mut table), &mut advice);
    let (replayed, replay_stats) = verify_bounded_disproof(request(), None, &mut advice);
    passed(&closed);
    assert_eq!(closed, replayed);
    let first_child = played(root.clone(), &CHECK_CYCLE_MOVES[..1]);
    assert_eq!(bound_at(&table, &first_child), None);
    assert!(
        closed_stats.verifier_positions() < replay_stats.verifier_positions(),
        "closed after {} visits, replayed after {}",
        closed_stats.verifier_positions(),
        replay_stats.verifier_positions()
    );
}

#[test]
fn article_31_prefix_revisit_cannot_use_or_supply_a_lower_bound() {
    let entry = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let root = played(entry, &CYCLE_ENTRY_PATH[..3]);
    let parent = played(root.clone(), &["2a1a"]);
    let returned = played(parent.clone(), &["2d1d"]);
    let descendant = played(returned.clone(), &["1a2b"]);
    assert!(is_repeat(&returned));
    let mut table = LowerBoundTable::for_test(32, 144);
    table.insert(
        search_key(descendant.position()),
        descendant.position(),
        Guarantee::Unbounded,
    );
    let mut advice = Script(&[("1a2b", 0)][..], Claim::Disproof);
    let (result, stats) = verify_bounded_disproof(
        VerifyRequest {
            root_history_len: 1,
            root_witness: Some(mv(&root, "2a1a")),
            ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 4)
        },
        Some(&mut table),
        &mut advice,
    );
    assert_eq!(passed(&result).root_move, Some(mv(&root, "2a1a")));
    assert_eq!(stats.reuses(), 0);
    assert_eq!(bound_at(&table, &returned), None);
    assert_eq!(bound_at(&table, &parent), None);
}

#[test]
fn article_31_duplicate_prefix_never_uses_a_bound_on_a_fresh_child() {
    for laps in [1, 2] {
        let root = played(
            game(CHECK_CYCLE, "L0,P0,R1,E1,E2"),
            &CHECK_CYCLE_MOVES.repeat(laps),
        );
        let checked = played(root, &["2d1d"]);
        let child = played(checked.clone(), &["1a2b"]);
        assert!(!is_repeat(&child));
        let mut table = LowerBoundTable::for_test(32, 144);
        table.insert(
            search_key(child.position()),
            child.position(),
            Guarantee::Unbounded,
        );
        let request = VerifyRequest {
            root_history_len: 1,
            root_witness: Some(mv(&checked, "1a2b")),
            ..bounded_request(&checked, Color::Black, VerifyClaim::BoundedDisproof, 2)
        };
        let (result, stats) =
            verify_bounded_disproof(request, Some(&mut table), &mut Script(&[], Claim::Disproof));
        assert_eq!(passed(&result).root_move, Some(mv(&checked, "1a2b")));
        assert_eq!(stats.reuses(), 0, "{laps} previous laps");
    }
}

#[test]
fn article_21_31_fourth_hypothetical_reply_excludes_the_prefix_from_reuse() {
    let mut root = game(
        "1p10/10N1/2P9/1R10/12/12/r11/12/8n3/12/2g9/K10k w - 1",
        "L0,P0,R1,E2",
    );
    for text in ["12g10g", "11d11j", "10g12g", "11j11d"]
        .into_iter()
        .cycle()
        .take(9)
        .chain(["2b2c2b"])
    {
        assert_eq!(root.play(mv(&root, text)), Ok(GameStatus::Ongoing));
    }
    let checked = played(root.clone(), &["10g12g"]);
    assert_eq!(checked.status(), GameStatus::Ongoing);
    let mut fourth = checked.clone();
    assert_eq!(
        fourth.play(mv(&fourth, "2b2c2b")),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Repetition,
        }))
    );
    assert_eq!(fourth.ply_count(), 12);

    // Use a fresh continuation so the child's repeat guard cannot mask
    // an incorrectly enabled table at the query root.
    let reply = mv(&root, "10g9g");
    let child = played(root.clone(), &["10g9g"]);
    assert!(!is_repeat(&child));
    let mut table = LowerBoundTable::for_test(8, 144);
    table.insert(
        search_key(child.position()),
        child.position(),
        Guarantee::Unbounded,
    );
    let verify = |table| {
        verify_bounded_disproof(
            VerifyRequest {
                root_history_len: 1,
                root_witness: Some(reply),
                ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 2)
            },
            table,
            &mut Script(&[], Claim::Disproof),
        )
    };
    let (expected, _) = verify(None);
    let (actual, stats) = verify(Some(&mut table));
    assert_eq!(passed(&actual).root_move, Some(reply));
    assert_eq!(actual, expected);
    assert_eq!(stats.reuses(), 0);
}

#[test]
fn article_31_a_prefix_revisit_can_still_mate_by_a_different_check() {
    let game = game(
        "11k/12/12/7R1Q2/12/12/12/12/12/12/12/12 b - 1",
        "L0,P0,R1,E2",
    );
    let prefix = ["5d5a", "1a2b", "5a5b", "2b1a"];
    let root = played(game.clone(), &prefix[..3]);
    let parent = played(root.clone(), &prefix[3..]);
    let returned = played(parent, &["5b5a"]);
    assert_eq!(returned.position(), played(game, &prefix[..1]).position());
    let mate_line = ["1a2b", "5a5b", "2b2a", "3d5d", "2a3b", "5b3b"];
    let mut terminal = played(returned.clone(), &mate_line[..5]);
    terminal.play(mv(&terminal, mate_line[5])).unwrap();
    assert!(matches!(
        terminal.result(),
        Some(GameResult::Win {
            winner: Color::Black,
            ..
        })
    ));
    assert!(super::super::reference::mates_within(
        &returned,
        Color::Black,
        6
    ));

    let frames = disproof_frames(&root, &prefix[3..]);
    let path = BoundedChild::new(&frames, returned.position(), is_repeat(&returned));
    let mut table = LowerBoundTable::for_test(8, 144);
    table.insert(
        search_key(returned.position()),
        returned.position(),
        Guarantee::Unbounded,
    );
    assert!(
        path.early_pass(&table, returned.position(), 6, false)
            .is_none()
    );
}

#[test]
fn bounded_lower_bound_must_cover_the_requested_child_horizon() {
    let checked = played(game(CHECK_CYCLE, "L0,P0,R1,E1,E2"), &["2d1d"]);
    let fresh = Game::from_position(checked.rules(), checked.position().clone());
    use Guarantee::{Finite, Unbounded};
    for (case, root, reply_text, advice, guarantees) in [
        (
            "fresh root, known reply",
            &fresh,
            "1a2a",
            CYCLE_REPLIES,
            &[
                (Finite(0), 0, None, Some(Finite(1))),
                (Finite(1), 1, Some(1), None),
            ][..],
        ),
        (
            "prefix, root witness",
            &checked,
            "1a2b",
            &[],
            &[
                (Finite(0), 0, None, None),
                (Finite(1), 1, None, None),
                (Unbounded, 1, None, None),
            ],
        ),
    ] {
        let reply = mv(root, reply_text);
        let child = played(root.clone(), &[reply_text]);
        let request = |limit| VerifyRequest {
            root_history_len: 1,
            root_witness: Some(reply),
            ..bounded_request(root, Color::Black, VerifyClaim::BoundedDisproof, limit)
        };
        for &(guarantee, reuses, visits, updated) in guarantees {
            let mut table = LowerBoundTable::for_test(8, 144);
            table.insert(search_key(child.position()), child.position(), guarantee);
            let mut advice = Script(advice, Claim::Disproof);
            let (result, stats) =
                verify_bounded_disproof(request(2), Some(&mut table), &mut advice);
            let context = (case, guarantee);
            assert_eq!(passed(&result).root_move, Some(reply), "{context:?}");
            assert_eq!(stats.reuses(), reuses, "{context:?}");
            assert_eq!(
                visits.map(|_| stats.verifier_positions()),
                visits,
                "{context:?}"
            );
            assert_eq!(
                updated.map(|_| bound_at(&table, &child)),
                updated.map(Some),
                "{context:?}"
            );

            let (cutoff, stats) =
                verify_bounded_disproof(request(1), Some(&mut table), &mut advice);
            assert_eq!(passed(&cutoff).root_move, Some(reply), "{context:?}");
            assert_eq!(stats.reuses(), 0, "cutoff: {context:?}");
        }
    }
}

#[test]
fn article_21_a_terminal_win_cannot_be_replaced_by_a_lower_bound() {
    let root = game(BOUNDARY, "L0,P0,R1,E2");
    let mut terminal = root.clone();
    terminal.play(mv(&root, "2c1c")).unwrap();
    assert_eq!(
        terminal.result(),
        Some(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate
        })
    );
    let mut table = LowerBoundTable::for_test(8, 144);
    table.insert(
        search_key(terminal.position()),
        terminal.position(),
        Guarantee::Unbounded,
    );
    let (result, _) = verify_bounded_disproof(
        bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 2),
        Some(&mut table),
        &mut Script(&[], Claim::Disproof),
    );
    assert!(matches!(result, Verification::Rejected(_)), "{result:?}");
}

#[test]
fn article_31_a_colliding_return_is_not_closed_reused_or_recorded_as_a_leaf() {
    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let parent = played(root.clone(), CYCLE_ENTRY_PATH);
    let returned = played(parent, &["2d1d"]);
    let key = search_key(returned.position());
    let mut frames = disproof_frames(&root, CYCLE_ENTRY_PATH);
    // The referee reports the actual return to depth one. Make another frame
    // have the same key but a different position, to model a key collision.
    frames[2].position.key = key;
    assert!(!frames.last().unwrap().has_repeat_on_stack);
    assert!(is_repeat(&returned));
    let path = BoundedChild::new(&frames, returned.position(), is_repeat(&returned));
    assert_eq!(path.ancestor, Ancestor::Collision);

    let mut table = LowerBoundTable::for_test(4, 144);
    table.insert(key, returned.position(), Guarantee::Unbounded);
    assert!(
        path.early_pass(&table, returned.position(), 3, false)
            .is_none()
    );
    assert!(path.repeated_path());
    table.clear();
    let pass = path.leaf_pass(&mut table, &returned, 5, 5);
    assert!(pass.unrecordable);
    assert_eq!(bound_at(&table, &returned), None);
}

#[test]
fn article_31_a_stacked_duplicate_or_collision_prevents_bounded_reuse_and_registration() {
    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let parent_game = played(root.clone(), CYCLE_ENTRY_PATH);
    let repeated_game = played(parent_game.clone(), &["2d1d"]);
    let child = played(repeated_game.clone(), &["1a2b"]);
    assert!(is_repeat(&repeated_game));
    assert!(!is_repeat(&child));
    for collision in [false, true] {
        let tree = Tree {
            claim: VerifyClaim::BoundedDisproof,
            max_ply: 9,
            ..proof_tree(&root)
        };
        let mut frames = replay_frames(&tree, &root, CYCLE_ENTRY_PATH);
        if collision {
            frames[2].position.key = search_key(repeated_game.position());
        }
        let path = BoundedChild::new(&frames, repeated_game.position(), is_repeat(&repeated_game));
        let mut repeated = tree.frame(&repeated_game, None, true, false, None);
        repeated.inherit_path(frames.last().unwrap(), Lookup::Miss, false, Some(path));
        frames.push(repeated);

        let mut table = LowerBoundTable::for_test(4, 144);
        table.insert(
            search_key(child.position()),
            child.position(),
            Guarantee::Finite(3),
        );
        let path = BoundedChild::new(&frames, child.position(), is_repeat(&child));
        assert!(
            path.early_pass(&table, child.position(), 3, false)
                .is_none()
        );

        let mut next = tree.frame(&child, None, true, false, None);
        next.inherit_path(frames.last().unwrap(), Lookup::Miss, false, Some(path));
        let dependency = next.bounded_pass(child.position(), &mut table, 6);
        assert_eq!(bound_at(&table, &child), Some(Guarantee::Finite(3)));
        let mut repeated = frames.pop().unwrap();
        repeated.observe_bounded_child(dependency);
        let pass = repeated.bounded_pass(repeated_game.position(), &mut table, 5);
        assert_eq!(bound_at(&table, &repeated_game), None);

        let parent = frames.last_mut().unwrap();
        parent.observe_bounded_child(pass);
        parent.bounded_pass(parent_game.position(), &mut table, 4);
        assert_eq!(bound_at(&table, &parent_game), None);
    }
}

#[test]
fn article_31_a_repeat_at_the_cutoff_does_not_register_its_parent_or_cycle_start() {
    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let cycle_start = played(root.clone(), &CYCLE_ENTRY_PATH[..1]);
    let parent = played(root.clone(), CYCLE_ENTRY_PATH);
    let returned = played(parent.clone(), &["2d1d"]);
    assert_eq!(returned.position(), cycle_start.position());
    let request = |limit| bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, limit);
    let mut advice = Scripted(|position: &Position, candidate| {
        cycle_reply_or_safe_escape(root.rules(), position, candidate)
    });
    let mut table = LowerBoundTable::for_test(16, 144);
    let (before_return, earlier_stats) = verify_bounded_disproof(request(4), None, &mut advice);
    let (at_return, cutoff_stats) =
        verify_bounded_disproof(request(5), Some(&mut table), &mut advice);
    passed(&at_return);
    assert_eq!(at_return, before_return);
    assert!(cutoff_stats.verifier_positions() > earlier_stats.verifier_positions());
    assert_eq!(bound_at(&table, &parent), None);
    assert_eq!(bound_at(&table, &cycle_start), None);

    let (beyond_return, _) = verify_bounded_disproof(request(7), Some(&mut table), &mut advice);
    assert_eq!(beyond_return, at_return);
    assert_eq!(bound_at(&table, &parent), None);
    assert_eq!(bound_at(&table, &cycle_start), Some(Guarantee::Unbounded));
}

#[test]
fn article_31_attacking_frame_keeps_the_shallowest_return_independent_of_the_minimum_guarantee() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let tree = Tree {
        claim: VerifyClaim::BoundedDisproof,
        ..proof_tree(&root)
    };
    let finite = BoundedPass::new(Guarantee::Finite(2));
    let shallow = BoundedPass {
        min_return_depth: Some(1),
        ..BoundedPass::new(Guarantee::Unbounded)
    };
    let deep = BoundedPass {
        min_return_depth: Some(2),
        ..BoundedPass::new(Guarantee::Unbounded)
    };
    let mut table = LowerBoundTable::for_test(4, 144);
    for children in [[finite, deep, shallow], [shallow, deep, finite]] {
        let mut frame = tree.frame(&root, None, true, false, None);
        for child in children {
            frame.observe_bounded_child(child);
        }
        let pass = frame.bounded_pass(root.position(), &mut table, 2);
        assert_eq!(pass.guarantee, Guarantee::Finite(3));
        assert_eq!(pass.min_return_depth, Some(1));
        assert_eq!(bound_at(&table, &root), None);
    }
}

#[test]
fn article_31_an_attacking_frame_keeps_an_earlier_childs_registration_dependency() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let tree = Tree {
        claim: VerifyClaim::BoundedDisproof,
        ..proof_tree(&root)
    };
    let mut frame = tree.frame(&root, None, true, false, None);
    frame.observe_bounded_child(BoundedPass {
        unrecordable: true,
        ..BoundedPass::new(Guarantee::Finite(2))
    });
    frame.observe_bounded_child(BoundedPass::new(Guarantee::Unbounded));
    let mut table = LowerBoundTable::for_test(4, 144);
    let pass = frame.bounded_pass(root.position(), &mut table, 2);
    assert!(pass.unrecordable);
    assert_eq!(bound_at(&table, &root), None);
}

#[test]
fn article_21_a_direct_escape_that_leaves_no_attack_registers_an_unbounded_guarantee() {
    let start = game(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "L0,P0,R1,E1,E2",
    );
    let checked = played(start, &["3l2k"]);
    let root = Game::from_position(checked.rules(), checked.position().clone());

    let mut table = LowerBoundTable::for_test(4, 144);
    let (result, _) = verify_bounded_disproof(
        bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 2),
        Some(&mut table),
        &mut Script(&[], Claim::Disproof),
    );
    let reply = passed(&result).root_move.expect("the defender must answer");
    let mut escaped = root;
    assert_eq!(escaped.play(reply), Ok(GameStatus::Ongoing));
    assert!(checking_moves(&escaped).is_empty());
    assert_eq!(bound_at(&table, &escaped), Some(Guarantee::Unbounded));
}

#[test]
fn article_31_recording_a_disproof_path_does_not_reuse_a_bound() {
    let checked = played(game(CHECK_CYCLE, "L0,P0,R1,E1,E2"), &["2d1d"]);
    let root = Game::from_position(checked.rules(), checked.position().clone());
    let escape = mv(&root, "1a2a");
    let attacker = played(root.clone(), &["1a2a"]);
    let check = mv(&attacker, "1d2d");
    let checked_again = played(attacker.clone(), &["1d2d"]);
    let following_reply = mv(&checked_again, "2a1a");
    let mut table = LowerBoundTable::for_test(8, 144);
    table.insert(
        search_key(attacker.position()),
        attacker.position(),
        Guarantee::Unbounded,
    );
    let line = [escape, check];
    let (result, stats) = verify_bounded_disproof(
        VerifyRequest {
            disproof_line: Some(DisproofLine {
                root_attacker_move: None,
                upper_bound_line: Some(&line),
            }),
            ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 4)
        },
        Some(&mut table),
        &mut Script(CYCLE_REPLIES, Claim::Disproof),
    );
    assert_eq!(stats.reuses(), 0);
    assert_eq!(
        passed(&result).disproof_line,
        [escape, check, following_reply]
    );
}

#[test]
fn article_31_a_recorded_return_replaces_the_rejected_reply_and_its_suffix() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let returned_from = played(root.clone(), &CHECK_CYCLE_MOVES[..3]);
    let failed = played(returned_from.clone(), &["2a3b"]);
    let checked_after_failure = played(failed.clone(), &["2d3d"]);
    let closed_line = CHECK_CYCLE_MOVES
        .iter()
        .scan(root.clone(), |game, text| {
            let mv = mv(game, text);
            game.play(mv).unwrap();
            Some(mv)
        })
        .collect::<Vec<_>>();
    let bad = mv(&returned_from, "2a3b");
    let mut upper_line = closed_line[..3].to_vec();
    upper_line.push(bad);
    upper_line.push(mv(&failed, "2d3d"));
    let mut tried_failed = false;
    let mut advice = Scripted(|position: &Position, candidate| {
        if position == returned_from.position() && candidate == bad {
            return Some((Claim::Disproof, 0));
        }
        if position == checked_after_failure.position() {
            tried_failed = true;
        }
        Script(CYCLE_REPLIES, Claim::Disproof).advice_for(position, candidate)
    });
    let mut table = LowerBoundTable::for_test(8, 144);
    let (result, _) = verify_bounded_disproof(
        VerifyRequest {
            disproof_line: Some(DisproofLine {
                root_attacker_move: Some(closed_line[0]),
                upper_bound_line: Some(&upper_line),
            }),
            ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 8)
        },
        Some(&mut table),
        &mut advice,
    );
    assert!(tried_failed);
    assert_eq!(passed(&result).disproof_line, closed_line);
}

#[test]
fn article_31_r2_r3_and_prior_history_neither_close_nor_access_bounded_records() {
    let prior = played(
        game(
            "12/11k/12/10R1/12/12/12/12/12/12/12/K11 w - 1",
            "L0,P0,R1,E1,E2",
        ),
        &["1b1a"],
    );
    for root in [
        game(CHECK_CYCLE, "L0,P0,R2,E1,E2"),
        game(CHECK_CYCLE, "L0,P0,R3,E1,E2"),
        prior,
    ] {
        let first = played(root.clone(), &["2d1d"]);
        let second = played(first.clone(), &["1a2a"]);
        let request = || bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, 6);
        let mut advice = Scripted(|position: &Position, candidate| {
            cycle_reply_or_safe_escape(root.rules(), position, candidate)
        });
        let (before, baseline) = verify_bounded_disproof(request(), None, &mut advice);
        let mut table = LowerBoundTable::for_test(32, 144);
        table.insert(
            search_key(first.position()),
            first.position(),
            Guarantee::Finite(5),
        );
        let (result, stats) = verify_bounded_disproof(request(), Some(&mut table), &mut advice);
        assert_eq!(passed(&result).root_move, None, "{:?}", root.rules());
        assert_eq!(result, before);
        assert!(stats.verifier_positions() >= CHECK_CYCLE_MOVES.len() as u64);
        assert_eq!(stats.verifier_positions(), baseline.verifier_positions());
        assert_eq!(stats.reuses(), 0);
        assert_eq!(bound_at(&table, &second), None);
    }
}

#[test]
fn articles_21_and_22_cutoff_and_adjudicated_leaves_do_not_get_bounded_records() {
    for (sfen, rules, reply, limit, ongoing) in [
        (
            "11k/12/12/11R/12/12/12/12/12/12/12/K11 w - 1",
            "L0,P0,R1,E1,E2",
            "1a2a",
            1,
            true,
        ),
        (
            "11k/11R/12/12/12/12/12/12/12/12/12/K11 w - 1",
            "L0,P0,R1,E0,E1",
            "1a1b",
            2,
            false,
        ),
    ] {
        let root = game(sfen, rules);
        let choice = mv(&root, reply);
        let mut child = root.clone();
        let status = child.play(choice).unwrap();
        assert_eq!(status == GameStatus::Ongoing, ongoing);
        let mut table = LowerBoundTable::for_test(4, 144);
        let (result, _) = verify_bounded_disproof(
            VerifyRequest {
                root_witness: Some(choice),
                ..bounded_request(&root, Color::Black, VerifyClaim::BoundedDisproof, limit)
            },
            Some(&mut table),
            &mut Script(&[], Claim::Disproof),
        );
        assert_eq!(passed(&result).root_move, Some(choice));
        assert_eq!(bound_at(&table, &child), None);
    }
}

fn disproof_frames(root: &Game, moves: &[&str]) -> Vec<Frame> {
    replay_frames(
        &Tree {
            claim: VerifyClaim::UnboundedDisproof,
            ..proof_tree(root)
        },
        root,
        moves,
    )
}

fn replay_frames(tree: &Tree, root: &Game, moves: &[&str]) -> Vec<Frame> {
    let mut game = root.clone();
    let mut frames = vec![tree.frame(&game, None, true, false, None)];
    for &text in moves {
        game = played(game, &[text]);
        frames.push(tree.frame(&game, None, true, false, None));
    }
    frames
}

#[test]
fn article_31_a_return_above_the_frame_is_not_a_disproof_from_another_path() {
    let root = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E2");
    let path = ["3d1d", "1a2a", "1d2d", "2a1b", "2d1d"];
    let mut frames = disproof_frames(&root, &path);
    let b_game = played(root.clone(), &path);
    let returned = played(b_game.clone(), &["1b2a"]);
    let a = played(root.clone(), &path[..2]);
    assert_eq!(returned.position(), a.position());
    let mut mate = a.clone();
    assert_eq!(
        mate.play(mv(&a, "5d3b")),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );
    let other_parent = played(root, &["3d1d", "1a2b", "1d2d", "2b1b"]);
    let other_b = played(other_parent.clone(), &["2d1d"]);
    assert_eq!(b_game.position(), other_b.position());
    assert!(!is_repeat(&played(other_b.clone(), &["1b2a"])));

    let pass = return_pass(&frames, &returned, 8).unwrap();
    let depth = frames.len() as u32 - 1;
    let b = frames.last_mut().unwrap();
    b.observe_passed_child(Some(pass));
    let mut table = ReuseTable::with_max_entries(2).unwrap();
    let dependence = b
        .pass_record(b_game.position(), &mut table, depth, true, false)
        .unwrap();
    assert_eq!(dependence.min_return_depth, Some(2));
    assert_eq!(dependence.remaining_plies, 2);
    assert_eq!(record_at(&table, &other_b), Lookup::Miss);
    let parent = proof_frame(&other_parent);
    assert_eq!(
        parent.reusable_child(record_at(&table, &other_b), 3, true),
        None
    );
}

#[test]
fn article_31_verifier_does_not_reuse_a_defence_that_returns_to_a_winning_ancestor() {
    let root = game(&format!("{CONVERGENCE} b - 1"), "L0,P0,R1,E2");
    let first = played(root.clone(), &["3d1d", "1a2a", "1d2d"]);
    let other = played(root.clone(), &["3d1d", "1a2b", "1d2d"]);
    let b = played(first.clone(), &["2a1b", "2d1d"]);
    let other_b = played(other.clone(), &["2b1b", "2d1d"]);
    assert_eq!(b.position(), other_b.position());

    let mut table = ReuseTable::with_max_entries(32).unwrap();
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2_000);
    let expected = [
        (&first, "2a1b"),
        (&b, "1b2a"),
        (&other, "2b1b"),
        (&b, "1b2a"),
    ];
    let mut reached = 0;
    let mut advice = Scripted(|position: &Position, candidate: Move| {
        if let Some(&(game, text)) = expected.get(reached)
            && position == game.position()
            && candidate == mv(game, text)
        {
            reached += 1;
        }
        Script(
            &[
                ("1a2a", 1),
                ("1a2b", 2),
                ("2a1b", 1),
                ("2b1b", 1),
                ("1b2a", 1),
            ],
            Claim::Disproof,
        )
        .advice_for(position, candidate)
    });
    let result = verify(
        &mut table,
        unbounded_request(&root, Claim::Disproof, 12, false, None),
        &mut work,
        &mut advice,
    );
    assert!(matches!(result, Verification::Rejected(_)), "{result:?}");
    assert_eq!(work.stats.reuses(), 0);
    assert_eq!(
        reached,
        expected.len(),
        "both paths must replay the defence"
    );
    assert_eq!(record_at(&table, &b), Lookup::Miss);
}

#[test]
fn article_31_verifier_registers_the_closed_cycle_but_not_the_frame_just_below_it() {
    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let a = played(root.clone(), &["3d1d"]);
    let b = played(a.clone(), &["1a2a"]);
    // A is at depth 1. B must pass to let A close the cycle, but B still
    // depends on A and cannot be registered at depth 2.
    let mut table = ReuseTable::with_max_entries(32).unwrap();
    let (result, reuses) =
        verify_with_records(&mut table, &root, Claim::Disproof, 7, CYCLE_REPLIES);
    assert_eq!(reuses, 0);
    assert!(matches!(result, Verification::Incomplete(_)), "{result:?}");
    assert_eq!(record_at(&table, &b), Lookup::Miss);
    assert!(matches!(record_at(&table, &a), Lookup::Match { .. }));
}

#[test]
fn a_closed_disproof_that_cannot_be_recorded_supplies_no_record_to_its_parent() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let mut frames = disproof_frames(&root, &CHECK_CYCLE_MOVES[..1]);
    let mut frame = frames.pop().unwrap();
    let current = played(root.clone(), &CHECK_CYCLE_MOVES[..1]);
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    table.insert(search_key(root.position()), root.position(), 4, None);
    frame.observe_passed_child(Some(Pass {
        remaining_plies: 2,
        min_return_depth: Some(1),
    }));
    assert!(
        frame
            .pass_record(current.position(), &mut table, 1, true, false)
            .is_none()
    );
    assert_eq!(record_at(&table, &current), Lookup::Miss);
}

#[test]
fn an_existing_disproof_record_replaces_both_the_height_and_return_dependency() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let mut frames = disproof_frames(&root, &CHECK_CYCLE_MOVES[..1]);
    let mut frame = frames.pop().unwrap();
    let current = played(root.clone(), &CHECK_CYCLE_MOVES[..1]);
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    table.insert(frame.position.key, current.position(), 4, None);
    frame.observe_passed_child(Some(Pass {
        remaining_plies: 2,
        min_return_depth: Some(0),
    }));
    let pass = frame
        .pass_record(current.position(), &mut table, 1, true, false)
        .unwrap();
    assert_eq!(pass.remaining_plies, 4);
    assert_eq!(pass.min_return_depth, None);
}

#[test]
fn article_31_a_cycle_closed_at_the_frame_can_be_recorded_and_reused() {
    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let path = ["3d1d", "1a2a", "1d2d", "2a1a"];
    let mut frames = disproof_frames(&root, &path);
    let returned = played(played(root.clone(), &path), &["2d1d"]);
    let pass = return_pass(&frames, &returned, 6).unwrap();
    assert_eq!(pass.remaining_plies, 1);
    let mut pass = Some(pass);
    let mut table = ReuseTable::with_max_entries(2).unwrap();
    for depth in (1..frames.len()).rev() {
        frames[depth].observe_passed_child(pass);
        let current = played(root.clone(), &path[..depth]);
        pass = frames[depth].pass_record(current.position(), &mut table, depth as u32, true, false);
    }
    let pass = pass.unwrap();
    assert_eq!(pass.min_return_depth, None);
    assert_eq!(record_at(&table, &returned).remaining_plies(), Some(5));

    // An overlapping stack key no longer blocks reuse. The saved height does
    // still need to fit, including the extra ply for the ongoing return.
    let lookup = record_at(&table, &returned);
    let mut later_parent = frames.pop().unwrap();
    later_parent.has_key_overlap_on_stack = true;
    assert_eq!(later_parent.reusable_child(lookup, 4, true), None);
    assert_eq!(later_parent.reusable_child(lookup, 5, true), Some(5));
}

#[test]
fn article_31_every_check_used_to_pass_contributes_its_return_depth() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let current = played(root.clone(), &CHECK_CYCLE_MOVES[..2]);
    // The longer branch closes here, but the shorter branch still needs an ancestor.
    for children in [[(4, 1), (6, 2)], [(6, 2), (4, 1)]] {
        let mut frames = disproof_frames(&root, &CHECK_CYCLE_MOVES[..2]);
        let frame = &mut frames[2];
        for (remaining_plies, target) in children {
            frame.observe_passed_child(Some(Pass {
                remaining_plies,
                min_return_depth: Some(target),
            }));
        }
        let mut table = ReuseTable::with_max_entries(1).unwrap();
        let pass = frame
            .pass_record(current.position(), &mut table, 2, true, false)
            .unwrap();
        assert_eq!(pass.min_return_depth, Some(1), "{children:?}");
        assert_eq!(pass.remaining_plies, 7, "{children:?}");
        assert_eq!(record_at(&table, &current), Lookup::Miss, "{children:?}");
    }
}

#[test]
fn article_31_a_collision_overrides_a_matching_return_at_either_depth() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let returned = played(root.clone(), CHECK_CYCLE_MOVES);
    let mut frames = disproof_frames(&root, &CHECK_CYCLE_MOVES[..3]);
    assert_eq!(
        return_pass(&frames, &returned, 6).unwrap().min_return_depth,
        Some(0)
    );
    frames[1].position.key = search_key(returned.position());
    assert!(return_pass(&frames, &returned, 6).is_none());

    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let path = ["3d1d", "1a2a", "1d2d", "2a1a"];
    let mut frames = disproof_frames(&root, &path);
    let returned = played(played(root.clone(), &path), &["2d1d"]);
    assert_eq!(
        return_pass(&frames, &returned, 6).unwrap().min_return_depth,
        Some(1)
    );
    frames[0].position.key = search_key(returned.position());
    assert!(return_pass(&frames, &returned, 6).is_none());
}

#[test]
fn article_31_proof_does_not_skip_key_collisions_or_a_return_at_the_ply_limit() {
    let root = game(CHECK_CYCLE_WITH_ENTRY, "L0,P0,R1,E1,E2");
    let mut frames = replay_frames(&proof_tree(&root), &root, &PROOF_CYCLE[..4]);
    let returned = played(played(root.clone(), &PROOF_CYCLE[..4]), &["2d1d"]);
    let skip = |frames: &[Frame], max_ply| {
        skip_known_return(true, Stage::Known, true, frames, &returned, max_ply)
    };
    assert!(skip(&frames, 6));
    assert!(!skip(&frames, 5));
    assert!(!skip_known_return(
        true,
        Stage::Research,
        true,
        &frames,
        &returned,
        6
    ));
    assert!(!skip_known_return(
        true,
        Stage::Known,
        false,
        &frames,
        &returned,
        6
    ));

    let key = search_key(returned.position());
    frames[0].position.key = key;
    assert!(!skip(&frames, 6)); // Collision before the true match.
    frames[0].position.key = search_key(root.position());
    frames[2].position.key = key;
    assert!(!skip(&frames, 6)); // Collision after the true match.
    frames.remove(1);
    assert!(!skip(&frames, 6)); // Only the collision remains.
}

#[test]
fn article_31_a_key_collision_is_not_a_return_and_repeated_frames_disable_records() {
    let root = game(CHECK_CYCLE, "L0,P0,R1,E1,E2");
    let mut frames = disproof_frames(&root, &CHECK_CYCLE_MOVES[..2]);
    let current = played(root, &CHECK_CYCLE_MOVES[..2]);
    let child = played(current.clone(), &["1d2d"]);
    // Simulate a key collision with the differing position at depth 1.
    frames[1].position.key = search_key(child.position());
    assert!(return_pass(&frames, &child, 6).is_none());

    let (root, rest) = frames.split_first_mut().unwrap();
    let (repeated, descendants) = rest.split_first_mut().unwrap();
    repeated.inherit_path(root, Lookup::Miss, true, None);
    let frame = &mut descendants[0];
    frame.inherit_path(repeated, Lookup::Miss, false, None);
    frame.observe_passed_child(Some(Pass::closed(2)));
    let mut table = ReuseTable::with_max_entries(2).unwrap();
    table.insert(search_key(child.position()), child.position(), 2, None);
    assert_eq!(
        frame.reusable_child(record_at(&table, &child), 3, true),
        None
    );
    assert!(
        frame
            .pass_record(current.position(), &mut table, 2, true, false)
            .is_none()
    );
    assert_eq!(record_at(&table, &current), Lookup::Miss);

    frame.observe_passed_child(Some(Pass {
        remaining_plies: 2,
        min_return_depth: Some(0),
    }));
    let propagated = frame
        .pass_record(current.position(), &mut table, 2, true, false)
        .is_some();

    table.insert(frame.position.key, current.position(), 4, None);
    let used_record = frame
        .pass_record(current.position(), &mut table, 2, true, false)
        .is_some();
    assert_eq!((propagated, used_record), (false, false));
}
