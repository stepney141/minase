use super::*;
use crate::search::clock::test_support::ManualClock;
use crate::search::mate::tt::{FINITE_MAX, Numbers, Record};

const CAPTURE: &str = "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1";
const R2: &str = "L0,P0,R2,E1,E2";
const ESCAPE: &str = "10R1/9K1k/11B/12/12/12/12/12/12/12/12/12 b - 1";
const ESCAPE_ALTERNATIVE: &str = "12/9K1k/10RB/12/12/12/12/12/12/12/12/12 b - 1";

fn request(game: &Game, ply: u32, max_ply: u32) -> Research<'_> {
    Research {
        game,
        attacker: BLACK,
        ply,
        max_ply,
        root_history_len: game.repetition_key_history().len() - ply as usize,
        expand_root: false,
        bounded: false,
    }
}

fn child_key(game: &Game, mv: Move) -> u64 {
    let mut position = game.position().clone();
    position.make_move_unchecked(mv, game.rules().moves);
    position.zobrist() ^ position.rights_zobrist()
}

#[test]
fn finite_max_threshold_still_reads_the_winning_check() {
    let game = game(BOUNDARY, CAPTURE_END);
    let mut table = Table::new(65_536).unwrap();
    table.advance();
    let generator = MoveGenerator::new(game.rules().moves);
    let checking_keys: Vec<_> = game
        .legal_moves()
        .into_iter()
        .filter(|&mv| game.position().gives_check(&generator, mv))
        .map(|mv| child_key(&game, mv))
        .collect();
    assert!(checking_keys.len() >= 2);
    let finite = Record::unresolved(Numbers {
        pn: FINITE_MAX,
        dn: 1,
    });
    for &key in &checking_keys {
        assert!(!table.store(key, finite));
    }
    assert!(
        checking_keys
            .iter()
            .all(|&key| table.lookup(key) == Some(finite))
    );
    let mut ledger = work(&RUNNING);
    ledger.limit = 32;
    let result = Dfpn::new(&mut table, BLACK, game.rules().moves)
        .search(request(&game, 0, 3), &mut ledger)
        .unwrap();
    assert_eq!(result.first_move, Some(mv(&game, "2c1c")));
}

#[test]
fn article_21_1_last_core_visit_can_resolve_a_leaf() {
    let mut solver = MateSolver::with_entry_count(2).unwrap();
    let immediate = game(CAPTURE, CAPTURE_END);
    let capture = mv(&immediate, "1b1a");
    let final_visit = solver
        .solve(
            &immediate,
            MateGoal::Any,
            1,
            NonZeroU32::MIN,
            &RUNNING,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(final_visit.core_status(), MateCoreStatus::Mate(capture));
    assert_eq!(
        final_visit.verification_status(),
        VerificationStatus::Incomplete
    );
    assert_eq!(final_visit.reason(), Some(MateReason::NodeBudget));

    let forced = game(BOUNDARY, CAPTURE_END);
    let limit = NonZeroU32::new(3).unwrap();
    let short = solver
        .solve(&forced, MateGoal::Any, 1, limit, &RUNNING, &ZeroClock)
        .unwrap();
    assert_eq!(short.core_status(), MateCoreStatus::Unknown);
    assert_eq!(short.verification_status(), VerificationStatus::NotStarted);
    assert_eq!(short.reason(), Some(MateReason::NodeBudget));
    let exact = solver
        .solve(&forced, MateGoal::Any, 2, limit, &RUNNING, &ZeroClock)
        .unwrap();
    assert_eq!(
        exact.core_status(),
        MateCoreStatus::Mate(mv(&forced, "2c1c"))
    );
    assert_eq!(exact.reason(), Some(MateReason::NodeBudget));
    assert_eq!(exact.stats().visits(), 2);
}

#[test]
fn a_disproof_without_checking_moves_still_needs_a_verification_visit() {
    let game = game("K11/12/12/12/12/12/12/12/12/12/12/11k b - 1", CAPTURE_END);
    let mut solver = MateSolver::with_entry_count(2).unwrap();
    let result = solver
        .solve(
            &game,
            MateGoal::Any,
            1,
            NonZeroU32::MIN,
            &RUNNING,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.core_status(), MateCoreStatus::NoMate);
    assert_eq!(result.verified_status(), MateStatus::Unknown);
    assert_eq!(result.reason(), Some(MateReason::NodeBudget));
    assert_eq!(result.failure_key(), Some(key(&game)));
    assert_eq!(result.stats().verifier_positions(), 0);

    let result = solver
        .solve(
            &game,
            MateGoal::Any,
            2,
            NonZeroU32::MIN,
            &RUNNING,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.verified_status(), MateStatus::NoMate);
    assert_eq!(result.stats().visits(), 2);
    assert_eq!(result.stats().verifier_positions(), 1);
}

#[test]
fn same_key_and_threshold_reentry_is_observed_across_searches() {
    let immediate = game(CAPTURE, CAPTURE_END);
    let mut table = Table::new(2).unwrap();
    table.advance();
    let mut adviser = Dfpn::new(&mut table, BLACK, immediate.rules().moves);
    let mut ledger = work(&RUNNING);
    for expected in [0, 1] {
        let report = adviser
            .search(request(&immediate, 0, 1), &mut ledger)
            .unwrap();
        assert_eq!(report.claim(), Some(Claim::Proof));
        assert_eq!(ledger.stats.same_threshold_reentries(), expected);
    }

    let distant = game("K11/12/12/12/12/12/12/12/12/12/12/11k b - 1", CAPTURE_END);
    let report = adviser
        .search(request(&distant, 0, 1), &mut ledger)
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert_eq!(ledger.stats.same_threshold_reentries(), 1);

    // Descending through a winning check competes with other checking moves,
    // unlike starting a separate search at the checked position.
    let mut forced = game(BOUNDARY, CAPTURE_END);
    let mut table = Table::new(16).unwrap();
    table.advance();
    let mut adviser = Dfpn::new(&mut table, BLACK, forced.rules().moves);
    let mut ledger = work(&RUNNING);
    let report = adviser.search(request(&forced, 0, 3), &mut ledger).unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(report.first_move, Some(mv(&forced, "2c1c")));
    assert_eq!(ledger.stats.same_threshold_reentries(), 0);
    assert_eq!(play(&mut forced, "2c1c"), GameStatus::Ongoing);
    let cutoff = adviser.search(request(&forced, 1, 1), &mut ledger).unwrap();
    assert!(cutoff.used_max_ply_cutoff());
    assert_eq!(ledger.stats.same_threshold_reentries(), 0);
}

#[test]
fn article_21_1_ply_cutoff_neither_uses_nor_erases_a_shallow_proof() {
    let mut game = game(
        "10k1/12/10R1/12/12/12/12/12/12/12/12/K11 b - 1",
        CAPTURE_END,
    );
    assert_eq!(play(&mut game, "2c1c"), GameStatus::Ongoing);
    assert_eq!(play(&mut game, "2a1a"), GameStatus::Ongoing);
    let mut table = Table::new(2).unwrap();
    table.advance();
    let mut ledger = work(&RUNNING);
    let key = key(&game);

    for shallow_proof_already_stored in [false, true] {
        let cutoff = Dfpn::new(&mut table, BLACK, game.rules().moves)
            .search(request(&game, 2, 2), &mut ledger)
            .unwrap();
        assert_eq!(cutoff.claim(), Some(Claim::Disproof));
        assert!(cutoff.used_max_ply_cutoff());
        assert_eq!(
            table.lookup(key),
            Some(if shallow_proof_already_stored {
                Record::solved(Claim::Proof, 1)
            } else {
                Record::UNEXPANDED
            })
        );
        let shallow = Dfpn::new(&mut table, BLACK, game.rules().moves)
            .search(request(&game, 0, 1), &mut ledger)
            .unwrap();
        assert_eq!(shallow.first_move, Some(mv(&game, "1c1a")));
        assert_eq!(table.lookup(key), Some(Record::solved(Claim::Proof, 1)));
    }
}

#[test]
fn an_expanded_child_at_the_ply_limit_cannot_reuse_a_shallow_proof() {
    let game = game(BOUNDARY, CAPTURE_END);
    let mut table = Table::new(65_536).unwrap();
    table.advance();
    let mut ledger = work(&RUNNING);
    let shallow = Dfpn::new(&mut table, BLACK, game.rules().moves)
        .search(request(&game, 0, 3), &mut ledger)
        .unwrap();
    let child_key = child_key(&game, shallow.first_move.unwrap());
    assert_eq!(
        table.lookup(child_key),
        Some(Record::solved(Claim::Proof, 2))
    );
    let shallow_budget = Dfpn::new(&mut table, BLACK, game.rules().moves)
        .search(request(&game, 0, 1), &mut ledger)
        .unwrap();
    assert_eq!(shallow_budget.claim(), Some(Claim::Disproof));
    assert!(shallow_budget.used_max_ply_cutoff());
    assert_eq!(
        table.lookup(child_key),
        Some(Record::solved(Claim::Proof, 2))
    );
}

fn transposed_defender_nodes() -> (Game, Game) {
    // In the first line X -> 1a1b returns to the original root. The second line
    // reaches the same X with the rook starting at 2c, so 1a1b is a legal escape instead.
    let mut repeats = game(ESCAPE, R2);
    for text in ["2a2b", "1b1a", "2b2a"] {
        assert_eq!(play(&mut repeats, text), GameStatus::Ongoing);
    }
    let mut escapes = game(ESCAPE_ALTERNATIVE, R2);
    for text in ["2c2b", "1b1a", "2b2a"] {
        assert_eq!(play(&mut escapes, text), GameStatus::Ongoing);
    }
    assert_eq!(repeats.position(), escapes.position());
    let escape = mv(&escapes, "1a1b");
    assert!(!repeats.legal_moves().contains(&escape));
    assert!(escapes.legal_moves().contains(&escape));
    (repeats, escapes)
}

#[test]
fn article_31_r2_defender_exclusion_in_research_is_local_to_the_original_path() {
    let (repeats, escapes) = transposed_defender_nodes();
    let mut table = Table::new(65_536).unwrap();
    table.advance();
    let mut ledger = work(&RUNNING);

    let claim = Dfpn::new(&mut table, BLACK, repeats.rules().moves).research(
        Research {
            expand_root: true,
            ..request(&repeats, 3, 5)
        },
        &mut ledger,
    );
    assert_eq!(claim, Some((Claim::Proof, None, false)));
    assert_eq!(table.lookup(key(&repeats)), Some(Record::UNEXPANDED));
    let claim = Dfpn::new(&mut table, BLACK, escapes.rules().moves).research(
        Research {
            expand_root: true,
            ..request(&escapes, 3, 5)
        },
        &mut ledger,
    );
    assert_eq!(
        claim,
        Some((Claim::Disproof, Some(mv(&escapes, "1a1b")), true))
    );

    // Move the original solve root, not the re-search start: now the same forbidden reply
    // depends solely on immutable pre-root history and can be shared within this solve.
    table.advance();
    let claim = Dfpn::new(&mut table, BLACK, repeats.rules().moves).research(
        Research {
            expand_root: true,
            ..request(&repeats, 1, 3)
        },
        &mut ledger,
    );
    assert_eq!(claim, Some((Claim::Proof, None, false)));
    assert_eq!(
        table.lookup(key(&repeats)),
        Some(Record::solved(Claim::Proof, 2))
    );
}

#[test]
fn article_31_r2_cached_nonrepeating_proof_cannot_be_verified_on_a_repeating_path() {
    let mut repeats = game("11k/9KI1/12/11R/12/12/12/12/12/12/12/12 b - 1", R2);
    for text in ["1d1c", "1a2a", "1c2c", "2a1a"] {
        assert_eq!(play(&mut repeats, text), GameStatus::Ongoing);
    }
    let fresh = Game::from_position(repeats.rules(), repeats.position().clone());
    let checking = mv(&fresh, "2c1c");
    assert!(fresh.legal_moves().contains(&checking));
    assert!(!repeats.legal_moves().contains(&checking));
    let mut table = Table::new(65_536).unwrap();
    table.advance();
    let mut ledger = work(&RUNNING);
    let mut adviser = Dfpn::new(&mut table, BLACK, fresh.rules().moves);
    let report = adviser.search(request(&fresh, 0, 5), &mut ledger).unwrap();
    assert_eq!(report.first_move, Some(checking));
    // The two searches share the same generation and the same empty pre-root
    // prefix. The second enters X on a path that has already visited Y.
    let expanded = ledger.stats.expanded_nodes();
    let report = adviser
        .search(request(&repeats, 4, 9), &mut ledger)
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(ledger.stats.expanded_nodes(), expanded);
    let result = verify(
        &mut super::super::super::ReuseTable::default(),
        super::request(
            &repeats,
            report.claim().unwrap(),
            5,
            false,
            report.first_move,
        ),
        &mut ledger,
        &mut adviser,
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
    assert_eq!(ledger.stats.contradictions(), 0);
}

#[test]
fn article_31_r2_reusing_the_solver_does_not_leak_history() {
    let mut historical = game(ESCAPE, R2);
    for text in ["2a2c", "1b1a"] {
        assert_eq!(play(&mut historical, text), GameStatus::Ongoing);
    }
    let fresh = Game::from_position(historical.rules(), historical.position().clone());
    let mut solver = MateSolver::with_entry_count(2).unwrap();
    let solve = |solver: &mut MateSolver, game| {
        solver
            .solve(
                game,
                MateGoal::Any,
                8_192,
                NonZeroU32::new(3).unwrap(),
                &RUNNING,
                &ZeroClock,
            )
            .unwrap()
    };
    let mate = solve(&mut solver, &historical);
    assert_eq!(mate.verified_status(), MateStatus::Mate);
    let without_history = solve(&mut solver, &fresh);
    assert_eq!(without_history.core_status(), MateCoreStatus::NoMate);
    assert_eq!(
        without_history,
        solve(&mut MateSolver::with_entry_count(2).unwrap(), &fresh)
    );
}

#[test]
fn article_20_and_21_collision_research_preserves_the_attacker_and_verifies_both_claims() {
    let fixtures = [
        (
            "K10k/9+EI1/10R1/12/12/12/12/12/12/12/12/r11 b - 1",
            Claim::Proof,
        ),
        (
            "K11/12/12/12/12/12/12/7B4/12/9p2/12/11k b - 1",
            Claim::Disproof,
        ),
    ];
    for (sfen, claim) in fixtures {
        let game = game(sfen, CAPTURE_END);
        let mut solver = MateSolver::with_entry_count(2).unwrap();
        solver.table.advance();
        let protected_keys = [0, 1 << 14];
        for key in protected_keys {
            assert!(!solver.table.store(key, Record::solved(Claim::Proof, 0)));
        }
        let mut ledger = work(&RUNNING);
        let mut adviser = Dfpn::new(&mut solver.table, BLACK, game.rules().moves);
        let report = adviser.search(request(&game, 0, 3), &mut ledger).unwrap();
        assert_eq!(report.claim(), Some(claim));
        if claim == Claim::Proof {
            let checking = report.first_move.unwrap();
            assert_eq!(
                adviser.lookup(&mut game.position().clone(), checking, 2),
                None
            );
            let mut child = game.clone();
            assert_eq!(child.play(checking), Ok(GameStatus::Ongoing));
            assert_eq!(child.position().royal_pieces(BLACK).popcount(), 2);
            assert_eq!(
                adviser.research(
                    Research {
                        expand_root: true,
                        ..request(&child, 1, 3)
                    },
                    &mut ledger
                ),
                Some((Claim::Proof, None, false))
            );
        }
        let result = verify(
            &mut super::super::super::ReuseTable::default(),
            super::request(
                &game,
                claim,
                3,
                report.used_max_ply_cutoff(),
                report.first_move,
            ),
            &mut ledger,
            &mut adviser,
        );
        let Verification::Passed(verified) = result else {
            panic!("{result:?}")
        };
        assert!(verified.disproof_line.is_empty());
        if claim == Claim::Proof {
            assert_upper_bound_line(
                &game,
                &verified.upper_bound_line,
                win(BLACK, WinReason::RoyalCapture),
            );
        } else {
            assert!(verified.upper_bound_line.is_empty());
        }
        assert!(ledger.stats.store_failures() > 0);
        if claim == Claim::Disproof {
            assert!(ledger.stats.researches() > 0);
        } else {
            assert_eq!(ledger.stats.researches(), 0);
        }
        assert_eq!(ledger.stats.contradictions(), 0);
        for key in protected_keys {
            assert_eq!(
                solver.table.lookup(key),
                Some(Record::solved(Claim::Proof, 0))
            );
        }
    }
}

#[test]
fn core_poll_observes_stop_and_the_solver_can_be_reused() {
    let game = game(BOUNDARY, CAPTURE_END);
    for boundary in [4_096, 65_536] {
        let stop = AtomicBool::new(false);
        let clock = ManualClock::new(Duration::from_millis(3));
        let mut depths = Vec::new();
        let mut poll = |ply| {
            depths.push(ply);
            clock.set(Duration::from_millis(5));
            stop.store(true, Ordering::Relaxed);
        };
        let mut progress = Vec::new();
        let mut notify = |snapshot| progress.push(snapshot);
        let mut solver = MateSolver::with_entry_count(2).unwrap();
        solver.table.advance();
        let mut ledger = work(&stop);
        ledger.limit = boundary + 1;
        ledger.stats.visits = boundary - 2;
        ledger.clock = &clock;
        ledger.on_poll = Some(&mut poll);
        ledger.on_progress = Some(&mut notify);
        let result = Dfpn::new(&mut solver.table, BLACK, game.rules().moves)
            .search(request(&game, 0, 3), &mut ledger);
        assert_eq!(result.err(), Some(MateReason::Stopped), "visit {boundary}");
        assert_eq!(depths, [1], "visit {boundary}");
        let notification = (boundary == 65_536).then_some(MateProgress {
            visits: boundary,
            expanded_nodes: 1,
            elapsed: Duration::from_millis(5),
            stage: None,
        });
        assert_eq!(progress, notification.as_slice(), "visit {boundary}");

        stop.store(false, Ordering::Relaxed);
        let result = solver
            .solve(
                &game,
                MateGoal::Any,
                8_192,
                NonZeroU32::new(3).unwrap(),
                &stop,
                &clock,
            )
            .unwrap();
        assert_eq!(
            result.verified_status(),
            MateStatus::Mate,
            "visit {boundary}"
        );
    }
}
