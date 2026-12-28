use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::atomic::AtomicBool;

use minase_core::Color::{Black, White};
use minase_core::PieceKind::{
    Bishop, CrownPrince, DrunkElephant, HornedFalcon, King, Lion, Pawn, Rook,
};
use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::rng::XorShift64;
use minase_core::rules::ExhaustionRule;
use minase_core::test_util::{position, position_from_codes, sq};
use minase_core::{Game, GameResult, GameStatus, PieceCode, Rules, WinReason};

use super::*;
use crate::search::mate::referee::{MateReferee, Status};
use crate::search::mate::{MateStats, ZeroClock};

#[test]
fn article_12_4_advice_restores_both_captures_before_probing_a_sibling() {
    let rules = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only".parse::<Rules>().unwrap();
    let position = parse_extended_sfen(
        "10k1/12/12/6p5/7p4/6N5/12/12/12/12/12/K11 b - 1",
        rules.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let game = Game::from_position(rules, position);
    let double_capture = usi::parse(game.position(), "6f5e6d").unwrap();
    let quiet = usi::parse(game.position(), "6f6e").unwrap();
    let mut child = game.clone();
    child.play(double_capture).unwrap();
    let key = search_key(child.position());

    let mut table = Table::new(1).unwrap();
    table.advance();
    assert!(!table.store(key, Record::solved(Claim::Proof, 5)));
    let mut advice = Dfpn::new(&mut table, Color::Black, rules.moves);
    let mut scratch = game.position().clone();
    assert_eq!(
        advice.lookup(&mut scratch, double_capture, 7),
        Some((Claim::Proof, 5))
    );
    assert_eq!(&scratch, game.position());
    assert_eq!(advice.lookup(&mut scratch, quiet, 7), None);
    assert_eq!(&scratch, game.position());
}

#[test]
fn article_34_converging_defenses_do_not_repeat_across_siblings() {
    let referee = capture_referee("1n1n8/12/12/12/12/12/12/12/12/12/9KRl/11k w - 1");
    let after_pass = |pass| {
        let mut branch = MateReferee::new(referee.position(), referee.rules());
        play_open(&mut branch, &[pass]);
        branch.position().clone()
    };
    // Each lion's jitto gives up the turn without changing the board.
    assert_eq!(after_pass("11a10a11a"), after_pass("9a8a9a"));

    // The lance is blocked by its king. If the king moves, Black can take it
    // immediately. After any lion move, 2k2l checks, and every reply still
    // leaves the royal capturable: 2k and 2l are guarded by the black king.
    let mut table = Table::new(1).unwrap();
    let mut search = Dfpn::new(&mut table, Black, referee.rules().moves);
    search.enter_bounded();
    // Occupy the only slot so the first pass cannot supply a proof to the second.
    assert!(!search.table.store(
        search_key(referee.position()),
        Record::solved(Claim::Proof, 4),
    ));
    let stop = AtomicBool::new(false);
    let mut ledger = work(&stop);
    ledger.limit = 256;
    let report = search
        .search(bounded_request(&referee, 0, 4), &mut ledger)
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
}

#[test]
fn path_table_reset_replaces_the_path() {
    let mut path = PathTable::default();
    path.reset(&[22]);
    path.push(33);
    assert_eq!(path.repeat(22), Some(0));
    assert_eq!(path.repeat(33), Some(1));

    path.reset(&[55]);
    for key in [22, 33] {
        assert_eq!(path.repeat(key), None);
    }
    assert_eq!(path.repeat(55), Some(0));
}

fn work(stop: &AtomicBool) -> Work<'_, '_, '_> {
    Work {
        limit: 32,
        stats: MateStats::EMPTY,
        stop,
        clock: &ZeroClock,
        on_poll: None,
        on_progress: None,
    }
}

fn child(file: u8, value: Value) -> Child {
    Child {
        mv: Move {
            from: sq(0, 0),
            to: sq(file, 1),
            mid: None,
            promote: false,
        },
        value,
    }
}

#[test]
fn a_later_independent_witness_keeps_the_parent_proof_shareable() {
    let path_proof = Value {
        numbers: Numbers::PROVED,
        height: Some(1),
        dependencies: Dependencies {
            repetition: Some(0),
            cutoff: false,
        },
    };
    let independent = child(1, Value::independent(Record::solved(Claim::Proof, 5)));
    let witness = independent.mv;
    let frame = Frame {
        key: 1,
        attacking: true,
        thresholds: Numbers::UNBOUNDED,
        children: vec![child(0, path_proof), independent],
        excluded_path_repetition: Some(0),
    };
    let Step::Finished(report) = frame.step() else {
        panic!("both children prove the claim")
    };
    assert_eq!(report.first_move, Some(witness));
    assert_eq!(report.value.height, Some(6));
    assert!(!report.value.dependencies.is_path_dependent());
    let mut table = Table::new(2).unwrap();
    table.advance();
    report
        .value
        .store(frame.key, &mut table, &mut work(&AtomicBool::new(false)));
    assert_eq!(
        table.lookup(frame.key),
        Some(Record::solved(Claim::Proof, 6))
    );
}

#[test]
fn a_saturated_intermediate_value_remains_finite_and_keeps_its_table_entry() {
    let value = |pn, dn| Value::independent(Record::unresolved(Numbers { pn, dn }));
    let frame = Frame {
        key: 1,
        attacking: true,
        thresholds: Numbers {
            pn: INF,
            dn: FINITE_MAX,
        },
        children: vec![
            child(0, value(2, FINITE_MAX - 1)),
            child(1, value(3, 2)),
            child(2, Value::CUTOFF),
        ],
        excluded_path_repetition: Some(0),
    };
    let Step::Finished(report) = frame.step() else {
        panic!("the sum reaches the threshold")
    };
    assert_eq!(report.claim(), None);
    assert_eq!(report.value.dependencies, Dependencies::default());
    let mut table = Table::new(2).unwrap();
    table.advance();
    report
        .value
        .store(frame.key, &mut table, &mut work(&AtomicBool::new(false)));
    assert_eq!(
        table.lookup(frame.key),
        Some(Record::unresolved(Numbers {
            pn: 2,
            dn: FINITE_MAX,
        }))
    );
}

#[test]
fn the_summed_child_threshold_subtracts_siblings_but_not_the_chosen_child() {
    for (attacking, parent, chosen, sibling) in [
        (
            true,
            Numbers { pn: 10, dn: 17 },
            Numbers { pn: 2, dn: 4 },
            Numbers { pn: 6, dn: 8 },
        ),
        (
            false,
            Numbers { pn: 17, dn: 10 },
            Numbers { pn: 4, dn: 2 },
            Numbers { pn: 8, dn: 6 },
        ),
    ] {
        let value = |numbers| Value::independent(Record::unresolved(numbers));
        let frame = Frame {
            key: 1,
            attacking,
            thresholds: parent,
            children: vec![child(0, value(chosen)), child(1, value(sibling))],
            excluded_path_repetition: None,
        };
        let Step::Descend(0, thresholds) = frame.step() else {
            panic!("the first child is below both bounds")
        };
        let (summed, minimized) = if attacking {
            (thresholds.dn, thresholds.pn)
        } else {
            (thresholds.pn, thresholds.dn)
        };
        assert_eq!(summed, 9, "attacking: {attacking}");
        assert!((7..=10).contains(&minimized), "{thresholds:?}");
    }
}

#[test]
fn minimized_threshold_leaves_room_without_exceeding_the_parent_or_infinity() {
    for (best, second, parent, capped) in [
        (2, 30, 5, Some(5)),
        (1, 1, INF, None),
        (20, 20, INF, None),
        (30, 40, INF, None),
        (FINITE_MAX, FINITE_MAX, INF, Some(INF)),
    ] {
        let limits = [true, false].map(|attacking| {
            let (thresholds, chosen, sibling) = if attacking {
                (
                    Numbers {
                        pn: parent,
                        dn: INF,
                    },
                    Numbers { pn: best, dn: 1 },
                    Numbers { pn: second, dn: 1 },
                )
            } else {
                (
                    Numbers {
                        pn: INF,
                        dn: parent,
                    },
                    Numbers { pn: 1, dn: best },
                    Numbers { pn: 1, dn: second },
                )
            };
            let value = |numbers| Value::independent(Record::unresolved(numbers));
            let frame = Frame {
                key: 1,
                attacking,
                thresholds,
                children: vec![child(0, value(chosen)), child(1, value(sibling))],
                excluded_path_repetition: None,
            };
            let Step::Descend(0, limits) = frame.step() else {
                panic!("the best child is below the parent thresholds")
            };
            let (minimized, summed) = if attacking {
                (limits.pn, limits.dn)
            } else {
                (limits.dn, limits.pn)
            };
            assert_eq!(summed, INF, "attacking: {attacking}");
            minimized
        });
        assert_eq!(limits[0], limits[1]);
        let limit = limits[0];
        assert!(limit > best && limit <= parent);
        assert!(limit >= parent.min(second.saturating_add(1).min(INF)));
        assert!(
            capped.map_or(limit < INF, |cap| limit == cap),
            "limit {limit}, cap {capped:?}"
        );
    }
}

#[test]
fn solved_heights_use_the_shortest_witness_or_the_longest_required_child() {
    let assert_solved = |attacking, claim, heights: &[u32], height, witness: Option<usize>| {
        let children: Vec<_> = heights
            .iter()
            .enumerate()
            .map(|(i, &height)| child(i as u8, Value::independent(Record::solved(claim, height))))
            .collect();
        let expected_move = witness.map(|i| children[i].mv);
        let frame = Frame {
            key: 1,
            attacking,
            thresholds: Numbers::UNBOUNDED,
            children,
            excluded_path_repetition: None,
        };
        let Step::Finished(report) = frame.step() else {
            panic!("every child establishes {claim:?}: {heights:?}")
        };
        let case = (attacking, claim, heights);
        assert_eq!(report.claim(), Some(claim), "{case:?}");
        assert_eq!(report.value.height, Some(height), "{case:?}");
        assert_eq!(report.first_move, expected_move, "{case:?}");
    };

    // The sole non-capture escape is still a witness, even without a choice between replies.
    assert_solved(false, Claim::Disproof, &[2], 3, Some(0));
    for (attacking, existential, claim) in [
        (true, true, Claim::Proof),
        (false, true, Claim::Disproof),
        (true, false, Claim::Disproof),
        (false, false, Claim::Proof),
    ] {
        assert_solved(
            attacking,
            claim,
            &[8, 2, 4, 5],
            if existential { 3 } else { 9 },
            existential.then_some(1),
        );
        assert_solved(
            attacking,
            claim,
            &[FINITE_MAX],
            FINITE_MAX,
            existential.then_some(0),
        );
    }
}

fn capture_referee(sfen: &str) -> MateReferee {
    referee_with_rules(
        sfen,
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
    )
}

fn referee_with_rules(sfen: &str, codes: &str) -> MateReferee {
    let (position, rules) = diagram(sfen, codes);
    MateReferee::new(&position, rules.into())
}

fn diagram(sfen: &str, codes: &str) -> (Position, Rules) {
    let rules = codes.parse::<Rules>().unwrap();
    let position = parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    (position, rules)
}

fn play_open(referee: &mut MateReferee, moves: &[&str]) {
    for &text in moves {
        let mv = usi::parse(referee.position(), text).unwrap();
        assert_eq!(referee.play(mv).unwrap().0, Status::Ongoing, "{text}");
    }
}

fn play_check(referee: &mut MateReferee, text: &str) -> Status {
    let position = referee.position();
    let mv = usi::parse(position, text).unwrap();
    assert!(
        position.gives_check(&MoveGenerator::new(referee.rules().moves), mv),
        "{text}"
    );
    referee.play(mv).unwrap().0
}

const REPLAY_CAPTURE_RULES: Rules = Rules {
    royal_capture_only: true,
    exhaustion: ExhaustionRule::None,
    ..Rules::JCSA
};

fn step(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

fn replayed_royal_capture(game: &mut Game) -> bool {
    let attacker = game.position().side_to_move();
    game.legal_moves().into_iter().any(|mv| {
        let (status, undo) = game.play_with_undo(mv).unwrap();
        game.unplay(undo);
        status
            == GameStatus::Finished(GameResult::Win {
                winner: attacker,
                reason: WinReason::RoyalCapture,
            })
    })
}

#[test]
fn article_21_5_any_royal_core_finds_the_dual_royal_capture_in_one() {
    let referee = capture_referee("K9R1/12/12/12/12/12/12/12/11+e/10Nk/12/12 b - 1");
    let referee = MateReferee::new(
        referee.position(),
        crate::search::mate::MateRules {
            check: MateCheck::AnyRoyal,
            ..referee.rules()
        },
    );
    let mut table = Table::new(1).unwrap();
    table.advance();
    let rules = referee.rules();
    let mut core = Dfpn::new(&mut table, Color::Black, rules.moves);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let mut work = work(&stop);
    let report = core
        .search(
            Research::new(&referee, Color::Black, 0, 1, false, false),
            &mut work,
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(report.value.height, Some(1));
    let mut replay = MateReferee::new(referee.position(), rules);
    assert!(matches!(
        replay.play(report.first_move.unwrap()).unwrap().0,
        Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture
        })
    ));
}

#[test]
fn article_35_dfpn_expands_the_any_royal_candidate_set() {
    use crate::search::mate::reference::{Line, attack_candidates};
    use minase_core::notation::sfen::parse_extended_sfen;

    let rules = crate::search::mate::MateRules {
        check: MateCheck::AnyRoyal,
        ..Rules::LISHOGI.into()
    };
    let mut position = parse_extended_sfen(
        "11k/+e11/10G1/11R/12/12/12/12/12/12/12/K11 b - 1",
        rules.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let expected = attack_candidates(&Line::new(&position, rules));
    assert!(!expected.is_empty());
    let key = search_key(&position);
    let mut path = PathTable::default();
    path.reset(&[key]);
    let mut tree = Tree::<true> {
        attacker: Color::Black,
        max_ply: 4,
        move_rules: rules.moves,
        check: rules.check,
        royal_capture_only: rules.royal_capture_only,
        generator: MoveGenerator::new(rules.moves),
        path: &mut path,
        captures: &mut Vec::new(),
    };
    let frame = tree
        .expand(
            &mut position,
            &mut Vec::new(),
            &Table::new(1).unwrap(),
            0,
            Numbers::UNBOUNDED,
            key,
        )
        .unwrap_or_else(|_| panic!("this diagram has no last-royal capture"));
    assert_eq!(
        frame
            .children
            .iter()
            .map(|child| child.mv)
            .collect::<Vec<_>>(),
        expected
    );
}

fn capture_probe_tree<'a>(
    game: &Game,
    path: &'a mut PathTable,
    captures: &'a mut Vec<Move>,
) -> Tree<'a, true> {
    Tree {
        attacker: game.position().side_to_move().opposite(),
        max_ply: 3,
        move_rules: game.rules().moves,
        check: MateCheck::AllRoyals,
        royal_capture_only: game.rules().royal_capture_only,
        generator: MoveGenerator::new(game.rules().moves),
        path,
        captures,
    }
}

fn assert_reply_capture(game: &mut Game, reply: Move, expected: bool) {
    let mut path = PathTable::default();
    let mut captures = Vec::new();
    let mut tree = capture_probe_tree(game, &mut path, &mut captures);
    let threat = RoyalThreat::new(game.position());
    let (status, undo) = game.play_with_undo(reply).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    assert_eq!(replayed_royal_capture(game), expected, "{reply:?}");
    assert_eq!(
        tree.can_capture_defending_royals(game.position(), reply, threat),
        expected,
        "{reply:?}",
    );
    game.unplay(undo);
}

#[test]
fn articles_7_and_8_ignoring_a_sliding_check_differs_from_blocking_or_moving_the_royal() {
    let checker = sq(5, 5);
    for (piece, king, rook, replies) in [
        (
            Rook,
            sq(5, 8),
            sq(8, 6),
            &[
                (step(sq(8, 6), sq(7, 6)), true),
                (step(sq(8, 6), sq(5, 6)), false),
                (step(sq(5, 8), sq(4, 8)), false),
            ][..],
        ),
        (
            Bishop,
            sq(8, 8),
            sq(9, 6),
            &[
                (step(sq(9, 6), sq(8, 6)), true),
                (step(sq(9, 6), sq(6, 6)), false),
            ],
        ),
        (
            Bishop,
            sq(8, 2),
            sq(9, 4),
            &[
                (step(sq(9, 4), sq(8, 4)), true),
                (step(sq(9, 4), sq(6, 4)), false),
            ],
        ),
        (
            Rook,
            sq(8, 5),
            sq(6, 8),
            &[
                (step(sq(6, 8), sq(6, 7)), true),
                (step(sq(6, 8), sq(6, 5)), false),
            ],
        ),
    ] {
        let mut game = Game::from_position(
            REPLAY_CAPTURE_RULES,
            position(
                White,
                &[
                    (sq(0, 0), Black, King),
                    (checker, Black, piece),
                    (king, White, King),
                    (rook, White, Rook),
                ],
            ),
        );
        for &(reply, capturable) in replies {
            assert_reply_capture(&mut game, reply, capturable);
        }
    }
}

#[test]
fn articles_7_and_12_removing_the_only_attacker_on_either_capture_square_stops_capture() {
    let checker = sq(5, 5);
    let white_lion = sq(6, 5);
    let mut game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position(
            White,
            &[
                (sq(0, 0), Black, King),
                (checker, Black, Rook),
                (sq(5, 8), White, King),
                (white_lion, White, Lion),
            ],
        ),
    );
    for reply in [
        step(white_lion, checker),
        Move {
            mid: Some(checker),
            ..step(white_lion, white_lion)
        },
    ] {
        assert_reply_capture(&mut game, reply, false);
    }
}

#[test]
fn article_14_a_distant_lion_cannot_remove_the_protected_checker() {
    let checker = sq(5, 5);
    let defender = sq(7, 5);
    let mut game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position(
            White,
            &[
                (sq(0, 0), Black, King),
                (sq(4, 4), Black, Bishop),
                (checker, Black, Lion),
                (sq(5, 7), White, King),
                (defender, White, Lion),
            ],
        ),
    );
    assert!(
        game.position()
            .attackers_to_by(White, checker, game.position().occupied())
            .contains(defender)
    );
    assert!(!game.legal_moves().contains(&step(defender, checker)));
    assert_reply_capture(&mut game, step(defender, sq(8, 5)), true);
}

#[test]
fn articles_11_14_and_15_a_protected_lion_cannot_stop_a_jump_to_the_royal() {
    let falcon = sq(5, 4);
    let white_lion = sq(5, 5);
    let white_king = sq(5, 6);
    let taken_lion = sq(10, 8);
    let code = |color, kind| PieceCode::new(color, kind).unwrap();
    let mut game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position_from_codes(
            White,
            &[
                (sq(0, 0), code(Black, King)),
                (
                    falcon,
                    PieceCode::new_promoted(Black, HornedFalcon).unwrap(),
                ),
                (taken_lion, code(Black, Lion)),
                (white_lion, code(White, Lion)),
                (white_king, code(White, King)),
                (sq(10, 10), code(White, Rook)),
            ],
        ),
    );
    let reply = step(sq(10, 10), taken_lion);
    assert_reply_capture(&mut game, reply, true);

    game.play(reply).unwrap();
    let moves = game.legal_moves();
    assert!(moves.contains(&step(falcon, white_king)));
    assert!(!moves.contains(&Move {
        mid: Some(white_lion),
        ..step(falcon, white_king)
    }));
}

#[test]
fn articles_18_and_20_promoting_a_second_royal_escapes_a_single_capture() {
    let elephant = sq(2, 4);
    let mut game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position(
            White,
            &[
                (sq(0, 0), Black, King),
                (sq(5, 5), Black, Rook),
                (sq(5, 8), White, King),
                (elephant, White, DrunkElephant),
            ],
        ),
    );
    let reply = step(elephant, sq(2, 3));
    assert_reply_capture(&mut game, reply, true);
    assert_reply_capture(
        &mut game,
        Move {
            promote: true,
            ..reply
        },
        false,
    );
}

#[test]
fn articles_12_and_21_only_a_single_double_capture_wins_against_two_royals() {
    let prince = sq(6, 6);
    let code = |color, kind| PieceCode::new(color, kind).unwrap();
    let mut game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position_from_codes(
            White,
            &[
                (sq(0, 0), code(Black, King)),
                (sq(5, 5), code(Black, Lion)),
                (sq(5, 6), code(White, King)),
                (prince, PieceCode::new_promoted(White, CrownPrince).unwrap()),
                (sq(10, 8), code(White, Pawn)),
            ],
        ),
    );
    assert_reply_capture(&mut game, step(sq(10, 8), sq(10, 7)), true);
    assert_reply_capture(&mut game, step(prince, sq(7, 7)), false);
}

#[test]
fn articles_8_and_21_capture_probe_matches_referee_replay_along_seeded_games() {
    let mut captures = Vec::new();
    let mut path = PathTable::default();
    let mut counts = [0; 2];
    for rules in [REPLAY_CAPTURE_RULES, Rules::JCSA, Rules::LISHOGI] {
        let mut witness = Game::from_position(
            rules,
            position(
                White,
                &[
                    (sq(0, 0), Black, King),
                    (sq(11, 8), Black, Rook),
                    (sq(11, 11), White, King),
                    (sq(5, 5), White, Pawn),
                ],
            ),
        );
        for (reply, capture) in [("1a1b", true), ("1a2a", false)] {
            let reply = usi::parse(witness.position(), reply).unwrap();
            assert_reply_capture(&mut witness, reply, capture);
        }
        let mut comparisons = 0;
        let mut disagreement = None;
        let mut game = Game::from_position(
            rules,
            position(
                White,
                &[
                    (sq(1, 1), Black, King),
                    (sq(5, 5), Black, Rook),
                    (sq(5, 6), Black, Bishop),
                    (sq(2, 4), Black, Lion),
                    (sq(5, 9), White, King),
                    (sq(8, 7), White, Rook),
                    (sq(4, 8), White, Lion),
                    (sq(8, 6), White, Pawn),
                ],
            ),
        );
        let mut rng = XorShift64::new(NonZeroU64::new(0xa88f_8d42).unwrap());
        for _ in 0..16 {
            let mut tree = capture_probe_tree(&game, &mut path, &mut captures);
            let threat = RoyalThreat::new(game.position());
            let legal = game.legal_moves();
            let Some(len) = NonZeroUsize::new(legal.len()) else {
                break;
            };
            for &reply in &legal {
                let (status, undo) = game.play_with_undo(reply).unwrap();
                if status == GameStatus::Ongoing {
                    let expected = replayed_royal_capture(&mut game);
                    let actual = tree.can_capture_defending_royals(game.position(), reply, threat);
                    if actual != expected {
                        disagreement.get_or_insert((game.ply_count(), reply, expected, actual));
                    }
                    comparisons += 1;
                    counts[usize::from(expected)] += 1;
                }
                game.unplay(undo);
            }
            if game.play(legal[rng.index(len)]).unwrap() != GameStatus::Ongoing {
                break;
            }
        }
        assert!(
            comparisons > 0,
            "no ongoing replies to compare under {rules:?}"
        );
        assert_eq!(
            disagreement, None,
            "{rules:?}: (ply, reply, expected, actual)"
        );
    }
    let [non_capturable, capturable] = counts;
    assert!(non_capturable > 0, "no seeded reply that escapes capture");
    assert!(capturable > 0, "no seeded reply that permits capture");
}

const DEFENDER_CAPTURE: &str = "K11/12/12/12/12/12/12/7B4/12/9B2/12/r10k w - 1";

fn disproof_candidate_height(game: &Game, reply: Move) -> Option<u32> {
    let mut child = game.clone();
    child.play(reply).unwrap();
    let mut table = Table::new(1).unwrap();
    let attacker = game.position().side_to_move().opposite();
    let mut advice = Dfpn::new(&mut table, attacker, game.rules().moves);
    advice.enter_bounded();
    assert!(!advice.table.store(
        search_key(child.position()),
        Record::solved(Claim::Disproof, 5)
    ));

    let mut candidates = [Candidate::new(reply, false)];
    let stop = AtomicBool::new(false);
    advice.lookup_candidates(
        &mut game.position().clone(),
        &mut candidates,
        7,
        Claim::Disproof,
        &work(&stop),
    );
    candidates[0].height
}

#[test]
fn articles_7_and_8_disproof_advice_skips_only_the_unanswered_sliding_check() {
    let king = sq(5, 8);
    let checker = sq(5, 5);
    let rook = sq(8, 5);
    let interposer = sq(8, 6);
    let game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position(
            White,
            &[
                (sq(0, 0), Black, King),
                (checker, Black, Rook),
                (king, White, King),
                (rook, White, Rook),
                (interposer, White, Rook),
            ],
        ),
    );
    for (reply, expected) in [
        (step(interposer, sq(7, 6)), None),
        (step(interposer, sq(5, 6)), Some(5)),
        (step(king, sq(4, 8)), Some(5)),
        (step(rook, checker), Some(5)),
    ] {
        assert_eq!(
            disproof_candidate_height(&game, reply),
            expected,
            "{reply:?}"
        );
    }
}

#[test]
fn article_12_disproof_advice_probes_igui_and_double_capture_of_the_checker() {
    let checker = sq(5, 5);
    let lion = sq(6, 5);
    let second = sq(4, 5);
    let game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position(
            White,
            &[
                (sq(0, 0), Black, King),
                (checker, Black, Rook),
                (second, Black, Pawn),
                (sq(5, 8), White, King),
                (lion, White, Lion),
            ],
        ),
    );
    for to in [lion, second] {
        let reply = Move {
            mid: Some(checker),
            ..step(lion, to)
        };
        assert_eq!(
            disproof_candidate_height(&game, reply),
            Some(5),
            "{reply:?}"
        );
    }
}

#[test]
fn articles_18_and_21_disproof_advice_probes_promoted_and_existing_second_royals() {
    let elephant = sq(2, 4);
    let king = sq(5, 8);
    let checker = sq(5, 5);
    let game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position(
            White,
            &[
                (sq(0, 0), Black, King),
                (checker, Black, Rook),
                (king, White, King),
                (elephant, White, DrunkElephant),
            ],
        ),
    );
    let reply = step(elephant, sq(2, 3));
    assert_eq!(disproof_candidate_height(&game, reply), None);
    assert_eq!(
        disproof_candidate_height(
            &game,
            Move {
                promote: true,
                ..reply
            }
        ),
        Some(5),
    );

    let code = |color, kind| PieceCode::new(color, kind).unwrap();
    let game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position_from_codes(
            White,
            &[
                (sq(0, 0), code(Black, King)),
                (checker, code(Black, Rook)),
                (sq(1, 2), code(Black, Rook)),
                (king, code(White, King)),
                (
                    sq(1, 1),
                    PieceCode::new_promoted(White, CrownPrince).unwrap(),
                ),
                (elephant, code(White, DrunkElephant)),
            ],
        ),
    );
    assert_eq!(disproof_candidate_height(&game, reply), Some(5));
}

#[test]
fn article_21_disproof_advice_prefers_reverse_capture_to_unanswered_check() {
    let (position, rules) = diagram(
        DEFENDER_CAPTURE,
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
    );
    let game = Game::from_position(rules, position);
    let reply = usi::parse(game.position(), "12l12a").unwrap();
    assert_eq!(disproof_candidate_height(&game, reply), Some(0));
}

#[test]
fn article_15_disproof_advice_agrees_with_referee_on_royal_capture_under_lion_restriction() {
    let falcon = sq(5, 4);
    let taken_lion = sq(10, 8);
    let rook = sq(10, 10);
    let code = |color, kind| PieceCode::new(color, kind).unwrap();
    let game = Game::from_position(
        REPLAY_CAPTURE_RULES,
        position_from_codes(
            White,
            &[
                (sq(0, 0), code(Black, King)),
                (
                    falcon,
                    PieceCode::new_promoted(Black, HornedFalcon).unwrap(),
                ),
                (taken_lion, code(Black, Lion)),
                (sq(5, 5), code(White, Lion)),
                (sq(5, 6), code(White, King)),
                (rook, code(White, Rook)),
            ],
        ),
    );
    let reply = step(rook, taken_lion);
    let mut child = game.clone();
    child.play(reply).unwrap();
    assert_eq!(child.position().lion_capture_square(), Some(taken_lion));
    assert!(child.can_capture_last_royal());
    assert_eq!(
        disproof_candidate_height(&game, reply).is_none(),
        child.can_capture_last_royal(),
    );
}

const BOUNDARY: &str = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";
const ESCAPABLE_CHECK: &str = "11k/12/11R/12/12/12/12/12/12/12/12/K11 w - 1";
const MATE_ON_CHECK: &str =
    "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none";

fn bounded_request(referee: &MateReferee, ply: u32, max_ply: u32) -> Research<'_> {
    Research::new(referee, Color::Black, ply, max_ply, true, true)
}

fn bounded_core(referee: &MateReferee, ply: u32, max_ply: u32) -> (Report, MateStats) {
    let mut table = Table::new(1).unwrap();
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    search.enter_bounded();
    let stop = AtomicBool::new(false);
    let mut ledger = work(&stop);
    ledger.limit = 128;
    let report = search
        .search(bounded_request(referee, ply, max_ply), &mut ledger)
        .unwrap();
    (report, ledger.stats)
}

#[test]
fn article_32_royal_capture_only_bounded_search_counts_replies_and_capture_only_when_required() {
    let (report, _) = bounded_core(&referee_with_rules(BOUNDARY, MATE_ON_CHECK), 0, 1);
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(report.value.height, Some(1));
    assert!(!report.used_max_ply_cutoff());

    let referee = capture_referee(BOUNDARY);
    for bound in [1, 2] {
        let (report, _) = bounded_core(&referee, 0, bound);
        assert_eq!(report.claim(), Some(Claim::Disproof));
        assert!(report.used_max_ply_cutoff());
    }
    let (report, _) = bounded_core(&referee, 0, 3);
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(report.value.height, Some(3));
}

#[test]
fn article_21_3_one_escaping_reply_prevents_mate_at_the_limit() {
    let referee = referee_with_rules(ESCAPABLE_CHECK, MATE_ON_CHECK);
    let (report, stats) = bounded_core(&referee, 1, 1);
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert!(report.used_max_ply_cutoff());
    // The defender is evaluated at the limit, with no visit to an attacking reply node.
    assert_eq!(stats.expanded_nodes(), 1);
    assert_eq!(stats.visits(), 1);
}

#[test]
fn article_21_4_the_defenders_royal_capture_is_independent_even_at_the_limit() {
    let referee = capture_referee(DEFENDER_CAPTURE);
    let mut table = Table::new(1).unwrap();
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    search.enter_bounded();
    let report = search
        .search(
            bounded_request(&referee, 1, 1),
            &mut work(&AtomicBool::new(false)),
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert!(!report.used_max_ply_cutoff());
    assert_eq!(
        report.first_move,
        Some(usi::parse(referee.position(), "12l12a").unwrap())
    );
    assert_eq!(
        table.lookup_bounded(search_key(referee.position()), 4),
        Some((Record::solved(Claim::Disproof, 1), false)),
    );
}

const DUAL_ROYAL_MATES: [(&str, &str); 2] = [
    ("K11/12/12/12/12/12/12/12/8N3/9N2/9p2/9p+ek b - 1", "4i2k"),
    // After 4l2j, the lion can take both royals even after 1h1i+.
    ("K9R1/12/12/12/12/12/12/11e/12/11k/12/8N3 b - 1", "4l2j"),
];

#[test]
fn articles_8_7_and_20_2_bounded_search_recognizes_one_ply_dual_royal_mates() {
    for (sfen, checking) in DUAL_ROYAL_MATES {
        let mut referee = referee_with_rules(sfen, MATE_ON_CHECK);
        let check = usi::parse(referee.position(), checking).unwrap();
        let (status, undo) = referee.play(check).unwrap();
        assert_eq!(
            status,
            Status::Finished(GameResult::Win {
                winner: Black,
                reason: WinReason::Mate,
            }),
            "{checking} in {sfen}"
        );
        let (leaf, _) = bounded_core(&referee, 1, 1);
        assert_eq!(leaf.claim(), Some(Claim::Proof), "{checking} in {sfen}");
        assert_eq!(leaf.value.height, Some(0), "{checking} in {sfen}");
        assert!(!leaf.used_max_ply_cutoff(), "{checking} in {sfen}");

        referee.unplay(undo);
        let (report, _) = bounded_core(&referee, 0, 1);
        assert_eq!(report.claim(), Some(Claim::Proof), "{sfen}");
        assert_eq!(report.value.height, Some(1), "{sfen}");
    }

    let referee = referee_with_rules(
        "11k/+e11/12/1R9R/12/12/12/12/12/12/12/6K5 b - 1",
        MATE_ON_CHECK,
    );
    let (report, _) = bounded_core(&referee, 0, 1);
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert!(!report.used_max_ply_cutoff()); // Separate rook attacks do not give check.
}

#[test]
fn articles_8_7_and_20_2_unbounded_search_replays_replies_before_a_dual_capture() {
    for (sfen, checking) in DUAL_ROYAL_MATES {
        let mut referee = referee_with_rules(sfen, MATE_ON_CHECK);
        let check = usi::parse(referee.position(), checking).unwrap();
        referee.play(check).unwrap();
        let mut table = Table::new(1).unwrap();
        table.advance();
        let stop = AtomicBool::new(false);
        let mut ledger = work(&stop);
        ledger.limit = 1;
        let report = Dfpn::new(&mut table, Color::Black, referee.rules().moves).search(
            Research::new(&referee, Color::Black, 1, 3, true, false),
            &mut ledger,
        );
        // The unbounded search still needs to visit the attacking nodes to
        // discover a capture of two royals; expanding the defender is not enough.
        assert_eq!(
            report.as_ref().err(),
            Some(&MateReason::NodeBudget),
            "{sfen}: {report:?}"
        );
    }
}

#[test]
fn article_8_7_a_reply_leaving_two_separate_royal_attacks_is_an_escape() {
    let referee = referee_with_rules(
        "10+ek/12/12/10RR/12/12/5p6/12/12/12/12/K11 w - 1",
        MATE_ON_CHECK,
    );
    let reply = usi::parse(referee.position(), "7g7h").unwrap();
    let rules = referee.rules();
    let child = moved(referee.position(), reply, rules.moves);
    let generator = MoveGenerator::new(rules.moves);
    let mut moves = Vec::new();
    generator.generate_moves(&child, &mut moves);
    for capture in ["1d1a", "2d2a"] {
        assert!(moves.contains(&usi::parse(&child, capture).unwrap()));
    }
    assert!(!moves.iter().any(|&mv| captures_last_royal(&child, mv)));

    let mut path = PathTable::default();
    path.reset(referee.path_keys());
    let mut tree = Tree::<true> {
        attacker: Color::Black,
        max_ply: 3,
        move_rules: rules.moves,
        check: rules.check,
        royal_capture_only: rules.royal_capture_only,
        generator,
        path: &mut path,
        captures: &mut Vec::new(),
    };
    let frame = tree
        .expand(
            &mut referee.position().clone(),
            &mut moves,
            &Table::new(1).unwrap(),
            1,
            Numbers::UNBOUNDED,
            search_key(referee.position()),
        )
        .unwrap();
    let escape = frame
        .children
        .iter()
        .find(|child| child.mv == reply)
        .unwrap();
    assert_eq!(escape.value, Value::independent(Record::UNEXPANDED));
}

#[test]
fn article_21_3_defender_query_root_does_not_use_or_replace_a_cached_mate_leaf() {
    let mut referee = referee_with_rules(BOUNDARY, MATE_ON_CHECK);
    let mut diagram = referee.position().clone();
    let checking = usi::parse(&diagram, "2c1c").unwrap();
    let (_, undo) = referee.play(checking).unwrap();
    let checked_key = search_key(referee.position());
    let mut table = Table::new(1).unwrap();
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    search.enter_bounded();
    let stop = AtomicBool::new(false);

    let leaf = search
        .search(bounded_request(&referee, 1, 1), &mut work(&stop))
        .unwrap();
    assert_eq!(leaf.claim(), Some(Claim::Proof));
    assert_eq!(leaf.value.height, Some(0));
    assert_eq!(
        search.lookup(&mut diagram, checking, 0),
        Some((Claim::Proof, 0))
    );

    let mut cached_leaf_work = work(&stop);
    let cached_leaf = search
        .search(
            Research {
                expand_root: false,
                ..bounded_request(&referee, 1, 1)
            },
            &mut cached_leaf_work,
        )
        .unwrap();
    assert_eq!(cached_leaf.claim(), Some(Claim::Proof));
    assert_eq!(cached_leaf_work.stats.expanded_nodes(), 0);

    // One visit can prove the attacker's query only if it reads the leaf at
    // zero remaining plies instead of trying to expand it again.
    referee.unplay(undo);
    let mut parent_work = work(&stop);
    parent_work.limit = 1;
    let parent = search
        .search(bounded_request(&referee, 0, 1), &mut parent_work)
        .unwrap();
    assert_eq!(parent.claim(), Some(Claim::Proof));
    assert_eq!(parent.value.height, Some(1));

    // With no previous check in this query, Black still needs to take the royal.
    referee.play(checking).unwrap();
    let root = search
        .search(bounded_request(&referee, 0, 1), &mut work(&stop))
        .unwrap();
    assert_eq!(root.claim(), Some(Claim::Disproof));
    assert!(root.used_max_ply_cutoff());
    assert!(root.first_move.is_some());
    let root = search
        .search(bounded_request(&referee, 0, 2), &mut work(&stop))
        .unwrap();
    assert_eq!(root.claim(), Some(Claim::Proof));
    assert_eq!(root.value.height, Some(2));
    assert_eq!(
        table.lookup(checked_key),
        Some(Record::solved(Claim::Proof, 0))
    );
}

#[test]
fn bounded_query_root_does_not_store_a_capture_or_an_aggregate_disproof() {
    for (sfen, claim) in [
        ("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1", Claim::Proof),
        (
            "11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1",
            Claim::Disproof,
        ),
    ] {
        let referee = capture_referee(sfen);
        let key = search_key(referee.position());
        let mut table = Table::new(1).unwrap();
        let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
        search.enter_bounded();
        let report = search
            .search(
                bounded_request(&referee, 0, 1),
                &mut work(&AtomicBool::new(false)),
            )
            .unwrap();
        assert_eq!(report.claim(), Some(claim));
        assert_eq!(table.lookup_bounded(key, 1), None);
    }
}

#[test]
fn bounded_attacker_query_reads_no_root_entry_even_without_a_witness_request() {
    let referee = capture_referee("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let key = search_key(referee.position());
    let mut table = Table::new(1).unwrap();
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    search.enter_bounded();
    let old = Record::solved(Claim::Disproof, 0);
    assert!(!search.table.store(key, old));
    let report = search
        .search(
            Research::new(&referee, Color::Black, 0, 1, false, true),
            &mut work(&AtomicBool::new(false)),
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(
        report.first_move,
        Some(usi::parse(referee.position(), "1b1a").unwrap())
    );
    assert_eq!(table.lookup(key), Some(old));
}

fn store_loop_disproof(cutoff: bool) -> Table {
    const ROOT: u64 = 0;
    const START: u64 = 1 << 22;
    const INNER: u64 = 2 << 22;
    let rules = capture_referee(ESCAPABLE_CHECK).rules();
    let mut path = PathTable::default();
    path.reset(&[ROOT, START, INNER]);
    let tree = Tree::<true> {
        attacker: Color::Black,
        max_ply: 5,
        move_rules: rules.moves,
        check: rules.check,
        royal_capture_only: rules.royal_capture_only,
        generator: MoveGenerator::new(rules.moves),
        path: &mut path,
        captures: &mut Vec::new(),
    };
    let Some(target) = tree.path.repeat(START) else {
        panic!("the original position remains on the path");
    };
    let mut table = Table::new(16).unwrap();
    table.advance();
    let stop = AtomicBool::new(false);
    let mut ledger = work(&stop);
    let other = if cutoff {
        Value::CUTOFF
    } else {
        Value::repeated(2)
    };
    // The inner attacking node is disproved only after both attacks fail.
    let inner = Frame {
        key: INNER,
        attacking: true,
        thresholds: Numbers::UNBOUNDED,
        children: vec![child(0, other), child(1, Value::repeated(target))],
        excluded_path_repetition: None,
    };
    let Step::Finished(mut inner) = inner.step() else {
        panic!("both branches disprove mate");
    };
    tree.store(&mut table, &mut ledger, INNER, 2, &mut inner.value);
    tree.path.pop(INNER);

    // At the defending parent, that one disproof suffices.
    let start = Frame {
        key: START,
        attacking: false,
        thresholds: Numbers::UNBOUNDED,
        children: vec![child(0, inner.value)],
        excluded_path_repetition: None,
    };
    let Step::Finished(mut start) = start.step() else {
        panic!("the defense disproves mate");
    };
    tree.store(&mut table, &mut ledger, START, 1, &mut start.value);
    table
}

#[test]
fn a_loop_disproof_is_saved_at_its_start_but_not_inside_the_loop() {
    let table = store_loop_disproof(false);
    assert_eq!(
        table.lookup_bounded(2 << 22, 3),
        Some((Record::UNEXPANDED, false))
    );
    assert_eq!(
        table.lookup(1 << 22),
        Some(Record::solved(Claim::Disproof, 2))
    );
}

#[test]
fn a_loop_disproof_that_uses_a_cutoff_is_only_saved_with_a_finite_bound() {
    let table = store_loop_disproof(true);
    let start = 1 << 22;
    assert_eq!(
        table.lookup_bounded(start, 4),
        Some((Record::solved(Claim::Disproof, 2), true))
    );
    assert_eq!(table.lookup_bounded(start, 5), None);
    assert_eq!(table.lookup(start), None);
}

#[test]
fn article_34_unbounded_search_saves_a_cycle_disproof_at_its_start() {
    const CHECKED: &str = "11k/12/12/11R/12/12/12/12/12/12/12/K11 w - 1";
    let mut referee = capture_referee(CHECKED);
    let start = referee.position().clone();
    // The defense leaves the rook's file, the rook follows, and the
    // defense returns. Following again would recreate the checked start.
    play_open(&mut referee, &["1a2a"]);
    let inner_key = search_key(referee.position());
    play_open(&mut referee, &["1d2d", "2a1a"]);
    let returning = usi::parse(referee.position(), "2d1d").unwrap();
    assert_eq!(
        moved(referee.position(), returning, referee.rules().moves),
        start
    );
    let referee = MateReferee::new(&start, referee.rules());

    let mut table = Table::new(64).unwrap();
    table.advance();
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    let stop = AtomicBool::new(false);
    let mut ledger = work(&stop);
    ledger.limit = 256;
    let report = search
        .search(
            Research::new(&referee, Color::Black, 0, 16, true, false),
            &mut ledger,
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Disproof));
    let start_record = table.lookup(search_key(&start)).unwrap();
    assert_eq!(start_record.numbers.claim(), Some(Claim::Disproof));
    let inner_record = table.lookup(inner_key).unwrap();
    assert_eq!(inner_record.numbers.claim(), None);
}

#[test]
fn article_34_a_disproof_returning_to_the_diagram_before_a_query_is_not_saved() {
    let mut referee = capture_referee("10R1/9K1k/11B/12/12/12/12/12/12/12/12/12 b - 1");
    let diagram = referee.position().clone();
    assert_eq!(play_check(&mut referee, "2a2b"), Status::Ongoing);
    play_open(&mut referee, &["1b1a"]);
    // The query starts here, at diagram ply 2. Re-search its defending
    // child one ply into the query.
    assert_eq!(play_check(&mut referee, "2b2a"), Status::Ongoing);
    let returning = usi::parse(referee.position(), "1a1b").unwrap();
    assert_eq!(
        moved(referee.position(), returning, referee.rules().moves),
        diagram
    );

    // 1a1b evades immediate capture. It fails the attacker by returning to
    // the diagram at ply zero, not by running out of plies after the query.
    let key = search_key(referee.position());
    let mut table = Table::new(1).unwrap();
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    search.enter_bounded();
    let report = search
        .search(
            bounded_request(&referee, 1, 3),
            &mut work(&AtomicBool::new(false)),
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert_eq!(report.first_move, Some(returning));
    assert_eq!(report.value.dependencies.repetition, Some(0));
    assert!(!report.used_max_ply_cutoff());
    assert_eq!(
        table.lookup_bounded(key, 2),
        Some((Record::UNEXPANDED, false))
    );
    assert_eq!(table.lookup(key), Some(Record::UNEXPANDED));
}

#[test]
fn a_solved_value_blocked_by_a_full_set_counts_one_store_failure() {
    let referee = capture_referee("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let key = search_key(referee.position());
    let mut table = Table::new(16).unwrap();
    table.advance();
    let blockers = [1, 2, 3, 4].map(|i| key ^ (i << 22));
    let protected = Record::solved(Claim::Disproof, 0);
    for blocker in blockers {
        assert!(!table.store(blocker, protected));
    }
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    let stop = AtomicBool::new(false);
    let mut ledger = work(&stop);
    let report = search
        .search(
            Research::new(&referee, Color::Black, 0, 1, true, false),
            &mut ledger,
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(ledger.stats.store_failures(), 1);
    assert_eq!(table.lookup(key), None);
    for blocker in blockers {
        assert_eq!(table.lookup(blocker), Some(protected));
    }
}

fn moved(position: &Position, mv: Move, rules: MoveRules) -> Position {
    let mut child = position.clone();
    child.make_move_unchecked(mv, rules);
    child
}

#[test]
fn cutoff_disproof_read_from_a_child_stays_bounded_when_saved_at_its_parent() {
    let referee = capture_referee(ESCAPABLE_CHECK);
    let escape = usi::parse(referee.position(), "1a2a").unwrap();
    let move_rules = referee.rules().moves;
    let child_key = search_key(&moved(referee.position(), escape, move_rules));
    let parent_key = search_key(referee.position());
    let mut table = Table::new(16).unwrap();
    table.advance();
    assert!(!table.store(child_key, Record::solved(Claim::Proof, 1)));
    let mut search = Dfpn::new(&mut table, Color::Black, move_rules);
    let mut scratch = referee.position().clone();
    assert_eq!(
        search.lookup(&mut scratch, escape, 2),
        Some((Claim::Proof, 1))
    );
    search.enter_bounded();
    assert_eq!(search.lookup(&mut scratch, escape, 2), None);
    let disproof = Record::solved(Claim::Disproof, 2);
    assert!(!search.table.store_bounded(child_key, 2, disproof, true));
    assert_eq!(
        search.lookup(&mut scratch, escape, 2),
        Some((Claim::Disproof, 2))
    );
    assert_eq!(search.lookup(&mut scratch, escape, 3), None);
    search.enter_bounded(); // A later bounded query does not start a fresh generation.
    let stop = AtomicBool::new(false);
    let mut ledger = work(&stop);
    ledger.limit = 1;
    let report = search
        .search(bounded_request(&referee, 1, 4), &mut ledger)
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert_eq!(report.first_move, Some(escape));
    assert!(report.used_max_ply_cutoff());
    assert_eq!(table.lookup(parent_key), None);
    assert_eq!(
        table.lookup_bounded(parent_key, 3),
        Some((Record::solved(Claim::Disproof, 3), true)),
    );
    assert_eq!(table.lookup_bounded(parent_key, 4), None);
}

fn attack_with_only_a_returning_check() -> (MateReferee, u64) {
    let mut referee = capture_referee("11k/10L1/9K2/11R/12/12/12/12/12/12/12/12 b - 1");
    play_open(&mut referee, &["1d1c"]);
    let checked = referee.position().clone();
    play_open(&mut referee, &["1a2a", "1c2c", "2a1a"]);
    // The lance on 2b blocks the other rook check, 2c2a. Moving to 1c
    // gives the only check and reproduces the position after 1d1c.
    let returning = usi::parse(referee.position(), "2c1c").unwrap();
    assert_eq!(
        moved(referee.position(), returning, referee.rules().moves),
        checked
    );
    (referee, search_key(&checked))
}

#[test]
fn article_34_the_core_excludes_an_attackers_return_even_with_a_cached_proof() {
    let (referee, return_key) = attack_with_only_a_returning_check();
    let ply = referee.ply();
    for bounded in [false, true] {
        let mut table = Table::new(1).unwrap();
        let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
        if bounded {
            search.enter_bounded();
        } else {
            search.table.advance();
        }
        // From the returned position, the rook, lance or king can take the
        // royal after any reply. A proof without the history cannot bypass it.
        let proof = Record::solved(Claim::Proof, 2);
        assert!(!search.table.store(return_key, proof));

        let stop = AtomicBool::new(false);
        let mut ledger = work(&stop);
        ledger.limit = 1;
        let report = search
            .search(
                Research::new(&referee, Color::Black, ply, ply + 3, true, bounded),
                &mut ledger,
            )
            .unwrap();
        assert_eq!(report.claim(), Some(Claim::Disproof), "bounded={bounded}");
        // The node has no candidates, rather than one disproved child.
        assert_eq!(report.value.height, Some(0), "bounded={bounded}");
        assert_eq!(report.value.dependencies.repetition, Some(1));
        assert!(!report.used_max_ply_cutoff());
        assert_eq!(table.lookup(return_key), Some(proof));
    }
}

#[test]
fn article_34_a_bounded_query_with_only_returns_does_not_use_its_root_entry() {
    let (referee, _) = attack_with_only_a_returning_check();
    let key = search_key(referee.position());
    // A solved entry could override the history-sensitive result if read.
    // An estimate could be overwritten by the unexpanded value if written.
    for saved in [
        Record::solved(Claim::Disproof, 2),
        Record::unresolved(Numbers { pn: 2, dn: 3 }),
    ] {
        let mut table = Table::new(1).unwrap();
        let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
        search.enter_bounded();
        assert!(!search.table.store(key, saved));
        let report = search
            .search(
                Research::new(&referee, Color::Black, 0, 2, false, true),
                &mut work(&AtomicBool::new(false)),
            )
            .unwrap();
        assert_eq!(report.claim(), Some(Claim::Disproof), "{saved:?}");
        assert_eq!(report.value.height, Some(0), "{saved:?}");
        assert_eq!(report.value.dependencies.repetition, Some(1), "{saved:?}");
        assert!(!report.used_max_ply_cutoff());
        assert_eq!(table.lookup_bounded(key, 2), Some((saved, false)));
    }
}

#[test]
fn article_34_an_uncached_attacker_return_saves_no_disproof_of_its_target() {
    let (referee, return_key) = attack_with_only_a_returning_check();
    let mut table = Table::new(2).unwrap();
    let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
    search.enter_bounded();
    let ply = referee.ply();
    let report = search
        .search(
            bounded_request(&referee, ply, ply + 2),
            &mut work(&AtomicBool::new(false)),
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert_eq!(report.value.dependencies.repetition, Some(1));
    assert!(!report.used_max_ply_cutoff());
    assert_eq!(table.lookup_bounded(return_key, 1), None);
    assert_eq!(
        table.lookup_bounded(search_key(referee.position()), 2),
        Some((Record::UNEXPANDED, false))
    );
}

#[test]
fn article_34_an_attackers_excluded_return_resets_the_work_estimate() {
    let (referee, _) = attack_with_only_a_returning_check();
    let ply = referee.ply();
    let key = search_key(referee.position());
    for bounded in [false, true] {
        let mut table = Table::new(1).unwrap();
        let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
        if bounded {
            search.enter_bounded();
        } else {
            search.table.advance();
        }
        let estimate = Record::unresolved(Numbers { pn: 2, dn: 3 });
        assert!(!search.table.store(key, estimate));

        let report = search
            .search(
                Research::new(&referee, Color::Black, ply, ply + 2, true, bounded),
                &mut work(&AtomicBool::new(false)),
            )
            .unwrap();
        assert_eq!(report.claim(), Some(Claim::Disproof), "bounded={bounded}");
        assert_eq!(report.value.dependencies.repetition, Some(1));
        assert_eq!(
            table.lookup(key),
            Some(Record::UNEXPANDED),
            "bounded={bounded}"
        );
    }
}

#[test]
fn articles_21_3_and_34_a_repeating_escape_is_a_disproof_child() {
    // Only 1a1b evades capture. By returning to ply 2 it disproves mate
    // in one ply, even though the attacker could continue without the history.
    for (codes, bounded) in [
        (
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
            false,
        ),
        (
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
            true,
        ),
        (MATE_ON_CHECK, true),
    ] {
        let mut referee =
            referee_with_rules("10R1/8K1k1/11B/12/12/12/12/12/12/12/12/12 b - 1", codes);
        play_open(&mut referee, &["4b3b", "2b1b", "2a2b", "1b1a", "2b2a"]);
        let returning = usi::parse(referee.position(), "1a1b").unwrap();
        let mut table = Table::new(1).unwrap();
        let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
        if bounded {
            search.enter_bounded();
        } else {
            search.table.advance();
        }
        // Model a re-search one ply into a query that started at diagram ply 4.
        let report = search
            .search(
                Research::new(&referee, Color::Black, 1, 3, true, bounded),
                &mut work(&AtomicBool::new(false)),
            )
            .unwrap();
        let case = (codes, bounded);
        assert_eq!(report.claim(), Some(Claim::Disproof), "{case:?}");
        assert_eq!(report.first_move, Some(returning), "{case:?}");
        assert_eq!(report.value.height, Some(1), "{case:?}");
        assert_eq!(report.value.dependencies.repetition, Some(2), "{case:?}");
        assert!(!report.used_max_ply_cutoff(), "{case:?}");
        assert_eq!(
            table.lookup(search_key(referee.position())),
            Some(Record::UNEXPANDED),
            "{case:?}"
        );
    }
}

#[test]
fn article_34_a_capturable_defender_return_still_disproves_mate_in_the_core() {
    let sfen = "11k/12/10R1/9K1R/12/12/12/12/12/12/12/12 b - 1";
    for codes in [
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
        MATE_ON_CHECK,
    ] {
        let mut referee = referee_with_rules(sfen, codes);
        let diagram = referee.position().clone();
        assert_eq!(play_check(&mut referee, "2c3c"), Status::Ongoing);
        play_open(&mut referee, &["1a1b"]);
        let status = play_check(&mut referee, "3c2c");
        assert_eq!(
            status,
            if referee.rules().royal_capture_only {
                Status::Ongoing
            } else {
                Status::Finished(GameResult::Win {
                    winner: Black,
                    reason: WinReason::Mate,
                })
            }
        );
        let returning = usi::parse(referee.position(), "1b1a").unwrap();
        let after_return = moved(referee.position(), returning, referee.rules().moves);
        assert_eq!(after_return, diagram);
        let capture = usi::parse(&after_return, "1d1a").unwrap();
        assert!(captures_last_royal(&after_return, capture));

        // Article 34 ends the played return before the capture. Without royal-capture-only
        // the referee already calls mate, but the core keeps its approximation.
        for bounded in [false, true] {
            let mut table = Table::new(1).unwrap();
            let mut search = Dfpn::new(&mut table, Color::Black, referee.rules().moves);
            if bounded {
                search.enter_bounded();
            } else {
                search.table.advance();
            }
            let report = search
                .search(
                    Research::new(&referee, Color::Black, 1, 3, true, bounded),
                    &mut work(&AtomicBool::new(false)),
                )
                .unwrap();
            let case = (codes, bounded);
            assert_eq!(report.claim(), Some(Claim::Disproof), "{case:?}");
            assert_eq!(report.first_move, Some(returning), "{case:?}");
            assert_eq!(report.value.height, Some(1), "{case:?}");
            assert_eq!(report.value.dependencies.repetition, Some(0), "{case:?}");
            assert!(!report.used_max_ply_cutoff(), "{case:?}");
        }
    }
}

#[test]
fn articles_21_and_23_captures_and_no_move_positions_record_the_number_of_moves_needed() {
    let mut stalemate = capture_referee("10PK/10PP/8n3/12/12/12/12/12/12/12/12/k11 w - 1");
    let move_into_stalemate = usi::parse(stalemate.position(), "4c3c").unwrap();
    assert_eq!(
        stalemate.play(move_into_stalemate).unwrap().0,
        Status::Finished(GameResult::Win {
            winner: White,
            reason: WinReason::Stalemate,
        })
    );
    let mut moves = Vec::new();
    MoveGenerator::new(stalemate.rules().moves).generate_moves(stalemate.position(), &mut moves);
    assert_eq!(moves, []);
    for (case, referee, attacker, claim, height) in [
        (
            "article 21: attacking royal capture",
            capture_referee("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1"),
            Color::Black,
            Claim::Proof,
            1,
        ),
        (
            "article 21: defending royal capture",
            capture_referee(DEFENDER_CAPTURE),
            Color::Black,
            Claim::Disproof,
            1,
        ),
        (
            "article 23: stalemate",
            stalemate,
            Color::White,
            Claim::Proof,
            0,
        ),
        (
            "attacker has no checking or capture moves",
            capture_referee("K11/12/12/12/12/12/12/12/12/12/12/11k b - 1"),
            Color::Black,
            Claim::Disproof,
            0,
        ),
    ] {
        let mut table = Table::new(2).unwrap();
        table.advance();
        let mut dfpn = Dfpn::new(&mut table, attacker, referee.rules().moves);
        let report = dfpn
            .search(
                Research::new(&referee, attacker, 0, 1, false, false),
                &mut work(&AtomicBool::new(false)),
            )
            .unwrap();
        assert_eq!(report.claim(), Some(claim), "{case}");
        assert_eq!(report.value.height, Some(height), "{case}");
        assert_eq!(
            table.lookup(search_key(referee.position())),
            Some(Record::solved(claim, height)),
            "{case}"
        );
    }
}

#[test]
fn an_unanswered_check_counts_the_reply_and_the_royal_capture() {
    let mut referee = capture_referee(BOUNDARY);
    play_open(&mut referee, &["2c1c"]);
    let mut table = Table::new(2).unwrap();
    table.advance();
    let report = Dfpn::new(&mut table, Color::Black, referee.rules().moves)
        .search(
            Research::new(&referee, Color::Black, 0, 2, false, false),
            &mut work(&AtomicBool::new(false)),
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(report.value.height, Some(2));
}

#[test]
fn cached_and_royal_capture_heights_propagate_to_advice_and_search() {
    let root = capture_referee(BOUNDARY);
    let checking = usi::parse(root.position(), "2c1c").unwrap();
    let mut child = MateReferee::new(root.position(), root.rules());
    child.play(checking).unwrap();
    let mut table = Table::new(2).unwrap();
    table.advance();
    table.store(
        search_key(child.position()),
        Record::solved(Claim::Proof, 4),
    );
    let mut dfpn = Dfpn::new(&mut table, Color::Black, root.rules().moves);
    let defending = capture_referee(DEFENDER_CAPTURE);
    let capture = usi::parse(defending.position(), "12l12a").unwrap();
    assert_eq!(
        dfpn.lookup(&mut defending.position().clone(), capture, 0),
        Some((Claim::Disproof, 0))
    );
    assert_eq!(
        dfpn.lookup(&mut root.position().clone(), checking, 0),
        Some((Claim::Proof, 4))
    );
    for (referee, ply, height) in [(&child, 1, 4), (&root, 0, 5)] {
        let stop = AtomicBool::new(false);
        let mut ledger = work(&stop);
        ledger.limit = 1;
        let report = dfpn
            .search(
                Research::new(referee, Color::Black, ply, 5, false, false),
                &mut ledger,
            )
            .unwrap();
        assert_eq!(report.claim(), Some(Claim::Proof));
        assert_eq!(report.value.height, Some(height));
    }
}

#[test]
fn expanding_a_cached_root_recovers_the_witness_for_either_side() {
    let referee = capture_referee("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let witness = usi::parse(referee.position(), "1b1a").unwrap();
    for (attacker, claim) in [
        (Color::Black, Claim::Proof),
        (Color::White, Claim::Disproof),
    ] {
        let mut table = Table::new(1).unwrap();
        table.advance();
        table.store(search_key(referee.position()), Record::solved(claim, 1));
        let mut dfpn = Dfpn::new(&mut table, attacker, referee.rules().moves);
        let stop = AtomicBool::new(false);
        let mut ledger = work(&stop);
        let request = || Research::new(&referee, attacker, 1, 2, false, false);
        assert_eq!(
            dfpn.research(request(), &mut ledger),
            Some((claim, None, false))
        );
        assert_eq!(
            dfpn.research(
                Research {
                    expand_root: true,
                    ..request()
                },
                &mut ledger
            ),
            Some((claim, Some(witness), false))
        );
    }
}

#[test]
fn article_34_unbounded_core_excludes_a_cached_proof_that_repeats_the_inherited_path() {
    let mut referee = capture_referee("11k/9KI1/11R/12/12/12/12/12/12/12/12/12 w - 1");
    play_open(&mut referee, &["1a2a", "1c2c", "2a1a"]);
    let repeated = usi::parse(referee.position(), "2c1c").unwrap();
    let alternative = usi::parse(referee.position(), "3b2a").unwrap();
    let move_rules = referee.rules().moves;
    let child_key = |mv| search_key(&moved(referee.position(), mv, move_rules));
    let repeated_key = child_key(repeated);
    let alternative_key = child_key(alternative);
    let repeated_proof = Record::solved(Claim::Proof, 1);
    let alternative_proof = Record::solved(Claim::Proof, 2);
    for (cached, expected_claim) in [
        (None, Claim::Disproof),
        (Some(alternative_proof), Claim::Proof),
    ] {
        let mut table = Table::new(4).unwrap();
        table.advance();
        assert!(!table.store(repeated_key, repeated_proof));
        let store_failed = cached.map(|record| table.store(alternative_key, record));
        assert_eq!(store_failed, cached.map(|_| false));
        assert_eq!(table.lookup(repeated_key), Some(repeated_proof));
        assert_eq!(table.lookup(alternative_key), cached);
        let mut search = Dfpn::new(&mut table, Color::Black, move_rules);
        let stop = AtomicBool::new(false);
        let result = search.research(
            Research::new(&referee, Color::Black, 3, 5, true, false),
            &mut work(&stop),
        );
        assert_eq!(result.map(|(claim, _, _)| claim), Some(expected_claim));
        assert_eq!(
            result.filter(|(claim, _, _)| *claim == Claim::Proof),
            cached.map(|_| (Claim::Proof, Some(alternative), false))
        );
    }
}
