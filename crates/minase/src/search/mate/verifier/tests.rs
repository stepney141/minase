use minase_core::Rules;
use minase_core::notation::{sfen::parse_extended_sfen, usi};

use super::*;
use crate::search::mate::{ZeroClock, reference::Line};

#[test]
fn article_20_2_and_21_5_dual_capture_mate_contradicts_disproof() {
    let mut game = referee(
        "K9R1/12/12/12/12/12/12/11e/12/11k/12/9N2 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let rules = game.rules();
    let checking = mv(&game, "3l2j");
    assert_eq!(
        game.play_status(checking),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );

    // Under royal-capture-only the defender can play on. The lion can take the new prince and
    // the existing king in a single move, so promotion did not escape the mate.
    let mut replay = MateReferee::new(
        game.position(),
        MateRules {
            royal_capture_only: true,
            ..rules
        },
    );
    let promotion = usi::parse(replay.position(), "1h1i+").unwrap();
    assert_eq!(replay.play_status(promotion), Ok(Status::Ongoing));
    assert_eq!(replay.position().royal_pieces(Color::White).popcount(), 2);
    let capture = usi::parse(replay.position(), "2j1i1j").unwrap();
    assert_eq!(
        replay.play_status(capture),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture,
        }))
    );

    let tree = Tree {
        generator: MoveGenerator::new(rules.moves),
        attacker: Color::Black,
        claim: VerifyClaim::UnboundedDisproof,
        max_ply: 3,
    };
    let Some(mut verdict) = tree.leaf(&game, 1, false) else {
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

const TWO_CAPTURE_MOVES: &str = "9K1+R/11k/12/11+R/12/12/12/12/12/12/12/12 b - 1";

#[test]
fn article_21_immediate_proof_uses_the_first_legal_royal_capture() {
    let mut root = referee(
        TWO_CAPTURE_MOVES,
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let captures: Vec<_> = root
        .legal_moves()
        .into_iter()
        .filter(|&candidate| {
            root.snapshot().play_status(candidate)
                == Ok(Status::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::RoyalCapture,
                }))
        })
        .collect();
    assert_eq!(captures.len(), 2, "{captures:?}");

    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&mut root, Claim::Proof, 1, false, Some(captures[1])),
        &mut ledger(&AtomicBool::new(false), 1),
        &mut Known(&[]),
    );
    let verified = passed(&result);
    assert_eq!(verified.root_move, Some(captures[0]));
    assert_eq!(verified.upper_bound_line, [captures[0]]);
}

#[test]
fn articles_20_and_21_immediate_proof_requires_capturing_both_royals() {
    let mut root = referee(
        "K9R1/12/12/12/12/12/12/12/11+e/10Nk/12/12 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let legal = root.legal_moves();
    let (first_royal_capture, expected_win) = {
        let mut first = None;
        let mut win = None;
        for candidate in legal {
            let mut replay = root.snapshot();
            let status = replay.play_status(candidate).unwrap();
            if replay.position().royal_pieces(Color::White).popcount() < 2 {
                first.get_or_insert(status);
            }
            if status
                == Status::Finished(GameResult::Win {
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
    assert_eq!(first_royal_capture, Some(Status::Ongoing));

    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&mut root, Claim::Proof, 1, false, None),
        &mut ledger(&AtomicBool::new(false), 1),
        &mut Known(&[]),
    );
    assert_eq!(passed(&result).upper_bound_line, [expected_win]);
}

#[test]
fn articles_8_and_21_equal_height_escape_outranks_immediate_capture() {
    let mut root = referee(
        ESCAPE_REPLIES,
        "lion-counter:protected+promotion:standard+exhaustion:standard",
    );
    assert_reply_order(&root, &["1b1c", "1b2a"]);
    let exposed = played(root.snapshot(), &["1b1c"]);
    let capture_result = Ok(Status::Finished(GameResult::Win {
        winner: Color::Black,
        reason: WinReason::RoyalCapture,
    }));
    assert_eq!(
        exposed.snapshot().play_status(mv(&exposed, "2d1c")),
        capture_result
    );
    let escape = played(root.snapshot(), &["1b2a"]);
    assert!(!can_capture(&escape));
    assert_black_win(&mut escape.snapshot(), "2d5a", WinReason::Mate);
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
            &mut root,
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
    let mut root = referee(
        TWO_CAPTURE_MOVES,
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2);
    work.visit(0).unwrap();
    let mut table = ReuseTable::default();
    let result = verify(
        &mut table,
        unbounded_request(&mut root, Claim::Proof, 1, false, None),
        &mut work,
        &mut Known(&[]),
    );
    assert_eq!(passed(&result).height, 1);
    assert_eq!(work.stats.verifier_positions, 1);

    assert_eq!(
        verify(
            &mut table,
            unbounded_request(&mut root, Claim::Proof, 1, false, None),
            &mut work,
            &mut Known(&[]),
        ),
        Verification::Incomplete(Failure::new(MateReason::NodeBudget, root.position()))
    );
}

const BOUNDARY: &str = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";

fn referee(sfen: &str, codes: &str) -> MateReferee {
    let rules = format!("{codes}+repetition:fourfold-draw")
        .parse::<Rules>()
        .unwrap();
    let position = parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    MateReferee::new(&position, rules.into())
}

impl MateReferee {
    // Start an independent position-only probe, not a continuation of this line.
    fn snapshot(&self) -> Self {
        Self::new(self.position(), self.rules())
    }

    fn play_status(&mut self, mv: Move) -> Result<Status, PlayError> {
        self.play(mv).map(|(status, _)| status)
    }
}

fn adjudication(referee: &MateReferee) -> Option<GameResult> {
    match referee.status() {
        Status::Finished(result) => Some(result),
        Status::Ongoing | Status::Recurrence { .. } => None,
    }
}

fn can_capture(referee: &MateReferee) -> bool {
    let position = referee.position();
    let mut moves = Vec::new();
    MoveGenerator::new(referee.rules().moves).generate_moves(position, &mut moves);
    moves
        .into_iter()
        .any(|mv| captures_last_royal(position, mv))
}

fn mv(game: &MateReferee, text: &str) -> Move {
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
    game: &mut MateReferee,
    claim: Claim,
    max_ply: u32,
    used_max_ply_cutoff: bool,
    root_witness: Option<Move>,
) -> VerifyRequest<'_> {
    let attacker = game.position().side_to_move();
    VerifyRequest {
        referee: game,
        attacker,
        claim: match claim {
            Claim::Proof => VerifyClaim::UnboundedProof,
            Claim::Disproof => VerifyClaim::UnboundedDisproof,
        },
        max_ply,
        used_max_ply_cutoff,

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
    let mut game = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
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
                unbounded_request(&mut game, Claim::Proof, 3, false, None),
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
    let mut root = referee(
        &format!("{CONVERGENCE} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let opening = mv(&root, "3d1d");
    let after_reply = played(root.snapshot(), &["3d1d", "1a2b"]);
    let finish = mv(&after_reply, "5d3b");
    let checks = checking_moves(&after_reply);
    assert!(checks.contains(&finish));
    assert_ne!(checks[0], finish, "the proof must use a later candidate");

    let diagram = root.position().clone();
    let mut advice = LineAdvice {
        lookup: |position: &Position, candidate, remaining| match remaining {
            4 if position == &diagram && candidate == opening => Some((Claim::Proof, 4)),
            2 if candidate == finish => Some((Claim::Proof, 2)),
            _ => None,
        },
        research: |_: Research<'_>| None,
    };
    let result = verify(
        &mut ReuseTable::default(),
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 5),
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
    let mut game = referee(
        "11k/9K2/10R1/9B2/12/12/12/12/12/12/12/12 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none",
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
            game.snapshot().play_status(mv),
            Ok(Status::Finished(GameResult::Win {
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
            unbounded_request(&mut game, Claim::Proof, 3, false, None),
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
    let mut capture_end = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let witness = mv(&capture_end, "2c1c");
    let mut work = ledger(&stop, 32);
    assert!(matches!(
        verify(&mut ReuseTable::default(), unbounded_request(&mut capture_end, Claim::Proof, 3, false, Some(witness)), &mut work, &mut Known(&[])),
        Verification::Passed(Verified { upper_bound_line, height: 3, .. })
            if upper_bound_line.len() == 3 && upper_bound_line[0] == witness
    ));
    let mut early = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let mut work = ledger(&stop, 32);
    assert_eq!(
        verify(
            &mut ReuseTable::default(),
            unbounded_request(&mut early, Claim::Proof, 3, false, None),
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
    let mut game = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut context = minase_core::movegen::CheckContext::default();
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
                unbounded_request(&mut game, Claim::Proof, 5, false, None),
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
    checked: &'a MateReferee,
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
        assert!(
            request.position == self.checked.position()
                && request.path_keys == self.checked.path_keys()
        );
        assert_eq!(request.attacker, Color::Black);
        assert_eq!(request.ply, 1);
        assert_eq!(request.max_ply, 4);
        assert_eq!(request.rules, self.checked.rules());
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

    let mut root = referee(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:standard",
    );
    let check = mv(&root, "3l2k");
    let mut checked = root.snapshot();
    assert_eq!(checked.play_status(check), Ok(Status::Ongoing));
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
                unbounded_request(&mut root, Claim::Disproof, 4, false, None),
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
    let mut root = referee(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut child = root.snapshot();
    let check = mv(&child, "3l2k");
    assert_eq!(child.play_status(check), Ok(Status::Ongoing));
    let escape = mv(&child, "1l2k");
    assert_eq!(child.play_status(escape), Ok(Status::Ongoing));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 2);
    assert_eq!(
        verify(
            &mut ReuseTable::default(),
            unbounded_request(&mut root, Claim::Disproof, 4, false, None),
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
fn article_35_bounded_disproof_checks_every_any_royal_candidate_at_the_root() {
    use crate::search::mate::{MateCheck, reference::attack_candidates};

    let base = referee(
        "11k/+e11/10G1/11R/12/12/12/12/12/12/12/K11 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let rules = MateRules {
        check: MateCheck::AnyRoyal,
        ..base.rules()
    };
    let mut root = MateReferee::new(base.position(), rules);
    let line = Line::new(root.position(), rules);
    let expected = attack_candidates(&line);
    assert!(!expected.is_empty());
    assert!(
        attack_candidates(&Line::new(
            line.position(),
            MateRules {
                check: MateCheck::AllRoyals,
                ..rules
            }
        ))
        .is_empty()
    );
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 256);
    let result = verify(
        &mut ReuseTable::default(),
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 1),
        &mut work,
        &mut Known(&[]),
    );
    assert!(matches!(result, Verification::Passed(_)), "{result:?}");
    assert_eq!(work.stats.verifier_positions(), expected.len() as u64);
}

#[test]
fn article_35_defending_reply_with_any_royal_checks_needs_a_disproof_witness() {
    use crate::search::mate::{MateCheck, reference::attack_candidates};

    let diagram = referee(
        "12/12/12/12/12/12/6p5/12/12/2O9/pp8pp/+ep7Opk w - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let reply = mv(&diagram, "6g6h");
    assert_eq!(diagram.legal_moves(), [reply]);
    let rules = MateRules {
        check: MateCheck::AnyRoyal,
        ..diagram.rules()
    };
    let mut root = MateReferee::new(diagram.position(), rules);
    let mut child = root.snapshot();
    assert_eq!(child.play_status(reply), Ok(Status::Ongoing));
    let line = Line::new(child.position(), rules);
    assert!(
        attack_candidates(&Line::new(
            line.position(),
            MateRules {
                check: MateCheck::AllRoyals,
                ..rules
            }
        ))
        .is_empty()
    );
    assert!(!attack_candidates(&line).is_empty());

    let request = bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 4);
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 256);
    let result = verify(
        &mut ReuseTable::default(),
        request,
        &mut work,
        &mut LineAdvice {
            lookup: |_: &Position, _, _| None,
            research: |_: Research<'_>| None,
        },
    );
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
    assert_eq!(work.stats.verifier_positions(), 1);
}

#[test]
fn research_sub_budget_exhaustion_does_not_become_global_budget_exhaustion() {
    struct ExhaustAt(MateReferee);
    impl Advice for ExhaustAt {
        fn lookup(&mut self, _: &mut Position, _: Move, _: u32) -> Option<(Claim, u32)> {
            None
        }

        fn research(
            &mut self,
            request: Research<'_>,
            work: &mut Work<'_, '_, '_>,
        ) -> Option<(Claim, Option<Move>, bool)> {
            if request.position == self.0.position() {
                while work.visit(request.ply).is_ok() {
                    work.stats.expanded_nodes += 1;
                }
            }
            None
        }
    }

    let mut root = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut checked = root.snapshot();
    assert_eq!(checked.play_status(mv(&root, "2c1c")), Ok(Status::Ongoing));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 128);
    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&mut root, Claim::Disproof, 4, false, None),
        &mut work,
        &mut ExhaustAt(checked.snapshot()),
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
    let mut game = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let bad = mv(&game, "3b2a");
    let mate = mv(&game, "2c1c");
    let stop = AtomicBool::new(false);
    let mut baseline_visits = None;
    for (witness, passes) in [(None, false), (Some(bad), false), (Some(mate), true)] {
        let mut work = ledger(&stop, 32);
        let result = verify(
            &mut ReuseTable::default(),
            unbounded_request(&mut game, Claim::Proof, 3, false, witness),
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
fn article_34_known_return_outranks_unasserted_cutoff_rejections() {
    let mut root = played(
        referee(
            "11k/12/12/11R/12/12/12/12/12/12/12/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &["1a2a", "1d2d", "2a1a"],
    );
    let returning = mv(&root, "2d1d");
    let other = mv(&root, "2d2a");
    let checks = checking_moves(&root);
    assert!(checks.contains(&returning));
    assert!(checks.contains(&other));
    assert_eq!(root.snapshot().play_status(other), Ok(Status::Ongoing));
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 32);
    let target = root.path_keys()[0];
    assert_eq!(
        verify(
            &mut ReuseTable::default(),
            bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 1),
            &mut work,
            &mut Known(&[(returning, 0)]),
        ),
        Verification::Rejected(Failure {
            reason: MateReason::ApproxRepetition,
            key: target,
        })
    );
    assert_eq!(work.stats.contradictions(), 0);
}

#[test]
fn article_34_an_unadvised_check_that_returns_rejects_proof() {
    let mut root = played(
        referee(
            "12/12/12/11k/10p1/11R/12/12/12/12/12/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &["1d2d", "1f2f", "2d1d"],
    );
    let check = mv(&root, "2f1f");
    assert_eq!(checking_moves(&root), [check]);
    let target = root.path_keys()[0];
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 8);
    assert_eq!(
        verify(
            &mut ReuseTable::default(),
            unbounded_request(&mut root, Claim::Proof, 3, false, None),
            &mut work,
            &mut Known(&[]),
        ),
        Verification::Rejected(Failure {
            reason: MateReason::ApproxRepetition,
            key: target,
        })
    );
    assert_eq!(work.stats.contradictions(), 0);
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
        let mut root = referee(
            sfen,
            "lion-counter:protected+promotion:zone-with-entry-delay+exhaustion:none+royal-capture-only",
        );
        let check = mv(&root, "2c1c");
        let checked = played(root.snapshot(), &["2c1c"]);
        let mut deep = checked.snapshot();
        let status = if budget == 2 {
            deep.play_status(checked.legal_moves()[0]).unwrap()
        } else {
            deep.status()
        };
        assert_eq!(status, Status::Ongoing);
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
            unbounded_request(&mut root, Claim::Proof, 3, false, Some(check)),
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
        if position_key(request.position) != self.checked {
            return None;
        }
        assert_eq!(request.ply, 1);
        Some((Claim::Disproof, self.reply, self.used_cutoff))
    }
}

fn defending_turn_with_a_losing_and_a_continuing_reply()
-> (MateReferee, MateReferee, Move, Move, Move) {
    let root = referee(
        "11K/12/12/12/12/10I1/12/11k/12/12/10B1/11r b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut checked = root.snapshot();
    assert_eq!(checked.play_status(mv(&root, "2k3j")), Ok(Status::Ongoing));
    let losing = mv(&checked, "1h2i");
    let mut lost = checked.snapshot();
    assert_eq!(lost.play_status(losing), Ok(Status::Ongoing));
    assert!(can_capture(&lost));
    let witness = mv(&checked, "1h2h");
    let mut escaped = checked.snapshot();
    assert_eq!(escaped.play_status(witness), Ok(Status::Ongoing));
    let check = mv(&escaped, "2f2g");
    assert_eq!(escaped.play_status(check), Ok(Status::Ongoing));
    let capture = mv(&escaped, "1l1a");
    assert_eq!(
        escaped.play_status(capture),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::RoyalCapture,
        }))
    );
    (root, checked, losing, witness, capture)
}

#[test]
fn research_tries_a_new_reply_after_a_known_reply_fails() {
    let (mut root, checked, losing, witness, capture) =
        defending_turn_with_a_losing_and_a_continuing_reply();
    let direct_disproofs: Vec<_> = checked
        .legal_moves()
        .into_iter()
        .filter(|&reply| {
            let mut child = checked.snapshot();
            match child.play_status(reply).unwrap() {
                Status::Ongoing => checking_moves(&child).is_empty(),
                Status::Finished(GameResult::Win { winner, .. }) => winner != Color::Black,
                Status::Finished(_) | Status::Recurrence { .. } => true,
            }
        })
        .collect();
    assert_eq!(direct_disproofs.len(), 2);
    assert!(direct_disproofs.contains(&mv(&checked, "1h1i")));
    assert!(direct_disproofs.contains(&mv(&checked, "1h1g")));
    let stop = AtomicBool::new(false);
    let mut run = |max_ply, reply| {
        let mut work = ledger(&stop, 32);
        let result = verify(
            &mut ReuseTable::default(),
            unbounded_request(&mut root, Claim::Disproof, max_ply, false, None),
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
    let mut cutoff = checked.snapshot();
    assert_eq!(cutoff.play_status(losing), Ok(Status::Ongoing));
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
    let mut recorded = |reply| {
        recorded_disproof(
            &mut root,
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
    let (mut root, checked, losing, witness, _) =
        defending_turn_with_a_losing_and_a_continuing_reply();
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
            unbounded_request(&mut root, Claim::Disproof, 4, false, None),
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
    let mut root = referee(
        "K11/12/12/12/12/12/12/12/8R+B2/12/10pp/8B1pk b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let mut checked = root.snapshot();
    assert_eq!(checked.play_status(mv(&root, "3i1k")), Ok(Status::Ongoing));
    let witness = mv(&checked, "1l1k");
    assert_eq!(checked.legal_moves(), [witness]);
    let mut escaped = checked.snapshot();
    assert_eq!(escaped.play_status(witness), Ok(Status::Ongoing));
    let mut mated = escaped.snapshot();
    assert_eq!(
        mated.play_status(mv(&escaped, "4i1i")),
        Ok(Status::Finished(GameResult::Win {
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
            unbounded_request(&mut root, Claim::Disproof, 4, false, None),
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
    let mut root = referee(
        "11K/12/12/12/12/12/1R10/12/12/1+B10/pp10/kp10 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let mut checked = root.snapshot();
    assert_eq!(
        checked.play_status(mv(&root, "11j12k")),
        Ok(Status::Ongoing)
    );
    let witness = mv(&checked, "12l12k");
    assert_eq!(checked.legal_moves(), [witness]);
    assert_eq!(checked.snapshot().play_status(witness), Ok(Status::Ongoing));
    let mut mated = root.snapshot();
    assert_eq!(
        mated.play_status(mv(&root, "11j11k")),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 16);
    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&mut root, Claim::Disproof, 2, false, None),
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
    game: &mut MateReferee,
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
    let mut game = referee(
        &format!("{CONVERGENCE} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let (replayed, _) = verify_with_records(
        &mut ReuseTable::with_max_entries(0).unwrap(),
        &mut game,
        Claim::Proof,
        5,
        CONVERGENCE_ADVICE,
    );
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let (reused, count) =
        verify_with_records(&mut table, &mut game, Claim::Proof, 5, CONVERGENCE_ADVICE);
    assert_eq!(
        passed(&reused).upper_bound_line,
        passed(&replayed).upper_bound_line
    );
    assert_eq!(count, 0, "{reused:?}");
    assert_eq!(record_at(&table, &game), Lookup::Miss);
    assert_eq!(
        verify_with_records(&mut table, &mut game, Claim::Proof, 5, CONVERGENCE_ADVICE),
        (reused, count)
    );
}

const CONVERGENCE_WITH_RECORD: &[(&str, u32)] = &[("3d1d", 1), ("1d2d", 2), ("5d3b", 3)];

#[test]
fn converging_proof_branches_reuse_the_longer_recorded_subtree() {
    let mut root = referee(
        &format!("{CONVERGENCE} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let left = played(root.snapshot(), &["3d1d", "1a2b", "1d2d", "2b1a"]);
    let right = played(root.snapshot(), &["3d1d", "1a2a", "1d2d", "2a1a"]);
    assert_eq!(left.position(), right.position());

    let (replayed, _) = verify_with_records(
        &mut ReuseTable::default(),
        &mut root,
        Claim::Proof,
        7,
        CONVERGENCE_WITH_RECORD,
    );
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let (result, reuses) = verify_with_records(
        &mut table,
        &mut root,
        Claim::Proof,
        7,
        CONVERGENCE_WITH_RECORD,
    );
    assert_upper_bound(&root, passed(&result), Color::Black, 7);
    assert_eq!(result, replayed);
    assert!(reuses > 0);
    assert_eq!(record_at(&table, &left).remaining_plies(), Some(3));
}

fn played(mut game: MateReferee, moves: &[&str]) -> MateReferee {
    for &text in moves {
        assert_eq!(
            game.play_status(mv(&game, text)),
            Ok(Status::Ongoing),
            "{text}"
        );
    }
    game
}

fn proof_tree(game: &MateReferee) -> Tree {
    Tree {
        generator: MoveGenerator::new(game.rules().moves),
        attacker: Color::Black,
        claim: VerifyClaim::UnboundedProof,
        max_ply: 5,
    }
}

fn record_at(table: &ReuseTable, game: &MateReferee) -> Lookup {
    table.lookup(search_key(game.position()), game.position())
}

#[test]
fn a_parent_that_passed_using_a_record_is_itself_reusable() {
    let codes = "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only";
    let mut root = referee("3k8/12/12/N1R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let mut alternative = referee("3k8/12/N11/2R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let mut parent = played(root.snapshot(), &["12d11b"]);
    let other_path = played(alternative.snapshot(), &["12c11b"]);
    assert_eq!(parent.position(), other_path.position());

    let child = played(parent.snapshot(), &["9a8a"]);
    let child_check = mv(&child, "7h8h");
    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(128).unwrap();
    let script = Script(&[("12d10b", 2), ("11b9c", 3)], Claim::Proof);
    let result = verify(
        &mut table,
        bounded_request(&mut parent, Color::Black, VerifyClaim::BoundedProof, 6),
        &mut ledger(&stop, 2_000),
        &mut Scripted(|position: &Position, candidate| {
            if position == child.position() && candidate == child_check {
                Some((Claim::Proof, 1))
            } else {
                script.advice_for(position, candidate)
            }
        }),
    );
    assert_upper_bound_from(
        oracle_after_check(&root, "12d11b"),
        passed(&result),
        Color::Black,
        6,
    );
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
    let check = mv(&root, "12d11b");
    let diagram = root.position().clone();
    let advise = |position: &Position, candidate| {
        if position == &diagram {
            None
        } else {
            script.advice_for(position, candidate)
        }
    };
    let mut reused_work = ledger(&stop, 2_000);
    let reused = verify_tree(
        (&mut table).into(),
        true,
        VerifyRequest {
            root_witness: Some(check),
            ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 7)
        },
        &mut reused_work,
        &mut Scripted(advise),
    );
    assert_upper_bound(&root, passed(&reused), Color::Black, 7);
    assert!(reused_work.stats.reuses() > 0);
    assert_eq!(record_at(&table, &parent).remaining_plies(), Some(6));

    let replayed = verify_tree(
        (&mut ReuseTable::with_max_entries(128).unwrap()).into(),
        true,
        VerifyRequest {
            root_witness: Some(check),
            ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 7)
        },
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
            ..bounded_request(&mut alternative, Color::Black, VerifyClaim::BoundedProof, 7)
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
fn a_rejected_first_witness_does_not_truncate_the_replacement_mate_line() {
    let mut game = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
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
        unbounded_request(&mut game, Claim::Proof, 3, false, Some(good)),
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
        replay.play_status(mv).unwrap();
    }
    assert!(matches!(
        replay.status(),
        Status::Finished(GameResult::Win {
            winner: Color::Black,
            ..
        })
    ));
}

#[test]
fn full_table_does_not_register_a_parent_of_an_unrecorded_child() {
    let [(mut root, check), _] = escape_entries();
    let parent = played(root.snapshot(), &[check]);
    let first = played(parent.snapshot(), &["1b2a"]);
    let later = played(parent.snapshot(), &["1b1a"]);
    assert_black_win(&mut first.snapshot(), "2d5a", WinReason::Mate);
    assert_black_win(&mut later.snapshot(), "2d5a", WinReason::Mate);
    let stop = AtomicBool::new(false);
    for (capacity, expected_later, expected_parent) in [(1, None, None), (3, Some(1), Some(2))] {
        let mut table = ReuseTable::with_max_entries(capacity).unwrap();
        bounded_reply_proof(
            &mut table,
            &mut root,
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
fn articles_21_22_and_32_royal_capture_only_unbounded_proof_restores_the_longest_reused_line() {
    let codes = "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only";
    let mut first = referee(BOUNDARY, codes);
    let mut later = referee("11k/9KI1/9R2/12/12/12/12/12/12/12/12/12 b - 1", codes);
    let defender = played(first.snapshot(), &["2c1c"]);
    assert_eq!(
        defender.position(),
        played(later.snapshot(), &["3c1c"]).position()
    );

    // The first reply ends the game immediately; staying on the first file forces another ply.
    assert_reply_order(&defender, &["1a2b", "1a1b", "1a2a"]);
    assert_black_win(&mut defender.snapshot(), "1a2b", WinReason::PieceExhaustion);
    let reply = mv(&defender, "1a1b");
    let mut child = played(defender.snapshot(), &["1a1b"]);
    let capture = mv(&child, "1c1b");
    assert_black_win(&mut child, "1c1b", WinReason::RoyalCapture);
    let capture_frame = played(defender.snapshot(), &["1a1b"]);

    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(8).unwrap();
    let mut work = ledger(&stop, 8);
    let check = mv(&first, "2c1c");
    let initial = verify(
        &mut table,
        unbounded_request(&mut first, Claim::Proof, 3, false, Some(check)),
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
        unbounded_request(&mut later, Claim::Proof, 3, false, Some(check)),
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
    let mut root = referee(
        "12/12/8n3/5N2k3/8n3/12/12/12/12/12/12/K11 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let first = played(root.snapshot(), &["7d6e"]);
    let turn = played(root.snapshot(), &["7d6f"]);
    let next_turn = played(root.snapshot(), &["7d6f", "4d3e", "6f5g"]);
    let later = played(root.snapshot(), &["7d6f", "4d3e", "6f5g", "3e4d", "5g6e"]);
    assert_eq!(first.position(), later.position());
    let no_check = played(root.snapshot(), &["7d6e", "4e6e"]);
    assert_eq!(no_check.ply(), 2);
    assert_eq!(later.ply(), 5);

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
            unbounded_request(&mut root, Claim::Disproof, cap, false, None),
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
            bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, cap),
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
fn article_34_proof_rejects_a_shorter_known_return_to_play_a_known_mate() {
    let mut root = referee(
        &format!("{CONVERGENCE} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let checked = played(root.snapshot(), &PROOF_CYCLE[..1]);
    assert!(super::super::reference::mates_within(
        checked.position(),
        checked.rules(),
        Color::Black,
        4,
    ));
    let mut before_return = played(root.snapshot(), &PROOF_CYCLE[..4]);
    let (status, undo) = before_return
        .play(mv(&before_return, PROOF_CYCLE[4]))
        .unwrap();
    assert_eq!(status, Status::Recurrence { ply: 1 });
    assert_eq!(before_return.position(), checked.position());
    before_return.unplay(undo);
    let mut mated = before_return;
    assert_eq!(
        mated.play_status(mv(&mated, "5d3b")),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        }))
    );

    let mut advice = ProofCycleAdvice::new(&root, PROOF_CYCLE, CycleMate::Known("5d3b"));
    let result = verify(
        &mut ReuseTable::default(),
        unbounded_request(&mut root, Claim::Proof, 20, false, None),
        &mut ledger(&AtomicBool::new(false), 19),
        &mut advice,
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
}

struct ProofCycleAdvice<'a> {
    checks: [(Position, Move); 3],
    mate: CycleMate<'a>,
    researched: bool,
}

impl<'a> ProofCycleAdvice<'a> {
    fn new(root: &MateReferee, line: &[&str; 5], mate: CycleMate<'a>) -> Self {
        let checks = [0, 2, 4].map(|ply| {
            let turn = played(root.snapshot(), &line[..ply]);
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
        if request.ply != 4 || request.position != &self.checks[2].0 {
            return None;
        }
        self.researched = true;
        match self.mate {
            CycleMate::Researched {
                witness: Some(text),
                ..
            } => Some((
                Claim::Proof,
                Some(usi::parse(request.position, text).unwrap()),
                false,
            )),
            _ => None,
        }
    }
}

#[test]
fn article_34_proof_can_research_a_mate_after_rejecting_its_only_known_move() {
    // royal-capture-only makes the lion check nonterminal: direct confirmation alone cannot pass it.
    let mut root = referee(
        &format!("{CONVERGENCE} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut checked = played(root.snapshot(), &PROOF_CYCLE[..4]);
    let mate = "5d3b";
    assert_eq!(checked.play_status(mv(&checked, mate)), Ok(Status::Ongoing));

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
            unbounded_request(&mut root, Claim::Proof, 20, false, None),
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

fn bounded_request(
    game: &mut MateReferee,
    attacker: Color,
    claim: VerifyClaim,
    max_ply: u32,
) -> VerifyRequest<'_> {
    VerifyRequest {
        referee: game,
        attacker,
        claim,
        max_ply,
        used_max_ply_cutoff: true,

        prefer_escaping_reply: false,
        root_witness: None,
        disproof_line: None,
    }
}

// Two distant rooks supply several checks without trapping White's king.
// royal-capture-only lets the verifier see a reply to a check rather than adjudicating mate.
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
    root: &mut MateReferee,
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

fn checking_moves(game: &MateReferee) -> Vec<Move> {
    game.legal_moves()
        .into_iter()
        .filter(|&candidate| {
            let mut child = game.snapshot();
            child.play_status(candidate).unwrap();
            is_attack_after_play(&child, Color::Black)
        })
        .collect()
}

fn safe_reply(game: &MateReferee) -> Move {
    game.legal_moves()
        .into_iter()
        .find(|&reply| {
            let mut child = game.snapshot();
            child.play_status(reply) == Ok(Status::Ongoing) && !can_capture(&child)
        })
        .expect("the fixture must allow an escape from check")
}

#[test]
fn articles_21_and_22_disproof_line_replaces_a_longer_rejected_or_incomplete_reply() {
    let mut root = referee(
        "12/9Rk1/11K/12/12/12/12/12/12/12/12/r11 w - 1",
        "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only",
    );
    let first = mv(&root, "2b1a");
    let escape = mv(&root, "2b3b");
    assert!(matches!(
        root.snapshot().play_status(escape),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::PieceExhaustion,
        }))
    ));
    let mut attacking = played(root.snapshot(), &["2b1a"]);
    let marker = mv(&attacking, "3b3a");
    let checked = played(root.snapshot(), &["2b1a", "3b3a"]);
    let root_position = root.position().clone();
    let attacking_position = attacking.position().clone();

    for replay_replies in [true, false] {
        let checked_lookups = std::cell::Cell::new(0);
        let mut advice = LineAdvice {
            lookup: |position: &Position, candidate, remaining| {
                if position == &root_position {
                    match candidate {
                        mv if mv == first => return Some((Claim::Disproof, 1)),
                        mv if mv == escape => return Some((Claim::Disproof, 2)),
                        _ => {}
                    }
                }
                if position == &attacking_position && candidate == marker {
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
            &mut attacking,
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
            &mut root,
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
    let mut root = referee(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let check = mv(&root, "3l2k");
    let checked = played(root.snapshot(), &["3l2k"]);
    let escape = checked
        .legal_moves()
        .into_iter()
        .find(|&reply| {
            let mut child = checked.snapshot();
            child.play_status(reply) == Ok(Status::Ongoing) && checking_moves(&child).is_empty()
        })
        .expect("the fixture must have a reply that leaves no check");
    let result = recorded_disproof(
        &mut root,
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
    let mut root = referee(
        CHECK_CYCLE,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let check = mv(&root, "2d1d");
    let checked = played(root.snapshot(), &["2d1d"]);
    let reply = mv(&checked, "1a2a");
    let continuing = played(checked.snapshot(), &["1a2a"]);
    assert!(!checking_moves(&continuing).is_empty());
    for researched in [false, true] {
        let result = recorded_disproof(
            &mut root,
            3,
            DisproofLine {
                root_attacker_move: Some(check),
                upper_bound_line: None,
            },
            &mut LineAdvice {
                lookup: |_: &Position, _, _| None,
                research: |request: Research<'_>| {
                    researched.then(|| {
                        if request.position == checked.position()
                            && request.path_keys == checked.path_keys()
                        {
                            reply
                        } else {
                            safe_reply(&MateReferee::new(request.position, request.rules))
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
    let mut root = referee(
        &format!("{DISPROOF_LINE_ROOKS} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let checks = checking_moves(&root);
    assert!(checks.len() >= 3);
    let selected = checks[1];
    let checked = |check| {
        let mut child = root.snapshot();
        assert_eq!(child.play_status(check), Ok(Status::Ongoing));
        child
    };
    let positions: Vec<_> = checks.iter().copied().map(checked).collect();
    let replies: Vec<_> = positions.iter().map(safe_reply).collect();
    let rules = root.rules();
    let mut run = |missing| {
        recorded_disproof(
            &mut root,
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
                let game = MateReferee::new(position, rules);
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
            let mut child = checked.snapshot();
            child.play_status(reply) == Ok(Status::Ongoing) && !checking_moves(&child).is_empty()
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
    let mut root = referee(
        &format!("{DISPROOF_LINE_ROOKS} w - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let reply = mv(&root, "1a2a");
    let attacking = played(root.snapshot(), &["1a2a"]);
    let checks = checking_moves(&attacking);
    let &[taller, selected, tied, disproof, ..] = checks.as_slice() else {
        panic!("the fixture must provide at least four checks");
    };
    let positions: Vec<_> = checks
        .iter()
        .map(|&check| {
            let mut child = attacking.snapshot();
            assert_eq!(child.play_status(check), Ok(Status::Ongoing));
            child
        })
        .collect();
    let replies: Vec<_> = positions.iter().map(safe_reply).collect();
    let root_position = root.position().clone();
    for (limit, expected_line, expect_replays) in [
        (4, &[reply, selected, replies[1]][..], checks.as_slice()),
        (3, &[reply][..], &[]),
    ] {
        let mut marker_lookups = Vec::new();
        let mut replayed_checks = Vec::new();
        let result = recorded_disproof(
            &mut root,
            limit,
            DisproofLine {
                root_attacker_move: None,
                upper_bound_line: None,
            },
            &mut LineAdvice {
                lookup: |position: &Position, candidate, remaining| {
                    if position == &root_position {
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
    let mut root = referee(
        &format!("{DISPROOF_LINE_ROOKS} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let check = mv(&root, "8j1j");
    let other_check = mv(&root, "8j8a");
    let checked = played(root.snapshot(), &["8j1j"]);
    let reply = mv(&checked, "1a2a");
    let other_reply = mv(&checked, "1a2b");
    let attacking = played(checked.snapshot(), &["1a2a"]);
    let upper_marker = mv(&attacking, "3e2e");
    let proof_marker = mv(&attacking, "3e3a");
    for prefix in [["8j1j", "1a2a"], ["8j8a", "1a2a"], ["8j1j", "1a2b"]] {
        assert!(checking_moves(&played(root.snapshot(), &prefix)).contains(&upper_marker));
    }
    let rules = root.rules();
    for (limit, prefix, proof, expected_marker) in [
        (5, [check, reply], false, Some(upper_marker)),
        (5, [other_check, reply], false, None),
        (5, [check, other_reply], false, None),
        (5, [check, reply], true, Some(proof_marker)),
        (4, [check, reply], false, None),
    ] {
        let result = recorded_disproof(
            &mut root,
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
                        let game = MateReferee::new(position, rules);
                        safe_reply(&game)
                    };
                    (candidate == reply).then_some((Claim::Disproof, 0))
                },
                research: |_: Research<'_>| panic!("every defending position has an advised reply"),
            },
        );
        if let Some(marker) = expected_marker {
            let mut child = attacking.snapshot();
            assert_eq!(child.play_status(marker), Ok(Status::Ongoing));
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
    let mut root = referee(
        &format!("{DISPROOF_LINE_ROOKS} w - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let reply = mv(&root, "1a2a");
    let attacking = played(root.snapshot(), &["1a2a"]);
    let marker = mv(&attacking, "3e2e");
    let checked = played(attacking, &["3e2e"]);
    let root_position = root.position().clone();
    let rules = root.rules();
    let line = DisproofLine {
        root_attacker_move: None,
        upper_bound_line: None,
    };
    for request in [None, Some(line)] {
        let result = verify(
            &mut ReuseTable::default(),
            VerifyRequest {
                disproof_line: request,
                ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 4)
            },
            &mut ledger(&AtomicBool::new(false), 2_000),
            &mut LineAdvice {
                lookup: |position: &Position, candidate, _| {
                    if position == &root_position {
                        (candidate == reply).then_some((Claim::Disproof, 0))
                    } else if position.side_to_move() == Color::Black {
                        assert!(
                            request.is_some(),
                            "unrecorded disproof must not look up attacker moves"
                        );
                        (candidate == marker).then_some((Claim::Proof, 1))
                    } else {
                        let game = MateReferee::new(position, rules);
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
    let mut root = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let mate = mv(&root, "2c1c");
    let result = verify(
        &mut ReuseTable::default(),
        VerifyRequest {
            disproof_line: Some(DisproofLine {
                root_attacker_move: Some(mate),
                upper_bound_line: None,
            }),
            ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 1)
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
            "lion-counter:protected+promotion:standard+exhaustion:none",
        ),
        (
            "11k/11+e/10N1/12/12/12/12/12/12/12/12/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
    ] {
        let mut root = referee(sfen, codes);
        let replies = root.legal_moves();
        let allows_capture = |reply| {
            let mut child = root.snapshot();
            assert_eq!(child.play_status(reply), Ok(Status::Ongoing));
            can_capture(&child)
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
                ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 1)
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

fn is_attack_after_play(child: &MateReferee, attacker: Color) -> bool {
    // Article 8: the post-move board must allow a single capture of all
    // defending royals, unless this move has already captured the last one.
    let child_position = child.position();
    let royals = child_position.royal_pieces(attacker.opposite());
    if royals.is_empty() {
        return matches!(adjudication(child), Some(GameResult::Win {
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

fn assert_upper_bound(diagram: &MateReferee, verified: &Verified, attacker: Color, height: u32) {
    assert_eq!(diagram.ply(), 0, "replay the prefix for an interior root");
    assert_upper_bound_from(
        Line::new(diagram.position(), diagram.rules()),
        verified,
        attacker,
        height,
    );
}

fn oracle_after_check(diagram: &MateReferee, check: &str) -> Line {
    assert_eq!(diagram.ply(), 0);
    let mut line = Line::new(diagram.position(), diagram.rules());
    line.play_checking_move(Color::Black, mv(diagram, check))
        .unwrap();
    line
}

fn assert_upper_bound_from(mut line: Line, verified: &Verified, attacker: Color, height: u32) {
    assert_eq!(verified.height, height);
    assert_eq!(verified.upper_bound_line.len(), height as usize);
    for &mv in &verified.upper_bound_line {
        line.play_checking_move(attacker, mv).unwrap();
    }
    line.assert_win(attacker);
}

#[test]
fn article_32_royal_capture_only_upper_bound_chooses_a_longest_reply_and_works_without_records() {
    let stop = AtomicBool::new(false);
    for capacity in [128, 0] {
        let mut root = referee(
            &format!("{CONVERGENCE} b - 1"),
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        );
        let mut work = ledger(&stop, 2_000);
        let mut table = ReuseTable::with_max_entries(capacity).unwrap();
        let result = verify(
            &mut table,
            bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 5),
            &mut work,
            &mut Script(CONVERGENCE_ADVICE, Claim::Proof),
        );
        let Verification::Passed(verified) = result else {
            panic!("{result:?}");
        };
        assert_upper_bound(&root, &verified, Color::Black, 5);
        let checked = played(root, &["3d1d"]);
        assert_eq!(
            verified.upper_bound_line[1],
            mv(&checked, "1a2b"),
            "capacity {capacity}"
        );
        assert_eq!(work.stats.reuses(), 0);
    }
}

#[test]
fn articles_21_and_22_upper_bound_skips_a_shorter_first_reply_and_keeps_the_first_tie() {
    // 1a2b takes the go-between and leaves only the rook. exhaustion:standard awards
    // Black the win on that reply; every other reply needs a royal capture.
    let diagram = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only",
    );
    let oracle = oracle_after_check(&diagram, "2c1c");
    let mut root = played(diagram, &["2c1c"]);
    let replies = root.legal_moves();
    let short = mv(&root, "1a2b");
    assert_eq!(replies[0], short);
    assert!(replies.len() >= 3);
    for &reply in &replies {
        let mut after = root.snapshot();
        let status = after.play_status(reply).unwrap();
        if reply == short {
            assert_eq!(
                status,
                Status::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::PieceExhaustion,
                })
            );
        } else {
            assert_eq!(status, Status::Ongoing);
            assert!(can_capture(&after));
        }
    }
    let stop = AtomicBool::new(false);
    let result = verify(
        &mut ReuseTable::default(),
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 2),
        &mut ledger(&stop, 16),
        &mut Known(&[]),
    );
    let Verification::Passed(verified) = result else {
        panic!("{result:?}");
    };
    assert_upper_bound_from(oracle, &verified, Color::Black, 2);
    assert_eq!(verified.upper_bound_line[0], replies[1]);
    assert_eq!(verified.root_move, None);
}

#[test]
fn article_32_royal_capture_only_reused_defender_record_keeps_the_first_equal_reply() {
    let codes = "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only";
    let mut root = referee(BOUNDARY, codes);
    let mut alternative = referee("11k/9KI1/9R2/12/12/12/12/12/12/12/12/12 b - 1", codes);
    let parent = played(root.snapshot(), &["2c1c"]);
    let via_alternative = played(alternative.snapshot(), &["3c1c"]);
    assert_eq!(parent.position(), via_alternative.position());
    let replies = parent.legal_moves();
    assert!(replies.len() >= 2);
    for &reply in &replies {
        let mut child = parent.snapshot();
        assert_eq!(child.play_status(reply).unwrap(), Status::Ongoing);
        assert!(can_capture(&child));
    }

    let stop = AtomicBool::new(false);
    let mut reuse = ReuseTable::with_max_entries(8).unwrap();
    for (game, check, expected_reuses) in [(&mut root, "2c1c", 0), (&mut alternative, "3c1c", 1)] {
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
fn article_32_royal_capture_only_replayed_child_and_reused_parent_follow_different_witnesses() {
    let codes = "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only";
    let mut root = referee("3k8/12/12/N1R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let mut alternative = referee("3k8/12/N11/2R9/5B6/12/12/5RR5/12/12/12/11K b - 1", codes);
    let mut parent = played(root.snapshot(), &["12d11b"]);
    let other_path = played(alternative.snapshot(), &["12c11b"]);
    assert_eq!(parent.position(), other_path.position());
    let saved_reply = mv(&parent, "9a8a");
    let replay_reply = mv(&parent, "9a8b");
    let replies = parent.legal_moves();
    assert!(
        replies.iter().position(|&mv| mv == replay_reply).unwrap()
            < replies.iter().position(|&mv| mv == saved_reply).unwrap()
    );
    let converged = played(parent.snapshot(), &["9a8a"]);
    let earlier = played(parent.snapshot(), &["9a8b"]);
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
        bounded_request(&mut parent, Color::Black, VerifyClaim::BoundedProof, 6),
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
    let diagram = root.position().clone();
    let first = verify_tree(
        (&mut reuse).into(),
        true,
        VerifyRequest {
            root_witness: Some(mv(&root, "12d11b")),
            ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 5)
        },
        &mut ledger(&stop, 2_000),
        &mut Scripted(|position: &Position, candidate| {
            if position == &diagram {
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
            ..bounded_request(&mut alternative, Color::Black, VerifyClaim::BoundedProof, 7)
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

// White's king on 1b can take the gold on 2c, allowing an exhaustion:standard win,
// stay in reach of Black's pieces, or escape to either square on rank a.
const ESCAPE_REPLIES: &str = "12/11k/10G1/10QK/12/12/12/12/12/12/12/12 w - 1";
const ESCAPE_MATES: &[(&str, u32)] = &[("2d5a", 0)];

fn assert_reply_order(game: &MateReferee, replies: &[&str]) {
    let mut legal = game.legal_moves().into_iter();
    assert!(
        replies
            .iter()
            .all(|reply| legal.any(|m| m == mv(game, reply))),
        "expected replies in generation order: {replies:?}"
    );
}

fn assert_black_win(game: &mut MateReferee, text: &str, reason: WinReason) {
    assert_eq!(
        game.play_status(mv(game, text)),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason,
        })),
        "{text}"
    );
}

fn assert_escape_mates(game: &MateReferee, reply: &str, mate: &str) -> MateReferee {
    let mut child = played(game.snapshot(), &[reply]);
    assert!(!can_capture(&child), "{reply}");
    assert_black_win(&mut child, mate, WinReason::Mate);
    child
}

fn bounded_reply_proof(
    table: &mut ReuseTable,
    root: &mut MateReferee,
    check: Option<&str>,
    cap: u32,
    work: &mut Work<'_, '_, '_>,
    advice: &mut dyn Advice,
) -> Verified {
    let verified = run_bounded_reply_proof(table, root, check, cap, work, advice);
    assert_upper_bound(root, &verified, Color::Black, cap);
    verified
}

fn run_bounded_reply_proof(
    table: &mut ReuseTable,
    root: &mut MateReferee,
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
    verified
}

#[test]
fn articles_8_21_and_22_upper_bound_prefers_the_first_escape_over_capture() {
    let mut defender = referee(
        ESCAPE_REPLIES,
        "lion-counter:protected+promotion:standard+exhaustion:standard",
    );
    assert_reply_order(&defender, &["1b2c", "1b1c", "1b2a", "1b1a"]);
    assert_black_win(&mut defender.snapshot(), "1b2c", WinReason::PieceExhaustion);
    assert_black_win(
        &mut played(defender.snapshot(), &["1b1c"]),
        "2d1c",
        WinReason::RoyalCapture,
    );
    for reply in ["1b2a", "1b1a"] {
        assert_escape_mates(&defender, reply, "2d5a");
    }

    let verified = bounded_reply_proof(
        &mut ReuseTable::default(),
        &mut defender,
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
    let mut defender = referee(
        "9K1R/11k/12/11R/12/12/12/12/12/12/12/12 w - 1",
        "lion-counter:protected+promotion:standard+exhaustion:standard",
    );
    assert_reply_order(&defender, &["1b2c", "1b1c"]);
    assert_escape_mates(&defender, "1b2c", "1a1c");
    assert_black_win(
        &mut played(defender.snapshot(), &["1b1c"]),
        "1d1c",
        WinReason::RoyalCapture,
    );

    let verified = bounded_reply_proof(
        &mut ReuseTable::default(),
        &mut defender,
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

fn escape_entries() -> [(MateReferee, &'static str); 2] {
    [
        ("12/11k/9G2/10QK/12/12/12/12/12/12/12/12 b - 1", "3c2c"),
        ("12/11k/12/9GQK/12/12/12/12/12/12/12/12 b - 1", "3d2c"),
    ]
    .map(|(sfen, check)| {
        (
            referee(
                sfen,
                "lion-counter:protected+promotion:standard+exhaustion:standard",
            ),
            check,
        )
    })
}

#[test]
fn articles_8_21_and_22_reused_defender_suffix_restores_the_escape() {
    let [(mut first, first_check), (mut later, later_check)] = escape_entries();
    let defender = played(first.snapshot(), &[first_check]);
    assert_reply_order(&defender, &["1b2c", "1b1c", "1b2a", "1b1a"]);
    assert_eq!(
        defender.position(),
        played(later.snapshot(), &[later_check]).position()
    );
    let reply = mv(&defender, "1b2a");
    let mate = mv(&played(defender, &["1b2a"]), "2d5a");

    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(8).unwrap();
    let mut work = ledger(&stop, 32);
    let initial = bounded_reply_proof(
        &mut table,
        &mut first,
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
        &mut later,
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
fn articles_8_21_and_22_two_reused_escapes_outrank_a_replayed_capture() {
    let mut defender = referee(
        ESCAPE_REPLIES,
        "lion-counter:protected+promotion:standard+exhaustion:standard",
    );
    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(8).unwrap();
    bounded_reply_proof(
        &mut table,
        &mut defender,
        None,
        2,
        &mut ledger(&stop, 32),
        &mut Script(ESCAPE_MATES, Claim::Proof),
    );

    let mut work = ledger(&stop, 32);
    let reused = bounded_reply_proof(
        &mut table,
        &mut defender,
        None,
        2,
        &mut work,
        &mut Known(&[]),
    );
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
fn articles_8_21_and_22_escape_tie_compares_replayed_and_saved_heights_independently() {
    let [(mut first, first_check), (mut later, later_check)] = escape_entries();
    let mut defender = played(first.snapshot(), &[first_check]);
    assert_reply_order(&defender, &["1b2c", "1b1c", "1b2a", "1b1a"]);
    let first_escape = played(defender.snapshot(), &["1b2a"]);
    let second_escape = played(defender.snapshot(), &["1b1a"]);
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
    let verified = run_bounded_reply_proof(
        &mut table,
        &mut defender,
        None,
        4,
        &mut ledger(&stop, 32),
        &mut advice,
    );
    assert_upper_bound_from(
        oracle_after_check(&first, first_check),
        &verified,
        Color::Black,
        4,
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
        &mut first,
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
        &mut later,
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
fn proof_reuses_only_fitting_child_records_below_a_pushed_tall_record() {
    let [(mut root, check), _] = escape_entries();
    let defender = played(root.snapshot(), &[check]);
    let short = played(defender.snapshot(), &["1b2a"]);
    let tall = played(defender.snapshot(), &["1b1a"]);
    let mut table = ReuseTable::with_max_entries(4).unwrap();
    table.insert(
        search_key(defender.position()),
        defender.position(),
        4,
        Some(mv(&defender, "1b1a")),
    );
    table.insert(
        search_key(short.position()),
        short.position(),
        1,
        Some(mv(&short, "2d5a")),
    );
    table.insert(
        search_key(tall.position()),
        tall.position(),
        3,
        Some(mv(&tall, "2d4d")),
    );

    // The defender has two plies left and each child has one: replay the
    // defender and tall child, but take the one-ply win from the short record.
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 32);
    let verified = bounded_reply_proof(
        &mut table,
        &mut root,
        Some(check),
        3,
        &mut work,
        &mut Script(ESCAPE_MATES, Claim::Proof),
    );
    assert_eq!(
        verified.upper_bound_line,
        [mv(&root, check), mv(&defender, "1b2a"), mv(&short, "2d5a")]
    );
    assert_eq!(work.stats.reuses(), 1);
}

#[test]
fn articles_20_and_21_upper_bound_prefers_mate_after_capturing_only_one_royal() {
    let mut defender = referee(
        "8Q1k1/10+e1/11N/11K/12/12/12/12/12/12/12/12 w - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    assert_reply_order(&defender, &["2a3b", "2b3c"]);
    let royals = |game: &MateReferee| game.position().royal_pieces(Color::White).popcount();
    let mut ignored = played(defender.snapshot(), &["2a3b"]);
    assert_eq!(royals(&ignored), 2);
    assert_black_win(&mut ignored, "1c2b3b", WinReason::RoyalCapture);
    assert_eq!(royals(&ignored), 0);

    let escaped = played(defender.snapshot(), &["2b3c"]);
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
        let child = played(defender.snapshot(), &[reply]);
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
        &mut defender,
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
    let root = referee(
        "11k/10KR/12/12/12/12/12/12/12/12/12/R11 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let captures: Vec<_> = root
        .legal_moves()
        .into_iter()
        .filter(|&mv| {
            matches!(
                root.snapshot().play_status(mv),
                Ok(Status::Finished(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::RoyalCapture,
                }))
            )
        })
        .collect();
    assert!(captures.len() >= 2, "{captures:?}");
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    let other = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    table.insert(search_key(root.position()), other.position(), 1, None);
    assert_eq!(record_at(&table, &root), Lookup::KeyCollision);

    let key = search_key(root.position());
    let mut replay = root;
    let line = UpperBound {
        height: 1,
        reversed_prefix: vec![],
    }
    .checked_line(&mut replay, Color::Black, &table)
    .expect("the colliding record must not hide the final capture");
    assert_eq!(line, [captures[0]]);
    assert_eq!(replay.path_keys(), &[key]);
    assert_eq!(replay.status(), Status::Ongoing);
    assert_eq!(
        replay.play_status(line[0]),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture,
        }))
    );
}

#[test]
fn checked_line_does_not_attempt_capture_with_more_than_one_ply_missing() {
    let mut replay = referee(
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    assert_black_win(&mut replay.snapshot(), "1b1a", WinReason::RoyalCapture);
    let result = UpperBound {
        height: 2,
        reversed_prefix: vec![],
    }
    .checked_line(&mut replay, Color::Black, &ReuseTable::default());
    assert_eq!(result, None);
    assert_eq!(replay.status(), Status::Ongoing);
}

#[test]
fn checked_line_rejects_a_wrong_record_height_or_move() {
    let root = referee(
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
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
            .checked_line(&mut root.snapshot(), Color::Black, &table)
            .is_none()
        );
    }
}

#[test]
fn article_22_a_reply_ending_in_exhaustion_needs_no_further_royal_capture() {
    let root = referee(
        "12/12/12/12/12/5k6/12/12/12/5R6/9p2/K11 w - 1",
        "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only",
    );
    let mut child = root.snapshot();
    assert_eq!(
        child.play_status(mv(&root, "3k3l")),
        Ok(Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::PieceExhaustion,
        })),
    );
    assert!(can_capture(&child));
    let tree = Tree {
        claim: VerifyClaim::BoundedProof,
        max_ply: 1,
        ..proof_tree(&root)
    };
    assert!(matches!(tree.leaf(&child, 1, false), Some(Outcome::Passed)));
}

#[test]
fn articles_21_and_22_bounded_proof_rejects_ongoing_draw_and_defender_win_at_limit() {
    let stop = AtomicBool::new(false);
    for (sfen, codes, text, expected_status, reason) in [
        (
            BOUNDARY,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
            "2c1c",
            Status::Ongoing,
            MateReason::Contradiction,
        ),
        (
            "11k/11R/12/12/12/12/12/12/12/12/12/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only",
            "1a1b",
            Status::Finished(GameResult::Draw {
                reason: minase_core::DrawReason::PieceExhaustion,
            }),
            MateReason::ApproxImmediateDraw,
        ),
        (
            "11k/12/12/12/12/12/12/12/12/12/r11/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only",
            "12k12l",
            Status::Finished(GameResult::Win {
                winner: Color::White,
                reason: WinReason::RoyalCapture,
            }),
            MateReason::Contradiction,
        ),
    ] {
        let mut root = referee(sfen, codes);
        let witness = mv(&root, text);
        let mut after = root.snapshot();
        assert_eq!(after.play_status(witness), Ok(expected_status));
        // Check this exact reply as well: at a universal defender node the
        // traversal may already have a contradiction from a different reply.
        let tree = Tree {
            claim: VerifyClaim::BoundedProof,
            max_ply: 1,
            ..proof_tree(&root)
        };
        let Some(Outcome::Rejected { failure, .. }) = tree.leaf(&after, 1, true) else {
            panic!("{text}: a bound-one proof must reject this branch");
        };
        assert_eq!(failure, Failure::new(reason, after.position()));

        let mut work = ledger(&stop, 32);
        let result = verify(
            &mut ReuseTable::default(),
            VerifyRequest {
                root_witness: Some(witness),
                ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedProof, 1)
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
fn articles_32_and_34_disproof_uses_the_cutoff_without_replaying_a_return() {
    let mut root = referee(
        CHECK_CYCLE,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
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
        let result = verify(
            &mut table,
            bounded_request(&mut root, Color::Black, claim, limit),
            &mut work,
            &mut Script(CYCLE_REPLIES, Claim::Disproof),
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
        assert_eq!(work.stats.reuses(), 0);
    }

    // Identical tips and an royal-capture-only reply that leaves Black a check. A one-visit
    // budget suffices only when that reply reaches an already-seen position.
    let mut before_return = played(root, &CHECK_CYCLE_MOVES[..3]);
    let mut fresh = before_return.snapshot();
    let reply = mv(&fresh, CHECK_CYCLE_MOVES[3]);
    for (root, recurs) in [(&mut before_return, true), (&mut fresh, false)] {
        let mut work = ledger(&stop, 1);
        let result = verify(
            &mut table,
            bounded_request(root, Color::Black, VerifyClaim::BoundedDisproof, 6),
            &mut work,
            &mut Script(CYCLE_REPLIES, Claim::Disproof),
        );
        if recurs {
            assert_eq!(passed(&result).root_move, Some(reply));
        } else {
            assert!(
                matches!(
                    result,
                    Verification::Incomplete(Failure {
                        reason: MateReason::NodeBudget,
                        ..
                    })
                ),
                "{result:?}"
            );
        }
        assert_eq!(work.stats.verifier_positions(), 1);
    }
}

#[test]
fn articles_21_to_23_bounded_disproof_rejects_each_attacker_win_at_the_limit() {
    let stop = AtomicBool::new(false);
    for (sfen, codes, text, win_reason, mate_reason) in [
        (
            BOUNDARY,
            "lion-counter:protected+promotion:standard+exhaustion:none",
            "2c1c",
            WinReason::Mate,
            MateReason::Contradiction,
        ),
        (
            "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
            "1b1a",
            WinReason::RoyalCapture,
            MateReason::Contradiction,
        ),
        (
            "10PK/10PP/8n3/12/12/12/12/12/12/12/12/k11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
            "4c3c",
            WinReason::Stalemate,
            MateReason::Contradiction,
        ),
        (
            "K11/12/12/12/12/12/12/7B4/12/9p2/12/11k b - 1",
            "lion-counter:protected+promotion:standard+exhaustion:standard",
            "5h3j",
            WinReason::PieceExhaustion,
            MateReason::ApproxImmediateWin,
        ),
    ] {
        let mut root = referee(sfen, codes);
        let attacker = root.position().side_to_move();
        let mut terminal = root.snapshot();
        assert!(matches!(
            terminal.play_status(mv(&root, text)),
            Ok(Status::Finished(_))
        ));
        assert_eq!(
            adjudication(&terminal),
            Some(GameResult::Win {
                winner: attacker,
                reason: win_reason
            })
        );
        let mut work = ledger(&stop, 128);
        let result = verify(
            &mut ReuseTable::with_max_entries(8).unwrap(),
            bounded_request(&mut root, attacker, VerifyClaim::BoundedDisproof, 1),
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
        let mut root = referee(
            sfen,
            "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only",
        );
        let mut terminal = root.snapshot();
        assert!(matches!(
            terminal.play_status(mv(&root, text)),
            Ok(Status::Finished(_))
        ));
        match adjudication(&terminal) {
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
                ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 2)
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

fn bound_at(table: &LowerBoundTable, game: &MateReferee) -> Option<Guarantee> {
    table.lookup(search_key(game.position()), game.position())
}

#[test]
fn article_34_bounded_disproof_registers_the_cycle_start_not_its_interior() {
    let mut root = played(
        referee(
            "12/11k/12/9R2/12/12/12/12/12/12/12/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &["1b1a"],
    );
    let start = played(root.snapshot(), &["3d1d"]);
    let interior = played(root.snapshot(), &["3d1d", "1a2a"]);
    let rules = root.rules();
    let mut advice = Scripted(|position: &Position, reply| {
        Script(CYCLE_REPLIES, Claim::Disproof)
            .advice_for(position, reply)
            .or_else(|| {
                // Advise an ordinary escape on the checks that do not enter the cycle.
                let mut child = MateReferee::new(position, rules);
                (child.play_status(reply) == Ok(Status::Ongoing) && !can_capture(&child))
                    .then_some((Claim::Disproof, 2))
            })
    });
    let mut table = LowerBoundTable::for_test(32, 144);
    let (result, _) = verify_bounded_disproof(
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 7),
        Some(&mut table),
        &mut advice,
    );
    assert_eq!(passed(&result).root_move, None);
    assert_eq!(bound_at(&table, &start), Some(Guarantee::Unbounded));
    assert_eq!(bound_at(&table, &interior), None);
    assert_eq!(bound_at(&table, &root), None);

    let (reused, stats) = verify_bounded_disproof(
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 7),
        Some(&mut table),
        &mut advice,
    );
    assert_eq!(reused, result);
    assert!(stats.reuses() > 0);
}

#[test]
fn article_34_cutoff_inside_a_cycle_yields_a_finite_bound() {
    let mut entry = referee(
        CHECK_CYCLE_WITH_ENTRY,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let start = played(entry.snapshot(), &["3d1d"]);
    // Returning to depth one takes four plies. Cutting off one ply earlier
    // leaves three plies between the cycle start and the cutoff.
    let mut table = LowerBoundTable::for_test(16, 144);
    verify_bounded_disproof(
        bounded_request(&mut entry, Color::Black, VerifyClaim::BoundedDisproof, 4),
        Some(&mut table),
        &mut Script(CYCLE_REPLIES, Claim::Disproof),
    );
    assert_eq!(bound_at(&table, &start), Some(Guarantee::Finite(3)));
}

const CYCLE_ENTRY_PATH: &[&str] = &["3d1d", "1a2a", "1d2d", "2a1a"];

#[test]
fn bounded_lower_bound_must_cover_the_requested_child_horizon() {
    let mut checked = played(
        referee(
            CHECK_CYCLE,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &["2d1d"],
    );
    let mut fresh = checked.snapshot();
    use Guarantee::{Finite, Unbounded};
    for (case, root, reply_text, advice, guarantees) in [
        (
            "fresh root, known reply",
            &mut fresh,
            "1a2a",
            CYCLE_REPLIES,
            &[
                (Finite(0), 0, None, Some(Finite(1))),
                (Finite(1), 1, Some(1), None),
            ][..],
        ),
        (
            "prefix, root witness",
            &mut checked,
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
        let child = played(root.snapshot(), &[reply_text]);
        for &(guarantee, reuses, visits, updated) in guarantees {
            let mut table = LowerBoundTable::for_test(8, 144);
            table.insert(search_key(child.position()), child.position(), guarantee);
            let mut advice = Script(advice, Claim::Disproof);
            let (result, stats) = verify_bounded_disproof(
                VerifyRequest {
                    root_witness: Some(reply),
                    ..bounded_request(root, Color::Black, VerifyClaim::BoundedDisproof, 2)
                },
                Some(&mut table),
                &mut advice,
            );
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

            let (cutoff, stats) = verify_bounded_disproof(
                VerifyRequest {
                    root_witness: Some(reply),
                    ..bounded_request(root, Color::Black, VerifyClaim::BoundedDisproof, 1)
                },
                Some(&mut table),
                &mut advice,
            );
            assert_eq!(passed(&cutoff).root_move, Some(reply), "{context:?}");
            assert_eq!(stats.reuses(), 0, "cutoff: {context:?}");
        }
    }
}

#[test]
fn article_21_a_terminal_win_cannot_be_replaced_by_a_lower_bound() {
    let mut root = referee(
        BOUNDARY,
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let mut terminal = root.snapshot();
    terminal.play_status(mv(&root, "2c1c")).unwrap();
    assert_eq!(
        adjudication(&terminal),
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
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 2),
        Some(&mut table),
        &mut Script(&[], Claim::Disproof),
    );
    assert!(matches!(result, Verification::Rejected(_)), "{result:?}");
}

#[test]
fn article_34_attacking_frame_keeps_the_shallowest_return_independent_of_the_minimum_guarantee() {
    let root = referee(
        CHECK_CYCLE,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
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
        let mut frame = tree.frame(&root, true, false, None);
        for child in children {
            frame.observe_bounded_child(child);
        }
        let pass = frame.bounded_pass(root.position(), &mut table, 2, 0);
        assert_eq!(pass.guarantee, Guarantee::Finite(3));
        assert_eq!(pass.min_return_depth, Some(1));
        assert_eq!(bound_at(&table, &root), None);
    }
}

#[test]
fn article_21_a_direct_escape_that_leaves_no_attack_registers_an_unbounded_guarantee() {
    let start = referee(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut root = played(start, &["3l2k"]);

    let mut table = LowerBoundTable::for_test(4, 144);
    let (result, _) = verify_bounded_disproof(
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 2),
        Some(&mut table),
        &mut Script(&[], Claim::Disproof),
    );
    let reply = passed(&result).root_move.expect("the defender must answer");
    let mut escaped = root;
    assert_eq!(escaped.play_status(reply), Ok(Status::Ongoing));
    assert!(checking_moves(&escaped).is_empty());
    assert_eq!(bound_at(&table, &escaped), Some(Guarantee::Unbounded));
}

#[test]
fn article_34_recording_a_disproof_path_does_not_reuse_a_bound() {
    let mut root = played(
        referee(
            CHECK_CYCLE,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &["2d1d"],
    );
    let escape = mv(&root, "1a2a");
    let attacker = played(root.snapshot(), &["1a2a"]);
    let check = mv(&attacker, "1d2d");
    let checked_again = played(attacker.snapshot(), &["1d2d"]);
    let following_reply = mv(&checked_again, "2a1a");
    let mut table = LowerBoundTable::for_test(8, 144);
    table.insert(
        search_key(attacker.position()),
        attacker.position(),
        Guarantee::Unbounded,
    );
    let (unrecorded, stats) = verify_bounded_disproof(
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 4),
        Some(&mut table),
        &mut Script(CYCLE_REPLIES, Claim::Disproof),
    );
    assert_eq!(passed(&unrecorded).root_move, Some(escape));
    assert_eq!(stats.reuses(), 1);
    assert_eq!(stats.verifier_positions(), 1);

    let line = [escape, check];
    let (result, stats) = verify_bounded_disproof(
        VerifyRequest {
            disproof_line: Some(DisproofLine {
                root_attacker_move: None,
                upper_bound_line: Some(&line),
            }),
            ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 4)
        },
        Some(&mut table),
        &mut Script(CYCLE_REPLIES, Claim::Disproof),
    );
    assert_eq!(stats.reuses(), 0);
    assert_eq!(passed(&result).root_move, Some(escape));
    assert_eq!(
        passed(&result).disproof_line,
        [escape, check, following_reply]
    );
}

#[test]
fn article_34_a_recorded_return_replaces_the_rejected_reply_and_its_suffix() {
    let mut root = referee(
        CHECK_CYCLE,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let returned_from = played(root.snapshot(), &CHECK_CYCLE_MOVES[..3]);
    let failed = played(returned_from.snapshot(), &["2a3b"]);
    let checked_after_failure = played(failed.snapshot(), &["2d3d"]);
    let closed_line = CHECK_CYCLE_MOVES
        .iter()
        .scan(root.snapshot(), |game, text| {
            let mv = mv(game, text);
            game.play_status(mv).unwrap();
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
            ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 8)
        },
        Some(&mut table),
        &mut advice,
    );
    assert!(tried_failed);
    assert_eq!(passed(&result).disproof_line, closed_line);
}

#[test]
fn articles_21_and_22_cutoff_and_adjudicated_leaves_do_not_get_bounded_records() {
    for (sfen, rules, reply, limit, ongoing) in [
        (
            "11k/12/12/11R/12/12/12/12/12/12/12/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
            "1a2a",
            1,
            true,
        ),
        (
            "11k/11R/12/12/12/12/12/12/12/12/12/K11 w - 1",
            "lion-counter:protected+promotion:standard+exhaustion:standard+royal-capture-only",
            "1a1b",
            2,
            false,
        ),
    ] {
        let mut root = referee(sfen, rules);
        let choice = mv(&root, reply);
        let mut child = root.snapshot();
        let status = child.play_status(choice).unwrap();
        assert_eq!(status == Status::Ongoing, ongoing);
        let mut table = LowerBoundTable::for_test(4, 144);
        let (result, _) = verify_bounded_disproof(
            VerifyRequest {
                root_witness: Some(choice),
                ..bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, limit)
            },
            Some(&mut table),
            &mut Script(&[], Claim::Disproof),
        );
        assert_eq!(passed(&result).root_move, Some(choice));
        assert_eq!(bound_at(&table, &child), None);
    }
}

fn disproof_frames(root: &MateReferee, moves: &[&str]) -> Vec<Frame> {
    replay_frames(
        &Tree {
            claim: VerifyClaim::UnboundedDisproof,
            ..proof_tree(root)
        },
        root,
        moves,
    )
}

fn replay_frames(tree: &Tree, root: &MateReferee, moves: &[&str]) -> Vec<Frame> {
    let mut game = root.snapshot();
    let mut frames = vec![tree.frame(&game, true, false, None)];
    for &text in moves {
        game = played(game, &[text]);
        frames.push(tree.frame(&game, true, false, None));
    }
    frames
}

#[test]
fn article_34_verifier_does_not_reuse_a_defence_that_returns_to_a_winning_ancestor() {
    let mut root = referee(
        &format!("{CONVERGENCE} b - 1"),
        "lion-counter:protected+promotion:standard+exhaustion:none",
    );
    let first = played(root.snapshot(), &["3d1d", "1a2a", "1d2d"]);
    let other = played(root.snapshot(), &["3d1d", "1a2b", "1d2d"]);
    let b = played(first.snapshot(), &["2a1b", "2d1d"]);
    let other_b = played(other.snapshot(), &["2b1b", "2d1d"]);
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
        unbounded_request(&mut root, Claim::Disproof, 12, false, None),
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
fn article_34_verifier_registers_the_closed_cycle_but_not_the_frame_just_below_it() {
    let codes = "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only";
    let mut root = referee("r11/10k1/12/10R1/12/12/12/12/12/12/12/K11 w - 1", codes);
    let mut other = referee("r11/11k/12/10R1/12/12/12/12/12/12/12/K11 w - 1", codes);
    let start = played(root.snapshot(), &["2b1a"]);
    let interior = played(root.snapshot(), &["2b1a", "2d1d"]);
    let last_reply = played(root.snapshot(), &["2b1a", "2d1d", "1a2a", "1d2d"]);
    let other_entry = played(other.snapshot(), &["1b1a"]);
    assert_eq!(start.position(), other_entry.position());

    // White shuttles between 1a and 2a in the cycle. Any different check
    // lets White take Black's king immediately with the distant rook.
    let cycle_plies = 4;
    let entry = mv(&root, "2b1a");
    let root_position = root.position().clone();
    let advice = |position: &Position, candidate| {
        if position == &root_position {
            return (candidate == entry).then_some((Claim::Disproof, 0));
        }
        let reply = if position == interior.position() {
            "1a2a"
        } else if position == last_reply.position() {
            "2a1a"
        } else {
            "12a12l"
        };
        Script(&[(reply, 0)], Claim::Disproof).advice_for(position, candidate)
    };
    let stop = AtomicBool::new(false);
    let mut table = ReuseTable::with_max_entries(32).unwrap();
    let result = verify(
        &mut table,
        bounded_request(
            &mut root,
            Color::Black,
            VerifyClaim::UnboundedDisproof,
            cycle_plies + 1,
        ),
        &mut ledger(&stop, 128),
        &mut Scripted(advice),
    );
    assert_eq!(passed(&result).root_move, Some(entry));
    assert_eq!(record_at(&table, &interior), Lookup::Miss);
    assert_eq!(
        record_at(&table, &start).remaining_plies(),
        Some(cycle_plies)
    );

    // One visit allows the other entry into the same position but cannot
    // replay any of the four moves. Only a fitting record can pass.
    let other_move = mv(&other, "1b1a");
    let mut work = ledger(&stop, 1);
    let result = verify_tree(
        (&mut table).into(),
        true,
        bounded_request(
            &mut other,
            Color::Black,
            VerifyClaim::UnboundedDisproof,
            cycle_plies + 1,
        ),
        &mut work,
        &mut Script(&[("1b1a", 0)], Claim::Disproof),
    );
    assert_eq!(passed(&result).root_move, Some(other_move));
    assert_eq!(work.stats.reuses(), 1);
    assert_eq!(work.stats.verifier_positions(), 1);

    let mut work = ledger(&stop, 1);
    let result = verify_tree(
        (&mut table).into(),
        true,
        bounded_request(
            &mut other,
            Color::Black,
            VerifyClaim::UnboundedDisproof,
            cycle_plies,
        ),
        &mut work,
        &mut Script(&[("1b1a", 0)], Claim::Disproof),
    );
    assert!(
        matches!(
            result,
            Verification::Incomplete(Failure {
                reason: MateReason::NodeBudget,
                ..
            })
        ),
        "{result:?}"
    );
    assert_eq!(work.stats.reuses(), 0);
    assert_eq!(work.stats.verifier_positions(), 1);
}

#[test]
fn a_closed_disproof_that_cannot_be_recorded_supplies_no_record_to_its_parent() {
    let root = referee(
        CHECK_CYCLE,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut frames = disproof_frames(&root, &CHECK_CYCLE_MOVES[..1]);
    let mut frame = frames.pop().unwrap();
    let current = played(root.snapshot(), &CHECK_CYCLE_MOVES[..1]);
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    table.insert(search_key(root.position()), root.position(), 4, None);
    frame.observe_passed_child(Some(Pass {
        remaining_plies: 2,
        min_return_depth: Some(1),
    }));
    assert!(
        frame
            .pass_record(current.position(), &mut table, 1, 0, false)
            .is_none()
    );
    assert_eq!(record_at(&table, &current), Lookup::Miss);
}

#[test]
fn an_existing_disproof_record_replaces_both_the_height_and_return_dependency() {
    let root = referee(
        CHECK_CYCLE,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let mut frames = disproof_frames(&root, &CHECK_CYCLE_MOVES[..1]);
    let mut frame = frames.pop().unwrap();
    let current = played(root.snapshot(), &CHECK_CYCLE_MOVES[..1]);
    let mut table = ReuseTable::with_max_entries(1).unwrap();
    table.insert(frame.key, current.position(), 4, None);
    frame.observe_passed_child(Some(Pass {
        remaining_plies: 2,
        min_return_depth: Some(0),
    }));
    let pass = frame
        .pass_record(current.position(), &mut table, 1, 0, false)
        .unwrap();
    assert_eq!(pass.remaining_plies, 4);
    assert_eq!(pass.min_return_depth, None);
}

#[test]
fn article_34_every_check_used_to_pass_contributes_its_return_depth() {
    let root = referee(
        CHECK_CYCLE,
        "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
    );
    let current = played(root.snapshot(), &CHECK_CYCLE_MOVES[..2]);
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
            .pass_record(current.position(), &mut table, 2, 0, false)
            .unwrap();
        assert_eq!(pass.min_return_depth, Some(1), "{children:?}");
        assert_eq!(pass.remaining_plies, 7, "{children:?}");
        assert_eq!(record_at(&table, &current), Lookup::Miss, "{children:?}");
    }
}

#[test]
fn article_34_return_at_the_limit_rejects_proof_and_passes_disproof_in_one_visit() {
    let mut root = played(
        referee(
            CHECK_CYCLE,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &CHECK_CYCLE_MOVES[..3],
    );
    let return_move = mv(&root, "2a1a");
    let diagram_key = root.path_keys()[0];
    let root_key = search_key(root.position());
    let stop = AtomicBool::new(false);

    let proof = verify(
        &mut ReuseTable::default(),
        bounded_request(&mut root, Color::Black, VerifyClaim::UnboundedProof, 1),
        &mut ledger(&stop, 16),
        &mut Script(&[], Claim::Proof),
    );
    assert_eq!(
        proof,
        Verification::Rejected(Failure {
            reason: MateReason::ApproxRepetition,
            key: diagram_key,
        })
    );

    for (case, claim, limit) in [
        ("unbounded at the limit", VerifyClaim::UnboundedDisproof, 1),
        (
            "unbounded before the limit",
            VerifyClaim::UnboundedDisproof,
            5,
        ),
        ("bounded before the limit", VerifyClaim::BoundedDisproof, 5),
    ] {
        let mut work = ledger(&stop, 1);
        let disproof = verify(
            &mut ReuseTable::default(),
            bounded_request(&mut root, Color::Black, claim, limit),
            &mut work,
            &mut Script(&[("2a1a", 0)], Claim::Disproof),
        );
        assert_eq!(passed(&disproof).root_move, Some(return_move), "{case}");
        assert_eq!(work.stats.verifier_positions(), 1, "{case}");
        assert_eq!(work.stats.reuses(), 0, "{case}");
        assert_eq!(root.ply(), 3);
        assert_eq!(search_key(root.position()), root_key);
    }
}

#[test]
fn article_34_disproof_return_before_the_verification_root_cannot_supply_either_table() {
    let mut root = played(
        referee(
            CHECK_CYCLE_WITH_ENTRY,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &CYCLE_ENTRY_PATH[..3],
    );
    let return_move = mv(&root, "2a1a");
    let parent = played(
        referee(
            CHECK_CYCLE_WITH_ENTRY,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        CYCLE_ENTRY_PATH,
    );
    let target = played(
        referee(
            CHECK_CYCLE_WITH_ENTRY,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &["3d1d"],
    );
    assert!(checking_moves(&parent).contains(&mv(&parent, "2d1d")));
    assert_eq!(target.ply(), 1);
    assert_eq!(root.ply(), 3);
    let stop = AtomicBool::new(false);
    let mut reuse = ReuseTable::with_max_entries(16).unwrap();
    let mut lower_bound = LowerBoundTable::for_test(16, 144);
    for claim in [VerifyClaim::UnboundedDisproof, VerifyClaim::BoundedDisproof] {
        let result = verify(
            VerifyTables {
                reuse: &mut reuse,
                lower_bound: Some(&mut lower_bound),
            },
            bounded_request(&mut root, Color::Black, claim, 7),
            &mut ledger(&stop, 128),
            &mut Script(CYCLE_REPLIES, Claim::Disproof),
        );
        assert_eq!(passed(&result).root_move, Some(return_move));
        assert_eq!(bound_at(&lower_bound, &parent), None);
        assert_eq!(bound_at(&lower_bound, &target), None);
        assert_eq!(bound_at(&lower_bound, &root), None);
        assert_eq!(record_at(&reuse, &parent), Lookup::Miss);
        assert_eq!(record_at(&reuse, &target), Lookup::Miss);
        assert_eq!(record_at(&reuse, &root), Lookup::Miss);
    }
}

#[test]
fn article_34_5_a_hypothetical_return_does_not_refute_mate_but_explains_rejection() {
    // The first rook still covers the king after White's putative return to 1a.
    // The second rook closes off the last real escape when it returns to 2c.
    let mut mated = played(
        referee(
            "11k/12/10R1/9K1R/12/12/12/12/12/12/12/12 b - 1",
            "lion-counter:protected+promotion:standard+exhaustion:none",
        ),
        &["2c3c", "1a1b"],
    );
    assert_black_win(&mut mated, "3c2c", WinReason::Mate);

    let tree = Tree {
        claim: VerifyClaim::UnboundedDisproof,
        ..proof_tree(&mated)
    };
    let Some(Outcome::Rejected { failure, .. }) = tree.leaf(&mated, 1, false) else {
        panic!("the position-only mate must reject the disproof");
    };
    assert_eq!(
        failure,
        Failure::new(MateReason::ApproxRepetition, mated.position())
    );
}

#[test]
fn a_key_collision_aborts_before_a_passing_defence_and_restores_the_root() {
    use super::super::referee::test_support::occupy_key;

    let mut root = played(
        referee(
            CHECK_CYCLE,
            "lion-counter:protected+promotion:standard+exhaustion:none+royal-capture-only",
        ),
        &CHECK_CYCLE_MOVES[..2],
    );
    let check = checking_moves(&root)[0];
    let mut checked = root.snapshot();
    assert_eq!(checked.play_status(check), Ok(Status::Ongoing));
    let collision = played(checked.snapshot(), &["2a3b"]);
    let backup = played(checked, &["2a3a"]);
    assert_eq!(root.recurs(backup.position()), None);

    let root_position = root.position().clone();
    let keys = root.path_keys().to_vec();
    let stop = AtomicBool::new(false);
    let mut work = ledger(&stop, 32);
    occupy_key(&mut root, search_key(collision.position()));

    let result = verify(
        &mut ReuseTable::default(),
        bounded_request(&mut root, Color::Black, VerifyClaim::BoundedDisproof, 2),
        &mut work,
        &mut Script(&[("2a3b", 0), ("2a3a", 1)], Claim::Disproof),
    );
    assert!(matches!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::Contradiction,
            ..
        })
    ));
    // The backup would pass at the cutoff, but only the entry check and
    // the colliding reply may be visited.
    assert_eq!(work.stats.verifier_positions(), 2);
    assert_eq!(work.stats.contradictions(), 1);
    assert_eq!(root.ply(), 2);
    assert_eq!(root.path_keys(), keys);
    assert_eq!(root.position(), &root_position);
    assert_eq!(root.status(), Status::Ongoing);
}
