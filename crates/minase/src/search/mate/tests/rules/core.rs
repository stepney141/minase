use super::*;
use crate::search::clock::test_support::ManualClock;
use crate::search::mate::tt::{FINITE_MAX, Numbers, Record, Table};

const CAPTURE: &str = "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1";

fn request(referee: &MateReferee, max_ply: u32) -> Research<'_> {
    Research::new(referee, BLACK, referee.ply(), max_ply, false, false)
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
        .search(request(&diagram(&game), 3), &mut ledger)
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
            immediate.position(),
            immediate.rules().into(),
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
        .solve(
            forced.position(),
            forced.rules().into(),
            MateGoal::Any,
            1,
            limit,
            &RUNNING,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(short.core_status(), MateCoreStatus::Unknown);
    assert_eq!(short.verification_status(), VerificationStatus::NotStarted);
    assert_eq!(short.reason(), Some(MateReason::NodeBudget));
    let exact = solver
        .solve(
            forced.position(),
            forced.rules().into(),
            MateGoal::Any,
            2,
            limit,
            &RUNNING,
            &ZeroClock,
        )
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
            game.position(),
            game.rules().into(),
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
            game.position(),
            game.rules().into(),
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
    let immediate = diagram(&immediate);
    let mut ledger = work(&RUNNING);
    for expected in [0, 1] {
        let report = adviser.search(request(&immediate, 1), &mut ledger).unwrap();
        assert_eq!(report.claim(), Some(Claim::Proof));
        assert_eq!(ledger.stats.same_threshold_reentries(), expected);
    }

    let distant = game("K11/12/12/12/12/12/12/12/12/12/12/11k b - 1", CAPTURE_END);
    let report = adviser
        .search(request(&diagram(&distant), 1), &mut ledger)
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert_eq!(ledger.stats.same_threshold_reentries(), 1);

    // Descending through a winning check competes with other checking moves,
    // unlike starting a separate search at the checked position.
    let mut forced = diagram(&game(BOUNDARY, CAPTURE_END));
    let mut table = Table::new(16).unwrap();
    table.advance();
    let mut adviser = Dfpn::new(&mut table, BLACK, forced.rules().moves);
    let mut ledger = work(&RUNNING);
    let report = adviser.search(request(&forced, 3), &mut ledger).unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(
        report.first_move,
        Some(usi::parse(forced.position(), "2c1c").unwrap())
    );
    assert_eq!(ledger.stats.same_threshold_reentries(), 0);
    assert_eq!(play_mate(&mut forced, "2c1c"), Status::Ongoing);
    let cutoff = adviser.search(request(&forced, 1), &mut ledger).unwrap();
    assert!(cutoff.used_max_ply_cutoff());
    assert_eq!(ledger.stats.same_threshold_reentries(), 0);
}

#[test]
fn article_21_1_ply_cutoff_neither_uses_nor_erases_a_shallow_proof() {
    let referee = replay_open(
        "10k1/12/10R1/12/12/12/12/12/12/12/12/K11 b - 1",
        CAPTURE_END,
        &["2c1c", "2a1a"],
    );
    let fresh = MateReferee::new(referee.position(), referee.rules());
    let mut table = Table::new(2).unwrap();
    table.advance();
    let mut ledger = work(&RUNNING);
    let key = search_key(referee.position());

    for shallow_proof_already_stored in [false, true] {
        let cutoff = Dfpn::new(&mut table, BLACK, referee.rules().moves)
            .search(request(&referee, 2), &mut ledger)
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
        let shallow = Dfpn::new(&mut table, BLACK, fresh.rules().moves)
            .search(request(&fresh, 1), &mut ledger)
            .unwrap();
        assert_eq!(
            shallow.first_move,
            Some(usi::parse(fresh.position(), "1c1a").unwrap())
        );
        assert_eq!(table.lookup(key), Some(Record::solved(Claim::Proof, 1)));
    }
}

#[test]
fn article_21_1_a_bounded_cutoff_disproof_does_not_rule_out_a_later_capture() {
    // After 2c1c, every reply leaves the royal capturable, but `royal-capture-only` requires
    // the capture itself. From the checked position that takes two plies.
    let game = game(BOUNDARY, CAPTURE_END);
    let check = mv(&game, "2c1c");
    let mut referee = diagram(&game);
    assert_eq!(referee.play(check).unwrap().0, Status::Ongoing);
    let mut table = Table::new(1).unwrap();
    let mut search = Dfpn::new(&mut table, BLACK, referee.rules().moves);
    search.enter_bounded();
    let mut ledger = work(&RUNNING);
    let ply = referee.ply();
    let short = search
        .search(
            Research::new(&referee, BLACK, ply, ply + 1, false, true),
            &mut ledger,
        )
        .unwrap();
    assert_eq!(short.claim(), Some(Claim::Disproof));
    assert!(short.used_max_ply_cutoff());
    let mut root = game.position().clone();
    assert_eq!(
        search.lookup(&mut root, check, 1),
        Some((Claim::Disproof, 1))
    );
    assert_eq!(search.lookup(&mut root, check, 2), None);

    let long = search
        .search(
            Research::new(&referee, BLACK, ply, ply + 2, false, true),
            &mut ledger,
        )
        .unwrap();
    assert_eq!(long.claim(), Some(Claim::Proof));
    assert!(!long.used_max_ply_cutoff());
}

#[test]
fn an_expanded_child_at_the_ply_limit_cannot_reuse_a_shallow_proof() {
    let game = game(BOUNDARY, CAPTURE_END);
    let mut table = Table::new(65_536).unwrap();
    table.advance();
    let mut ledger = work(&RUNNING);
    let shallow = Dfpn::new(&mut table, BLACK, game.rules().moves)
        .search(request(&diagram(&game), 3), &mut ledger)
        .unwrap();
    let child_key = child_key(&game, shallow.first_move.unwrap());
    assert_eq!(
        table.lookup(child_key),
        Some(Record::solved(Claim::Proof, 2))
    );
    let shallow_budget = Dfpn::new(&mut table, BLACK, game.rules().moves)
        .search(request(&diagram(&game), 1), &mut ledger)
        .unwrap();
    assert_eq!(shallow_budget.claim(), Some(Claim::Disproof));
    assert!(shallow_budget.used_max_ply_cutoff());
    assert_eq!(
        table.lookup(child_key),
        Some(Record::solved(Claim::Proof, 2))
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
        let mut referee = diagram(&game);
        let report = adviser.search(request(&referee, 3), &mut ledger).unwrap();
        assert_eq!(report.claim(), Some(claim));
        if claim == Claim::Proof {
            let checking = report.first_move.unwrap();
            assert_eq!(
                adviser.lookup(&mut game.position().clone(), checking, 2),
                None
            );
            let (status, undo) = referee.play(checking).unwrap();
            assert_eq!(status, Status::Ongoing);
            assert_eq!(referee.position().royal_pieces(BLACK).popcount(), 2);
            assert_eq!(
                adviser.research(
                    Research {
                        expand_root: true,
                        ..request(&referee, 3)
                    },
                    &mut ledger
                ),
                Some((Claim::Proof, None, false))
            );
            referee.unplay(undo);
        }
        let result = verify(
            &mut ReuseTable::default(),
            super::request(
                &mut referee,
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
            .search(request(&diagram(&game), 3), &mut ledger);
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
                game.position(),
                game.rules().into(),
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
